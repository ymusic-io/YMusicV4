package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.toSize
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.dynamicengine.yt.YtFeedItem
import io.ymusic.dynamicengine.yt.YtSection
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.ymix_join
import io.ymusic.ui.resources.ymix_nothing_found
import io.ymusic.ui.resources.ymix_search_stations
import io.ymusic.ui.resources.ymix_section
import io.ymusic.ui.resources.ymix_station_listened
import io.ymusic.ymix.YmixStation
import io.ymusic.ymix.YmixStationSongs
import io.ymusic.ymusicaccount.YmusicAccountState
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.stringResource

/**
 * Stations by title, by creator and by a song in their playlist, as the list's cards in the list's grid. A phone has
 * the app's search bar; a wide screen searches in the list's own bar, where its field was.
 */
@Composable
internal fun StationSearchScreen(ymix: YmixServices, search: StationSearch, onBack: () -> Unit, onOpen: (YmixStation) -> Unit, onAccount: () -> Unit) {
    var size by rememberScreenSize()
    val layout = stationScreenLayout(size)
    val account = (ymix.accounts.state.collectAsStateWithLifecycle().value as? YmusicAccountState.SignedIn)?.account
    val autoFocus = remember(search) { search.result == null }
    ReplaceAppBar(enabled = true) {
        val placeholder = stringResource(Res.string.ymix_search_stations)
        if (layout == StationListLayout.Phone) {
            SearchInputRow(search.field, onValue = search::type, onSubmit = { search.submit() }, onBack = onBack, autoFocus = autoFocus, placeholder = placeholder)
        } else {
            WideStationsBar(account?.nickname, onAccount, onBack) { field ->
                val focus = remember { FocusRequester() }
                CreatorSearchField(
                    search.field.text,
                    onValue = { search.type(TextFieldValue(it, TextRange(it.length))) },
                    placeholder,
                    field.focusRequester(focus),
                    onSubmit = search::submit,
                )
                if (autoFocus) LaunchedEffect(Unit) { focus.requestFocus() }
            }
        }
    }
    val density = LocalDensity.current
    Box(Modifier.fillMaxSize().background(DesignColors.Surface).onSizeChanged { size = with(density) { it.toSize().toDpSize() } }) {
        StationSearchResults(search, layout, onOpen)
    }
}

@Composable
internal fun StationSearchResults(search: StationSearch, layout: StationListLayout, onOpen: (YmixStation) -> Unit) {
    val result = search.result
    val failure = search.failure
    when {
        failure != null && result == null -> ListMessage(failure.resolve(), onRetry = search::submit)
        result == null -> if (search.searching) Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { ListSpinner() }
        result.all.isEmpty() -> ListMessage(stringResource(Res.string.ymix_nothing_found), onRetry = null)
        else -> {
            TrackScroll { search.grid.canScrollBackward }
            StationCardGrid(layout, search.grid, top = DesignSpacing.Space8, bottom = DesignSpacing.Space16 + LocalMiniPlayerInset.current) {
                stationCards(result.all, layout, onOpen)
            }
        }
    }
}

/** The sizes of the feed's own items ([FeedListItem], [FeedGridCard]), which a station among them takes. */
private object StationItemMetrics {
    val SquareThumb = 92.dp
    val WideThumb = DpSize(160.dp, 90.dp)
    val ListThumbCorner = 6.dp
    val GridThumbCorner = 5.dp
    val GridCardCorner = 12.dp
}

/**
 * A station as a row of the feed's list: its picture, 16:9 when [wide], stacked as a playlist's and under the ymix
 * tag, beside [title] and [StationItemLine].
 */
