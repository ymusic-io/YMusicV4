package io.ymusic.ui

import androidx.compose.runtime.Immutable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.ymix_error_not_owner
import io.ymusic.ui.resources.ymix_error_off_air
import io.ymusic.ui.resources.ymix_error_stale
import io.ymusic.ui.resources.ymix_error_station_refund_blocked
import io.ymusic.ui.resources.ymix_error_station_too_fast
import io.ymusic.ui.resources.ymix_error_title_length
import io.ymusic.ui.resources.ymix_error_title_not_allowed
import io.ymusic.ui.resources.ymix_error_too_few
import io.ymusic.ui.resources.ymix_error_unknown_video
import io.ymusic.ui.resources.ymix_error_unpublished
import io.ymusic.ui.resources.ymix_error_video_unavailable
import io.ymusic.ui.resources.ymix_live_removed
import io.ymusic.ui.resources.ymix_station_full
import io.ymusic.ymix.YmixMyStation
import io.ymusic.ymix.YmixRefusal
import io.ymusic.ymix.YmixStation
import io.ymusic.ymix.YmixStationEdit
import io.ymusic.ymix.YmixStationPlaylist
import io.ymusic.ymix.YmixStationVideo
import io.ymusic.ymix.YmixStations
import io.ymusic.ymix.YmixVideoClaim
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import projectcommon.log.captureUnlessEnvironmental

/** A playlist row being edited: the claim it goes in with, and the service's check of it once it is in a station. */
@Immutable
internal data class DraftVideo(
    val claim: YmixVideoClaim,
    val state: YmixStationVideo.State = YmixStationVideo.State.UNKNOWN,
    val blockedIn: List<String> = emptyList(),
) {
    val videoId: String get() = claim.videoId
}

private fun YmixStationVideo.draft(): DraftVideo =
    DraftVideo(YmixVideoClaim(track.videoId, track.title, track.channel, track.durationMs, live = false), state, blockedIn)

/**
 * A station being made ([stationId] null until it is saved) or its creator's edit of it: the title, country and
 * playlist as edited, beside what the service holds. Nothing is sent until [save]; a new station is created by it.
 */
