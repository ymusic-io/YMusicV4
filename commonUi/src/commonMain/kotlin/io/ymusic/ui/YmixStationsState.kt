package io.ymusic.ui

import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.input.TextFieldValue
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.ymix_off_unplayable
import io.ymusic.ymix.YmixStation
import io.ymusic.ymix.YmixStationCountries
import io.ymusic.ymix.YmixStationSearch
import io.ymusic.ymix.YmixStationSort
import io.ymusic.ymix.YmixStations
import io.ymusic.ymusicaccount.YmusicAccountState
import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.getString
import projectcommon.log.captureUnlessEnvironmental
import kotlin.time.TimeSource

/** A page of the ymix section over the station list. */
internal sealed interface StationPage {
    /** Stations by title and by a song in them; keeps its query and results while a station opened from it shows. */
    class Search(val search: StationSearch) : StationPage

    /**
     * One station, [seed] what the page that opened it knew of it, shown until the station's own state comes.
     * [returnTo] leads back to where it was opened from when that is outside the ymix section.
     */
    class Station(val stationId: String, val seed: YmixStation?, var returnTo: (() -> Unit)? = null) : StationPage

    /** The account's own stations. */
    data object Mine : StationPage

    /** A new station, or its creator's edit of one. */
    class Editor(val editor: StationEditor) : StationPage
}

/**
 * The ymix section's state, kept by its [YmixServices] so it outlives the screen: the station list's browsing and
 * the pages opened over it, newest last. What it holds of an account follows the signed-in one ([accountId]).
 */
@Stable
internal class YmixStationsUi(
    private val stations: YmixStations,
    accounts: YmusicAccounts,
    private val scope: CoroutineScope,
    private val log: Logger?,
) {
    val pages = mutableStateListOf<StationPage>()
    val browser = StationBrowser(stations, scope, log)
    val mine = MyStations(stations, scope, log)

    /** The signed-in ymix account [mine] is read for, null signed out; a change of it has emptied [mine] already. */
    var accountId by mutableStateOf(accounts.state.value.signedInId())
        private set

    /** The account last signed in: the open editors of saved stations are its. */
    private var owner = accountId

    init {
        scope.launch { accounts.state.collect { follow(it.signedInId()) } }
    }

    val top: StationPage? get() = pages.lastOrNull()

    /** A Create station from a playlist or the queue whose sign-in went through elsewhere: the section opens it. */
    var pendingCreate by mutableStateOf<StationCreate?>(null)

    fun copies(reads: CoroutineScope, log: Logger?, say: (String) -> Unit) = StationCopies(stations, reads, scope, log, say)

    fun back() {
        val closed = pages.lastOrNull() ?: return
        close(closed)
        (closed as? StationPage.Station)?.returnTo?.invoke()
    }

    /** [page] goes; an editor stops what it was still reading. */
    fun close(page: StationPage) {
        if (pages.remove(page)) (page as? StationPage.Editor)?.editor?.close()
    }

    /**
     * Signing out keeps the pages, so a session that ends mid-edit loses no draft; another account signing in closes
     * the editors of the stations of the one before.
     */
    private fun follow(signedIn: Long?) {
        if (signedIn == accountId) return
        accountId = signedIn
        mine.clear()
        if (signedIn == null || signedIn == owner) return
        owner = signedIn
        pages.filter { it is StationPage.Editor && !it.editor.isNew }.forEach(::close)
    }

    /**
     * Opens [stationId] over the current page; one already open further down moves up. Opened from outside the ymix
     * section, back from it runs [returnTo] instead of landing on the page below.
     */
    fun openStation(stationId: String, seed: YmixStation?, returnTo: (() -> Unit)? = null) {
        pages.removeAll { it is StationPage.Station && it.stationId == stationId }
        pages += StationPage.Station(stationId, seed, returnTo)
    }

    /** The section was left another way: back from a station opened from outside stays in the section. */
    fun forgetReturns() {
        pages.forEach { (it as? StationPage.Station)?.returnTo = null }
    }

    /** The search page, the one already open when there is one. */
    fun openSearch() {
        val open = pages.indexOfFirst { it is StationPage.Search }
        if (open >= 0) pages += pages.removeAt(open) else pages += StationPage.Search(StationSearch(stations, scope, log))
    }

    fun open(page: StationPage) {
        pages.remove(page)
        pages += page
    }

    /** The new station's editor: the draft already open when there is one. */
    fun openCreate() {
        val open = pages.indexOfFirst { it is StationPage.Editor && it.editor.isNew }
        if (open >= 0) pages += pages.removeAt(open) else pages += StationPage.Editor(StationEditor(stations, scope, log, null, null))
    }

    /** A new station's editor filled from [create]'s playlist or queue. An open draft stays below it. */
    fun openCreate(create: StationCreate) {
        val editor = StationEditor(stations, scope, log, null, null)
        editor.startFrom(create.read)
        pages += StationPage.Editor(editor)
    }

    /** [stationId]'s editor, over the current page: the one already open when it holds unsaved edits, else a fresh read. */
    fun openEditor(stationId: String, seed: YmixStation?) {
        val held = pages.filterIsInstance<StationPage.Editor>().filter { it.editor.stationId == stationId }
        val unsaved = held.firstOrNull { it.editor.dirty }
        if (unsaved != null) {
            open(unsaved)
            return
        }
        held.forEach(::close)
        val editor = StationEditor(stations, scope, log, stationId, seed)
        editor.load()
        pages += StationPage.Editor(editor)
    }

    /** [page] gives way to [stationId]'s screen, as a station just saved or gone live opens. */
    fun replaceWithStation(page: StationPage, stationId: String, seed: YmixStation?) {
        close(page)
        openStation(stationId, seed)
    }

    /** A deleted station's pages go. */
    fun closeStation(stationId: String) {
        pages.filter { (it is StationPage.Station && it.stationId == stationId) || (it is StationPage.Editor && it.editor.stationId == stationId) }
            .forEach(::close)
    }
}

