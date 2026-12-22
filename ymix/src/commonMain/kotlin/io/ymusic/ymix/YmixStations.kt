package io.ymusic.ymix

import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.codePointCount
import kmpcommon.getCodePointAt
import kmpcommon.utfCodePointSize

/**
 * Stations over REST (docs/ymix/station-protocol.md): browsing them, liking them, and the creator's own. Listening goes
 * through [YmixRoom.join] with the station's id. Browsing sends the session when there is one; the creator's calls and
 * likes need it, and an `unauthorized` answer ends it ([YmusicAccounts.sessionEnded]).
 */
class YmixStations(
    private val api: YmixApi,
    private val accounts: YmusicAccounts?,
    private val room: YmixRoom,
) {
    /** On-air stations in [sort] order from [offset] (a page's `next`, null for the first); [country]'s only when given. */
    suspend fun list(sort: YmixStationSort, country: String?, offset: String?): YmixPage<YmixStation> =
        maybeAuthed { api.stations(it, sort, country, offset) }

    suspend fun countries(): YmixStationCountries = maybeAuthed { api.stationCountries(it) }

    /** On-air stations by title or by a song in them; a [query] under 2 characters finds nothing, past 100 it is cut. */
    suspend fun search(query: String): YmixStationSearch {
        val text = searchText(query) ?: return YmixStationSearch(emptyList(), emptyList())
        return maybeAuthed { api.searchStations(it, text) }
    }

    /**
     * On-air stations whose playlist holds a song whose title matches [query], at most 10, the most liked first;
     * [query] within [search]'s limits.
     */
    suspend fun searchSongs(query: String): List<YmixStationSongs> {
        val text = searchText(query) ?: return emptyList()
        return maybeAuthed { api.searchStationSongs(it, text) }
    }

    /** Any station, off air too, and whether the signed-in account likes it. */
    suspend fun get(stationId: String): YmixStationDetail = maybeAuthed { api.station(it, stationId) }

    /** Any station's playlist to save as a playlist, signed in or not. */
    suspend fun videos(stationId: String): YmixStationVideos = maybeAuthed { api.stationVideos(it, stationId) }

    /** Signed out, refused `unauthorized`: liking takes an account. */
    suspend fun like(stationId: String): YmixStationLike = authed { api.likeStation(it, stationId) }

    suspend fun unlike(stationId: String): YmixStationLike = authed { api.unlikeStation(it, stationId) }

    /** The account's stations, on air first, and what going live takes for one not yet created. */
    suspend fun mine(): YmixMyStations = authed { api.myStations(it) }

    /** A new station, off air until [goLive], playing [videos] (1–200) in this order. */
    suspend fun create(title: String, country: String?, videos: List<YmixVideoClaim>): YmixMyStation =
        authed { api.createStation(it, title, country, videos) }

    suspend fun edit(stationId: String, edit: YmixStationEdit): YmixMyStation = authed { api.editStation(it, stationId, edit) }

    suspend fun playlist(stationId: String): YmixStationPlaylist = authed { api.stationPlaylist(it, stationId) }

    /** Appends [videos]; those the playlist holds already are left out. The playlist's new pver. */
    suspend fun addVideos(stationId: String, videos: List<YmixVideoClaim>): Long = authed { api.addStationVideos(it, stationId, videos) }

    /**
     * Makes [videoIds] the playlist's order (a video left out is removed), as edited from the playlist at [pver]; refused
     * `stale` when it changed since: read it again. The playlist's new pver.
     */
    suspend fun reorder(stationId: String, pver: Long, videoIds: List<String>): Long = authed { api.reorderStation(it, stationId, pver, videoIds) }

    /** [videoId] plays now for everyone, and the order carries on from it. */
    suspend fun jump(stationId: String, videoId: String) {
        authed { api.jumpStation(it, stationId, videoId) }
    }

    /**
     * On air. While another of the account's stations is on air, a station that hasn't paid before takes 1 bought
     * ticket ([YmixMyStation.liveCost]), and is refused `no_ticket` without one. The account in the answer lands in
     * [YmixRoom.me] at once.
     */
    suspend fun goLive(stationId: String): YmixMyStation = authed { token ->
        api.goLive(token, stationId).also { if (accounts?.sessionToken() == token) room.applyAccount(it.me) }.station
    }

    /** Off air; the running play finishes. */
    suspend fun stop(stationId: String): YmixMyStation = authed { api.stopStation(it, stationId) }

    /** The station, its playlist and its likes, for good. */
    suspend fun delete(stationId: String) {
        authed { api.deleteStation(it, stationId) }
    }

    private suspend fun <T> authed(call: suspend (token: String) -> T): T {
        val token = accounts?.sessionToken() ?: throw YmixRefusal("unauthorized", 401)
        try {
            return call(token)
        } catch (refusal: YmixRefusal) {
            if (refusal.reason == "unauthorized") accounts.sessionEnded(token)
            throw refusal
        }
    }

    /** With the session when there is one; a dead one ends and the call goes again without it. */
    private suspend fun <T> maybeAuthed(call: suspend (token: String?) -> T): T {
        val token = accounts?.sessionToken() ?: return call(null)
        try {
            return call(token)
        } catch (refusal: YmixRefusal) {
            if (refusal.reason != "unauthorized") throw refusal
            accounts.sessionEnded(token)
        }
        return call(null)
    }

    /** [query] as a search sends it; null when too short to search. */
    private fun searchText(query: String): String? =
        query.trim().takeCodePoints(MAX_QUERY_CODE_POINTS).takeIf { it.codePointCount() >= MIN_QUERY_CODE_POINTS }

    private companion object {
        const val MIN_QUERY_CODE_POINTS = 2
        const val MAX_QUERY_CODE_POINTS = 100
    }
}

/** The first [max] code points, never splitting a surrogate pair. */
private fun String.takeCodePoints(max: Int): String {
    var end = 0
    var taken = 0
    while (end < length && taken < max) {
        end += getCodePointAt(end).utfCodePointSize()
        taken++
    }
    return substring(0, end)
}