@Stable
internal class StationEditor(
    private val stations: YmixStations,
    private val scope: CoroutineScope,
    private val log: Logger?,
    stationId: String?,
    seed: YmixStation?,
) {
    var stationId by mutableStateOf(stationId)
        private set

    /** The service's last word on the station; null until read, and for one never saved. */
    var mine by mutableStateOf<YmixMyStation?>(null)
        private set
    var title by mutableStateOf(TextFieldValue(seed?.title.orEmpty()))
        private set
    var country by mutableStateOf(seed?.country)
    var videos by mutableStateOf<List<DraftVideo>>(emptyList())
        private set

    /** The playlist as the service holds it, and its version; empty and null for a station never saved. */
    private var savedIds by mutableStateOf<List<String>>(emptyList())
    private var pver: Long? = null
    private var savedTitle by mutableStateOf(seed?.title.orEmpty())
    private var savedCountry by mutableStateOf(seed?.country)

    var loaded by mutableStateOf(stationId == null)
        private set
    var loadFailure by mutableStateOf<UiText?>(null)
        private set

    /** What a new station made from a playlist or the queue was read from ([startFrom]): the editor's Made from note. */
    var made by mutableStateOf<StationDraft?>(null)
        private set
    private var reading: (suspend () -> StationDraft)? = null
    private var loading: Job? = null

    /** The next page of the playlist a new station was made from is being read ([loadMore]). */
    var loadingMore by mutableStateOf(false)
        private set

    /** The playlist a new station was made from has more pages, and the station has room for their videos. */
    val canLoadMore: Boolean get() = made?.rest != null && videos.size < MAX_VIDEOS

    /** A save, going live, stopping or deleting is on its way. */
    var busy by mutableStateOf(false)
        private set

    val isNew: Boolean get() = stationId == null
    val trimmedTitle: String get() = title.text.trim()
    val titleValid: Boolean get() = codePointCount(trimmedTitle) in MIN_TITLE..MAX_TITLE
    val dirty: Boolean get() = trimmedTitle != savedTitle || country != savedCountry || videos.map { it.videoId } != savedIds
    val canSave: Boolean get() = titleValid && videos.isNotEmpty() && !busy

    /** A new station with videos, but too few to go live: it saves as a draft for now. */
    val draftOnly: Boolean get() = isNew && playableCount in 1 until MIN_LIVE_VIDEOS

    /** Videos that can play: what going live counts. */
    val playableCount: Int get() = videos.count { it.state.playable }
    val totalMs: Long get() = videos.sumOf { it.claim.durationMs }

    /** A new station from a playlist or the queue: the editor loads until [read] has its title and videos. */
    fun startFrom(read: suspend () -> StationDraft) {
        reading = read
        loaded = false
        load()
    }

    /** Reads the station's playlist and the creator's view of it, or a new station's [startFrom]. */
    fun load() {
        val id = stationId ?: return readDraft()
        loadFailure = null
        loading = scope.launch {
            try {
                coroutineScope {
                    val playlist = async { stations.playlist(id) }
                    val all = async { stations.mine() }
                    applyPlaylist(playlist.await())
                    all.await().stations.firstOrNull { it.station.id == id }?.let(::adopt)
                }
                loaded = true
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                log?.captureUnlessEnvironmental(error, "ymix: station playlist failed")
                loadFailure = ymixErrorText(error)
            }
        }
    }

    private fun readDraft() {
        val read = reading ?: return
        loadFailure = null
        loading = scope.launch {
            try {
                val draft = read()
                typeTitle(TextFieldValue(draft.title, TextRange(draft.title.length)))
                add(draft.videos.videos)
                made = draft
                reading = null
                loaded = true
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                log?.captureUnlessEnvironmental(error, "ymix: station draft failed")
                loadFailure = ymixErrorText(error)
            }
        }
    }

    /** The editor's page went: what [load] was still reading stops. */
    fun close() {
        loading?.cancel()
    }

    /** Reads the next page of the playlist a new station was made from and appends its videos; [made] counts it. */
    suspend fun loadMore() {
        val draft = made ?: return
        val rest = draft.rest ?: return
        if (loadingMore) return
        loadingMore = true
        try {
            val page = rest.next(videos.mapTo(HashSet()) { it.videoId }, (MAX_VIDEOS - videos.size).coerceAtLeast(0))
            add(page.videos.videos)
            made = draft + page
        } finally {
            loadingMore = false
        }
    }

    fun typeTitle(value: TextFieldValue) {
        title = if (codePointCount(value.text) > MAX_TITLE) value.copy(text = takeCodePoints(value.text, MAX_TITLE)) else value
    }

    /** Appends [claims] the playlist doesn't hold, live ones left out; the number left out because the station is full. */
    fun add(claims: List<YmixVideoClaim>): Int {
        val held = videos.mapTo(HashSet()) { it.videoId }
        val fresh = claims.filter { !it.live && held.add(it.videoId) }
        val room = (MAX_VIDEOS - videos.size).coerceAtLeast(0)
        videos = videos + fresh.take(room).map { DraftVideo(it) }
        return (fresh.size - room).coerceAtLeast(0)
    }

    fun remove(videoId: String) {
        videos = videos.filterNot { it.videoId == videoId }
    }

    fun move(from: Int, to: Int) {
        if (from !in videos.indices || to !in videos.indices) return
        videos = videos.toMutableList().also { it.add(to, it.removeAt(from)) }
    }

    fun shuffle() {
        videos = videos.shuffled()
    }

    /** Runs [block] beside the editor's one call at a time, in the section's scope so leaving the screen doesn't cancel it. */
    fun runBeside(block: suspend () -> Unit) {
        scope.launch { block() }
    }

    /** Runs [block] as the editor's one call at a time, in the section's scope so leaving the screen doesn't cancel it. */
    fun run(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                block()
            } finally {
                busy = false
            }
        }
    }

    /**
     * Writes the edits; a new station is created with them. New videos that don't fit beside the saved ones go in after
     * as many of those the draft dropped as make the room: no more, since an on-air station refuses a removal that
     * leaves it too few to play. A `live` refusal takes those videos out of the draft before it goes on to the caller.
     */
    suspend fun save() {
        val id = stationId
        val name = trimmedTitle
        try {
            if (id == null) {
                val sent = videos
                val created = stations.create(name, country, sent.map { it.claim })
                stationId = created.station.id
                adopt(created)
                savedIds = sent.map { it.videoId }
                return
            }
            if (name != savedTitle || country != savedCountry) {
                val chosen = country
                val edit = YmixStationEdit(
                    title = name.takeIf { it != savedTitle },
                    country = chosen.takeIf { it != savedCountry },
                    clearCountry = chosen == null && savedCountry != null,
                )
                adopt(stations.edit(id, edit))
            }
            val draft = videos
            val order = draft.map { it.videoId }
            val held = savedIds.toSet()
            val fresh = draft.filter { it.videoId !in held }
            val overflow = savedIds.size + fresh.size - MAX_VIDEOS
            if (overflow > 0) {
                val kept = order.toSet()
                val dropped = savedIds.filter { it !in kept }.take(overflow).toSet()
                val room = savedIds.filterNot { it in dropped }
                if (room.isNotEmpty()) reorder(id, room)
            }
            if (fresh.isNotEmpty()) {
                pver = stations.addVideos(id, fresh.map { it.claim })
                savedIds = savedIds + fresh.map { it.videoId }
            }
            if (order != savedIds) reorder(id, order)
        } catch (refusal: YmixRefusal) {
            if (refusal.reason == "live") refusal.videoIds?.toSet()?.let { live -> videos = videos.filterNot { it.videoId in live } }
            throw refusal
        }
    }

    /**
     * Makes [order] the saved playlist's. Refused `stale`, the playlist is read again: with the videos the editor held
     * as saved (a video's check moves the version too), the rows take their new flags and the reorder goes once more
     * on the new version; with other videos, the draft becomes the service's playlist and the refusal goes on.
     */
    private suspend fun reorder(id: String, order: List<String>) {
        pver = try {
            stations.reorder(id, pver ?: stations.playlist(id).pver, order)
        } catch (refusal: YmixRefusal) {
            if (refusal.reason != "stale") throw refusal
            val playlist = stations.playlist(id)
            if (playlist.videos.mapTo(HashSet()) { it.track.videoId } != savedIds.toSet()) {
                applyPlaylist(playlist)
                throw refusal
            }
            pver = playlist.pver
            val rows = playlist.videos.associateBy { it.track.videoId }
            videos = videos.map { video -> rows[video.videoId]?.let { video.copy(state = it.state, blockedIn = it.blockedIn) } ?: video }
            stations.reorder(id, playlist.pver, order)
        }
        savedIds = order
    }

    /** On air; the creator's view after it. */
    suspend fun goLive(): YmixMyStation {
        val id = stationId ?: error("going live before the station was saved")
        return stations.goLive(id).also(::adopt)
    }

    suspend fun stop(): YmixMyStation {
        val id = stationId ?: error("stopping a station never saved")
        return stations.stop(id).also(::adopt)
    }

    suspend fun delete() {
        stationId?.let { stations.delete(it) }
    }

    private fun applyPlaylist(playlist: YmixStationPlaylist) {
        pver = playlist.pver
        videos = playlist.videos.map { it.draft() }
        savedIds = videos.map { it.videoId }
    }

    /** The service's [station]; a title or country not edited here follows it. */
    private fun adopt(station: YmixMyStation) {
        mine = station
        if (trimmedTitle == savedTitle) title = TextFieldValue(station.station.title)
        if (country == savedCountry) country = station.station.country
        savedTitle = station.station.title
        savedCountry = station.station.country
    }

    companion object {
        const val MIN_TITLE = 2
        const val MAX_TITLE = 60
        const val MAX_VIDEOS = 200

        /** The videos that can play a station needs to go live. */
        const val MIN_LIVE_VIDEOS = 15
    }
}