private fun YmusicAccountState.signedInId(): Long? = (this as? YmusicAccountState.SignedIn)?.account?.id

/**
 * The station list: on-air stations in [sort] order, of [country] (null for all), a page at a time. It opens on the
 * caller's country ([YmixStationCountries.opensOn]).
 */
@Stable
internal class StationBrowser(private val stations: YmixStations, private val scope: CoroutineScope, private val log: Logger?) {
    var sort by mutableStateOf(YmixStationSort.RECOMMENDED)
        private set
    var country by mutableStateOf<String?>(null)
        private set
    var countries by mutableStateOf<YmixStationCountries?>(null)
        private set
    var items by mutableStateOf<List<YmixStation>>(emptyList())
        private set

    /** A first page for [sort] and [country] is on screen. */
    var loaded by mutableStateOf(false)
        private set
    var loadingMore by mutableStateOf(false)
        private set
    var failure by mutableStateOf<UiText?>(null)
        private set
    var moreFailure by mutableStateOf<UiText?>(null)
        private set
    var next by mutableStateOf<String?>(null)
        private set
    val grid = LazyGridState()

    private var job: Job? = null
    private var loadedAt: TimeSource.Monotonic.ValueTimeMark? = null

    /**
     * The list comes on screen: the first page, or a fresh one once the shown one is [STALE_MS] old and the grid stands
     * at its top, where a new first page moves nothing under the reader.
     */
    fun show() {
        if (job?.isActive == true) return
        val at = loadedAt
        val atTop = grid.firstVisibleItemIndex == 0 && grid.firstVisibleItemScrollOffset == 0
        if (at == null || (atTop && at.elapsedNow().inWholeMilliseconds > STALE_MS)) refresh()
    }

    fun refresh() {
        job?.cancel()
        failure = null
        job = scope.launch {
            try {
                if (countries == null) {
                    val known = stations.countries()
                    countries = known
                    country = known.opensOn
                }
                val page = stations.list(sort, country, null)
                items = page.items.distinctBy { it.id }
                next = page.next
                moreFailure = null
                loaded = true
                loadedAt = TimeSource.Monotonic.markNow()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                log?.captureUnlessEnvironmental(error, "ymix: station list failed")
                failure = ymixErrorText(error)
            }
        }
    }