@Composable
private fun StationListItem(station: YmixStation, title: String, onJoin: (YmixStation) -> Unit, modifier: Modifier, wide: Boolean, compactTitle: Boolean) {
    Row(
        modifier.fillMaxWidth()
            .clickable(onClickLabel = stringResource(Res.string.ymix_join)) { onJoin(station) }
            .a11yRowLabel(stationItemLabel(station, title))
            .padding(horizontal = DesignSpacing.MarginCompact, vertical = DesignSpacing.ListRowVertical),
    ) {
        val thumb = if (wide) Modifier.size(StationItemMetrics.WideThumb) else Modifier.size(StationItemMetrics.SquareThumb)
        StationItemThumb(station, thumb.playlistStack(), StationItemMetrics.ListThumbCorner)
        Column(Modifier.weight(1f).padding(start = DesignSpacing.Space16).a11ySilent()) {
            Text(
                title,
                style = if (compactTitle) ListTitleCompactStyle else ListTitleStyle,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            StationItemLine(station, ListSubStyle, Modifier.padding(top = DesignSpacing.Space4))
        }
    }
}

/** A station as a card of the feed's grid: its 16:9 picture, stacked as a playlist's and under the ymix tag, over [title] and [StationItemLine]. */
@Composable
private fun StationGridCard(station: YmixStation, title: String, onJoin: (YmixStation) -> Unit, modifier: Modifier, inset: Dp) {
    Column(
        modifier.focusClip(RoundedCornerShape(StationItemMetrics.GridCardCorner))
            .clickable(onClickLabel = stringResource(Res.string.ymix_join)) { onJoin(station) }
            .a11yRowLabel(stationItemLabel(station, title))
            .padding(inset),
    ) {
        Box(Modifier.fillMaxWidth()) {
            PlaylistStackTab()
            StationItemThumb(station, Modifier.fillMaxWidth().aspectRatio(16f / 9f), StationItemMetrics.GridThumbCorner)
        }
        Column(Modifier.fillMaxWidth().padding(top = DesignSpacing.Space8).a11ySilent()) {
            Text(title, style = GridTitleStyle, maxLines = 2, overflow = TextOverflow.Ellipsis)
            StationItemLine(station, GridSubStyle, Modifier.padding(top = DesignSpacing.Space4))
        }
    }
}

/** The station's playing song, the ymix tag in its corner as far in as the feed's duration badge is in its own. */
@Composable
private fun StationItemThumb(station: YmixStation, modifier: Modifier, corner: Dp) {
    Box(modifier) {
        StationThumb(station, Modifier.fillMaxSize(), corner)
        YmixThumbTag(Modifier.align(Alignment.BottomEnd).padding(DesignSpacing.Space4))
    }
}

/** The people who ever listened, as a station card counts them, then "· Lofi nights": the name gives way, the count never. */
@Composable
private fun StationItemLine(station: YmixStation, style: TextStyle, modifier: Modifier = Modifier) {
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        StationStats(null, station.listened, null, Modifier.alignByBaseline(), style.fontSize.value)
        Text(
            "· ${station.title}",
            Modifier.weight(1f, fill = false).alignByBaseline(),
            style = style,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun stationItemLabel(station: YmixStation, title: String): String = listOf(
    title,
    stringResource(Res.string.ymix_section),
    station.title,
    stringResource(Res.string.ymix_station_listened, compactCount(station.listened)),
).joinToString(", ")

/** A [station] among a search's results, after the video titled [title], which it is about to play. */
internal data class StationAhead(val station: YmixStation, val title: String)

/** The most stations a search's results hold. */
private const val STATIONS_AMONG_RESULTS_MAX = 2

/** How long after a search's results land an answer about its stations still adds to them. */
private const val LATE_STATIONS_MS = 1_000L

/**
 * [found] among [page]'s videos, by the id of the video each follows: from the top, a video takes the first station in
 * [found]'s order that starts it and has no place yet, up to [STATIONS_AMONG_RESULTS_MAX] stations.
 */
internal fun placeStations(page: List<YtSection>, found: List<YmixStationSongs>): Map<String, StationAhead> {
    val placed = LinkedHashMap<String, StationAhead>()
    if (found.isEmpty()) return placed
    val taken = HashSet<String>()
    for (section in page) {
        if (section.layout == YtSection.LAYOUT_TAGS || section.layout == YtSection.LAYOUT_CAROUSEL) continue
        for (item in section.items) {
            if (item.kind != YtFeedItem.KIND_VIDEO || item.id in placed) continue
            val entry = found.firstOrNull { entry -> entry.station.id !in taken && item.id in entry.videoIds } ?: continue
            taken += entry.station.id
            placed[item.id] = StationAhead(entry.station, item.title)
            if (placed.size == STATIONS_AMONG_RESULTS_MAX) return placed
        }
    }
    return placed
}

/**
 * The stations about to play a song a search matched, for its results to hold. Each load of the results from the top
 * asks at its start, for the query it loads, and the answer is that load's alone: the results never wait for it, and
 * one later than [LATE_STATIONS_MS] after they landed is dropped. A failed ask is logged and finds nothing.
 */
@Stable
internal class SearchStationSongs(
    scope: CoroutineScope,
    private val pager: Pager,
    private val log: Logger?,
    private val query: () -> String?,
    ask: (suspend (query: String) -> List<YmixStationSongs>?)?,
) {
    private val answers = mutableStateMapOf<Int, List<YmixStationSongs>>()
    private val job = ask?.let { scope.launch { pager.loads.collectLatest { load -> follow(load, it) } } }

    /** The answer for the results of [load], once it came in time. */
    fun found(load: Int): List<YmixStationSongs>? = answers[load]

    fun close() {
        job?.cancel()
    }

    private suspend fun follow(load: Int, ask: suspend (query: String) -> List<YmixStationSongs>?) {
        val text = query()?.takeIf { load > 0 } ?: return
        coroutineScope {
            val asking = launch { asked(text, ask)?.let { answers[load] = it } }
            pager.state.first { it is Pager.State.Ready && it.load == load }
            delay(LATE_STATIONS_MS)
            asking.cancel()
            answers.keys.retainAll { it == load }
        }
    }

    private suspend fun asked(text: String, ask: suspend (query: String) -> List<YmixStationSongs>?): List<YmixStationSongs>? = try {
        ask(text)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (error: Exception) {
        log?.log(Logger.Level.WARN, "ymix: search station songs failed", error)
        null
    }
}

/**
 * The stations among [session]'s results while ymix is on, by the id of the video each follows ([placeStations] over
 * the results' first page), each a row or a card of the feed's own that opens its station.
 */
@Composable
internal fun rememberStationInserts(graph: AppGraph, session: SearchSession, onJoin: (YmixStation) -> Unit): Map<String, FeedInsert> {
    val ymix = graph.ymix.collectAsStateWithLifecycle().value ?: return emptyMap()
    val enabled by ymix.room.enabled.collectAsStateWithLifecycle()
    val state by session.pager.state.collectAsStateWithLifecycle()
    val ready = state as? Pager.State.Ready
    val found = ready?.let { session.stationSongs.found(it.load) }
    val join by rememberUpdatedState(onJoin)
    if (!enabled || ready == null || found == null) return emptyMap()
    return remember(ready.firstPage, found) {
        placeStations(ready.firstPage, found).mapValues { (_, ahead) ->
            FeedInsert(
                key = "station:" + ahead.station.id,
                row = { modifier, wide, compactTitle -> StationListItem(ahead.station, ahead.title, { join(it) }, modifier, wide, compactTitle) },
                card = { modifier, inset -> StationGridCard(ahead.station, ahead.title, { join(it) }, modifier, inset) },
            )
        }
    }
}