/** The account's own stations ([YmixStations.mine]), shared by My stations and the host's station screen. */
@Stable
internal class MyStations(private val stations: YmixStations, private val scope: CoroutineScope, private val log: Logger?) {
    var items by mutableStateOf<List<YmixMyStation>?>(null)
        private set

    /** The bought tickets going live takes for a station not yet created; null until read. */
    var newLiveCost by mutableStateOf<Int?>(null)
        private set
    var failure by mutableStateOf<UiText?>(null)
        private set
    private var job: Job? = null

    fun refresh() {
        job?.cancel()
        failure = null
        job = scope.launch {
            try {
                read()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                log?.captureUnlessEnvironmental(error, "ymix: my stations failed")
                failure = ymixErrorText(error)
            }
        }
    }

    private suspend fun read() {
        val mine = stations.mine()
        items = mine.stations
        newLiveCost = mine.liveCost
    }

    /** The bought tickets going live takes for [stationId] (null: a station not yet created), when held. */
    fun liveCost(stationId: String?): Int? =
        if (stationId == null) newLiveCost else items?.firstOrNull { it.station.id == stationId }?.liveCost

    /** [liveCost] as the service has it now. */
    suspend fun freshLiveCost(stationId: String?): Int {
        read()
        return liveCost(stationId) ?: 0
    }