    /** The countries' counts again, for the country menu. */
    fun refreshCountries() {
        scope.launch {
            try {
                countries = stations.countries()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                log?.log(Logger.Level.WARN, "ymix: station countries failed", error)
            }
        }
    }

    fun select(sort: YmixStationSort) {
        if (sort == this.sort) return
        this.sort = sort
        restart()
    }

    fun selectCountry(country: String?) {
        if (country == this.country) return
        this.country = country
        restart()
    }

    private fun restart() {
        loaded = false
        items = emptyList()
        next = null
        scope.launch { grid.scrollToItem(0) }
        refresh()
    }

    fun loadMore() {
        val offset = next ?: return
        if (loadingMore || job?.isActive == true) return
        loadingMore = true
        moreFailure = null
        job = scope.launch {
            try {
                val page = stations.list(sort, country, offset)
                items = (items + page.items).distinctBy { it.id }
                next = page.next
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                log?.captureUnlessEnvironmental(error, "ymix: station list page failed")
                moreFailure = ymixErrorText(error)
            } finally {
                loadingMore = false
            }
        }
    }

    private companion object {
        /** The service's list is a snapshot at most 5 s old; coming back after this long reads it again. */
        const val STALE_MS = 30_000L
    }
}

/** The station search page: [field] as typed, searched [SEARCH_DELAY_MS] after the typing stops. */
@Stable
internal class StationSearch(private val stations: YmixStations, private val scope: CoroutineScope, private val log: Logger?) {
    var field by mutableStateOf(TextFieldValue(""))
        private set
    var result by mutableStateOf<YmixStationSearch?>(null)
        private set

    /** A new one with each [result], so every result opens at its top. */
    var grid by mutableStateOf(LazyGridState())
        private set
    var searching by mutableStateOf(false)
        private set
    var failure by mutableStateOf<UiText?>(null)
        private set
    private var job: Job? = null

    fun type(value: TextFieldValue) {
        val changed = value.text != field.text
        field = value
        if (changed) search(value.text, SEARCH_DELAY_MS)
    }

    fun submit() = search(field.text, 0)

    private fun search(query: String, delayMs: Long) {
        job?.cancel()
        val text = query.trim()
        if (text.length < MIN_QUERY) {
            searching = false
            result = null
            failure = null
            return
        }
        job = scope.launch {
            delay(delayMs)
            searching = true
            failure = null
            try {
                result = stations.search(text)
                grid = LazyGridState()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                log?.captureUnlessEnvironmental(error, "ymix: station search failed")
                result = null
                failure = ymixErrorText(error)
            } finally {
                if (job === coroutineContext.job) searching = false
            }
        }
    }

    private companion object {
        const val SEARCH_DELAY_MS = 400L
        const val MIN_QUERY = 2
    }
}

/**
 * A station's Save as YouTube playlist and Download (FP-save-playlist*.dc.html), for anyone: each reads the station's
 * videos first ([reading] meanwhile), then opens the queue's Save as YouTube playlist dialog or the playlist download
 * page. A failed read is said. The read runs in [reads], the screen's scope, so nothing opens once the screen is left;
 * the download page's pager lives in [pagers], which outlives the screen.
 */
@Stable
internal class StationCopies(
    private val stations: YmixStations,
    private val reads: CoroutineScope,
    private val pagers: CoroutineScope,
    private val log: Logger?,
    private val say: (String) -> Unit,
) {
    var reading by mutableStateOf(false)
        private set

    fun saveAsPlaylist(stationId: String, actions: YtPlaylistActions) = read("station videos to save") {
        val ids = stationVideoIds(stations, stationId)
        if (ids.isEmpty()) say(getString(Res.string.ymix_off_unplayable)) else actions.saveAsPlaylist(ids)
    }

    fun download(stationId: String, open: (title: String, pager: Pager) -> Unit) = read("station videos to download") {
        val videos = stations.videos(stationId)
        open(videos.title, stationDownloadPager(videos, pagers))
    }

    private fun read(what: String, block: suspend () -> Unit) {
        if (reading) return
        reading = true
        reads.launch {
            try {
                stationCall(log, what, say, block = block)
            } finally {
                reading = false
            }
        }
    }
}