    /** The service's newer word on one of them. */
    fun put(station: YmixMyStation) {
        val id = station.station.id
        items = items?.let { held -> if (held.any { it.station.id == id }) held.map { if (it.station.id == id) station else it } else listOf(station) + held }
    }

    /** [station] went on or off air. What the others take to go live follows it, so the list is read again. */
    fun onAirChanged(station: YmixMyStation) {
        put(station)
        refresh()
    }

    /** [stationId] was deleted. What the others take to go live follows it, so the list is read again. */
    fun drop(stationId: String) {
        items = items?.filterNot { it.station.id == stationId }
        refresh()
    }

    fun clear() {
        job?.cancel()
        items = null
        newLiveCost = null
        failure = null
    }
}

/** A creator's call refused or failed, for the user: the stations' own reasons first, then the rest of ymix's. */
internal fun stationErrorText(error: Throwable): UiText {
    val refusal = error as? YmixRefusal ?: return ymixErrorText(error)
    return when (refusal.reason) {
        "title_length" -> UiText.Resource(Res.string.ymix_error_title_length)
        "title_not_allowed" -> UiText.Resource(Res.string.ymix_error_title_not_allowed)
        "too_fast" -> UiText.Resource(Res.string.ymix_error_station_too_fast)
        "too_few" -> (refusal.min ?: StationEditor.MIN_LIVE_VIDEOS).let { UiText.Plural(Res.plurals.ymix_error_too_few, it, it) }
        "too_many" -> (refusal.max ?: StationEditor.MAX_VIDEOS).let { UiText.Plural(Res.plurals.ymix_station_full, it, it) }
        "live" -> (refusal.videoIds?.size ?: 1).let { UiText.Plural(Res.plurals.ymix_live_removed, it, it) }
        "stale" -> UiText.Resource(Res.string.ymix_error_stale)
        "off_air" -> UiText.Resource(Res.string.ymix_error_off_air)
        "video_unavailable" -> UiText.Resource(Res.string.ymix_error_video_unavailable)
        "unknown_video" -> UiText.Resource(Res.string.ymix_error_unknown_video)
        "unpublished" -> UiText.Resource(Res.string.ymix_error_unpublished)
        "refund_blocked" -> UiText.Resource(Res.string.ymix_error_station_refund_blocked)
        "not_owner" -> UiText.Resource(Res.string.ymix_error_not_owner)
        else -> ymixErrorText(refusal)
    }
}

/**
 * A creator's call: true when it went through. A refusal [onRefusal] doesn't take is said as the service's reason,
 * anything else is logged and said by its code.
 */
internal suspend fun stationCall(
    log: Logger?,
    what: String,
    say: (String) -> Unit,
    onRefusal: (YmixRefusal) -> Boolean = { false },
    block: suspend () -> Unit,
): Boolean {
    try {
        block()
        return true
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (refusal: YmixRefusal) {
        if (!onRefusal(refusal)) say(stationErrorText(refusal).load())
    } catch (error: Exception) {
        log?.captureUnlessEnvironmental(error, "ymix: $what failed")
        say(stationErrorText(error).load())
    }
    return false
}

internal fun codePointCount(text: String): Int {
    var count = 0
    var index = 0
    while (index < text.length) {
        index += if (text[index].isHighSurrogate() && index + 1 < text.length && text[index + 1].isLowSurrogate()) 2 else 1
        count++
    }
    return count
}

private fun takeCodePoints(text: String, max: Int): String {
    var count = 0
    var index = 0
    while (index < text.length && count < max) {
        index += if (text[index].isHighSurrogate() && index + 1 < text.length && text[index + 1].isLowSurrogate()) 2 else 1
        count++
    }
    return text.substring(0, index)
}

/** ISO 3166-1 alpha-2: what a station's country may be. */
internal val StationCountries: List<String> = (
    "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ " +
        "CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO " +
        "FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE " +
        "JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO " +
        "MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW " +
        "PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM " +
        "TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW"
    ).split(' ')
