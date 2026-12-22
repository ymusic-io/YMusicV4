package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.dynamicengine.yt.YtFeedItem
import io.ymusic.dynamicengine.yt.YtFeedPage
import io.ymusic.dynamicengine.yt.YtLinkTarget
import io.ymusic.dynamicengine.yt.YtSection
import io.ymusic.dynamicengine.yt.extractChannelDetail
import io.ymusic.dynamicengine.yt.extractPlaylistDetail
import io.ymusic.dynamicengine.yt.extractVideoMeta
import io.ymusic.dynamicengine.yt.search
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.badge_live
import io.ymusic.ui.resources.cd_back
import io.ymusic.ui.resources.cd_close
import io.ymusic.ui.resources.dialog_ok_done
import io.ymusic.ui.resources.search_youtube
import io.ymusic.ui.resources.ymix_add_all
import io.ymusic.ui.resources.ymix_add_videos
import io.ymusic.ui.resources.ymix_add_videos_link
import io.ymusic.ui.resources.ymix_add_videos_playlists
import io.ymusic.ui.resources.ymix_add_videos_search
import io.ymusic.ui.resources.ymix_add_videos_search_empty
import io.ymusic.ui.resources.ymix_cd_add_video
import io.ymusic.ui.resources.ymix_cd_cant_add_live
import io.ymusic.ui.resources.ymix_error_not_found
import io.ymusic.ui.resources.ymix_link_hint
import io.ymusic.ui.resources.ymix_link_unknown
import io.ymusic.ui.resources.ymix_live_cant_go_in
import io.ymusic.ui.resources.ymix_new_go_to_end
import io.ymusic.ui.resources.ymix_nothing_found
import io.ymusic.ui.resources.ymix_playlists_empty
import io.ymusic.ui.resources.ymix_playlists_signed_out
import io.ymusic.ui.resources.ymix_station_full
import io.ymusic.ui.resources.ymix_video_count
import io.ymusic.ymix.YmixVideoClaim
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.StringResource
import org.jetbrains.compose.resources.getPluralString
import org.jetbrains.compose.resources.getString
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource
import projectcommon.error.errorCode
import projectcommon.log.captureUnlessEnvironmental

internal enum class AddTab(val label: StringResource) {
    Search(Res.string.ymix_add_videos_search),
    Playlists(Res.string.ymix_add_videos_playlists),
    Link(Res.string.ymix_add_videos_link),
}

/** A YouTube feed read a page at a time, its [kind] items only, once each. */
@Stable
internal class FeedPages(private val scope: CoroutineScope, private val log: Logger?, private val what: String, private val kind: String) {
    var items by mutableStateOf<List<YtFeedItem>?>(null)
        private set
    var failure by mutableStateOf<UiText?>(null)
        private set
    var loadingMore by mutableStateOf(false)
        private set
    var started by mutableStateOf(false)
        private set
    var loadingAll by mutableStateOf(false)
        private set
    private var next by mutableStateOf<String?>(null)
    val more: Boolean get() = next != null
    private var fetch: (suspend (continuation: String?) -> YtFeedPage)? = null
    private var job: Job? = null

    fun start(delayMs: Long = 0, fetch: suspend (continuation: String?) -> YtFeedPage) {
        job?.cancel()
        this.fetch = fetch
        items = null
        next = null
        failure = null
        started = true
        job = scope.launch {
            delay(delayMs)
            load(null)
        }
    }

    fun loadMore() {
        val token = next ?: return
        if (job?.isActive == true || failure != null) return
        loadingMore = true
        job = scope.launch {
            try {
                load(token)
            } finally {
                loadingMore = false
            }
        }
    }

    /**
     * Reads the pages left until the rows are [enough] or none is left, then hands [done] all rows; a failed page stops
     * it and shows like any other.
     */
    fun loadAll(enough: (List<YtFeedItem>) -> Boolean, done: (List<YtFeedItem>) -> Unit) {
        if (loadingAll || items == null || fetch == null) return
        job?.cancel()
        loadingAll = true
        job = scope.launch {
            try {
                while (!enough(items.orEmpty())) {
                    val token = next ?: break
                    load(token)
                    if (failure != null) return@launch
                }
                done(items.orEmpty())
            } finally {
                loadingAll = false
            }
        }
    }

    fun retry() {
        val read = fetch ?: return
        if (items == null) {
            start(fetch = read)
        } else {
            failure = null
            loadMore()
        }
    }

    fun clear() {
        job?.cancel()
        fetch = null
        items = null
        next = null
        failure = null
        started = false
    }

    private suspend fun load(continuation: String?) {
        val read = fetch ?: return
        failure = null
        try {
            val page = read(continuation)
            val held = items.orEmpty()
            val ids = held.mapTo(HashSet()) { it.id }
            items = held + page.sections.flatMap { it.items }.filter { it.kind == kind && ids.add(it.id) }
            next = page.continuation
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            log?.captureUnlessEnvironmental(error, "ymix: $what failed")
            failure = errorText(error.errorCode() ?: "E94016")
        }
    }
}

/**
 * Add videos (ST-add*.dc.html) for [editor]: YouTube search, the signed-in YouTube account's playlists, or a pasted
 * link. A tap adds a video to the end of the draft or takes it out again; a row without a length asks YouTube for it.
 */
@Stable
internal class AddVideosState(
    private val graph: AppGraph,
    val editor: StationEditor,
    private val scope: CoroutineScope,
    private val log: Logger?,
    private val say: (String) -> Unit,
) {
    var tab by mutableStateOf(AddTab.Search)
    val youTubeSignedIn: StateFlow<Boolean> get() = graph.account.signedIn
    var query by mutableStateOf("")
        private set
    val search = FeedPages(scope, log, "station video search", YtFeedItem.KIND_VIDEO)
    val playlists = FeedPages(scope, log, "station playlists", YtFeedItem.KIND_PLAYLIST)
    var openPlaylist by mutableStateOf<YtFeedItem?>(null)
        private set
    val playlist = FeedPages(scope, log, "station playlist videos", YtFeedItem.KIND_VIDEO)
    var link by mutableStateOf("")
        private set
    val linked = FeedPages(scope, log, "station link", YtFeedItem.KIND_VIDEO)
    var linkFailure by mutableStateOf<UiText?>(null)
        private set
    var resolving by mutableStateOf(false)
        private set

    /** Videos whose length is being asked for before they go in. */
    var looking by mutableStateOf<Set<String>>(emptySet())
        private set
    private var linkJob: Job? = null

    fun type(value: String) {
        val changed = value.trim() != query.trim()
        query = value
        if (changed) searchNow(SEARCH_DELAY_MS)
    }

    fun searchNow(delayMs: Long = 0) {
        val text = query.trim()
        if (text.length < MIN_QUERY) {
            search.clear()
            return
        }
        search.start(delayMs) { continuation -> graph.engines.search(query = text, continuation = continuation, logger = log) }
    }

    fun showPlaylists() {
        if (!playlists.started) playlists.start { continuation -> graph.engines.extractChannelDetail(OWN_PLAYLISTS, continuation, log) }
    }

    fun open(item: YtFeedItem) {
        val url = item.url ?: return
        openPlaylist = item
        playlist.start { continuation -> graph.engines.extractPlaylistDetail(url, continuation, log) }
    }

    fun closePlaylist() {
        openPlaylist = null
        playlist.clear()
    }

    fun typeLink(value: String) {
        link = value
        linkFailure = null
    }

    fun resolveLink() {
        val url = link.trim()
        if (url.isEmpty()) return
        linkJob?.cancel()
        linked.clear()
        linkFailure = null
        resolving = true
        linkJob = scope.launch {
            try {
                when (val resolution = resolveIncomingLink(graph, url, log)) {
                    is LinkResolution.Failed -> linkFailure = errorText(resolution.code)
                    is LinkResolution.Resolved -> when (val target = resolution.target) {
                        is YtLinkTarget.Video -> {
                            val listUrl = target.playlistUrl
                            if (listUrl != null) {
                                linked.start { continuation -> graph.engines.extractPlaylistDetail(listUrl, continuation, log) }
                            } else {
                                linked.start { YtFeedPage(listOf(YtSection(items = listOf(target.item)))) }
                            }
                        }
                        is YtLinkTarget.Playlist -> linked.start { continuation -> graph.engines.extractPlaylistDetail(target.url, continuation, log) }
                        else -> linkFailure = UiText.Resource(Res.string.ymix_link_unknown)
                    }
                }
            } finally {
                resolving = false
            }
        }
    }

    fun added(videoId: String): Boolean = editor.videos.any { it.videoId == videoId }

    fun toggle(item: YtFeedItem) {
        when {
            item.live || item.id in looking -> {}
            added(item.id) -> editor.remove(item.id)
            else -> add(listOf(item))
        }
    }

    /**
     * Every row of [pages] not in the draft yet, in order, live ones left out, once its pages are read: all of them, or
     * enough to fill the station and show it is full.
     */
    fun addAll(pages: FeedPages) = pages.loadAll(
        enough = { items -> items.count(::addable) > StationEditor.MAX_VIDEOS - editor.videos.size },
    ) { items -> add(items.filter(::addable)) }

    private fun addable(item: YtFeedItem): Boolean = !item.live && !added(item.id) && item.id !in looking

    private fun add(items: List<YtFeedItem>) {
        val known = items.takeWhile { (it.durationMs ?: 0) > 0 }
        val rest = items.drop(known.size)
        if (!put(known.map { it.claim(it.durationMs ?: 0) }, more = rest.isNotEmpty()) || rest.isEmpty()) return
        looking = looking + rest.map { it.id }
        scope.launch {
            try {
                for ((index, item) in rest.withIndex()) {
                    val more = index < rest.lastIndex
                    val length = item.durationMs ?: 0
                    if (length > 0) {
                        looking = looking - item.id
                        if (!put(listOf(item.claim(length)), more)) return@launch
                        continue
                    }
                    val meta = try {
                        graph.engines.extractVideoMeta(item.id, log)
                    } catch (cancelled: CancellationException) {
                        throw cancelled
                    } catch (error: Exception) {
                        log?.captureUnlessEnvironmental(error, "ymix: station video meta failed")
                        say(errorText(error.errorCode() ?: "E94017").load())
                        return@launch
                    }
                    looking = looking - item.id
                    when {
                        meta.notFound -> say(getString(Res.string.ymix_error_not_found))
                        meta.live -> say(getString(Res.string.ymix_live_cant_go_in))
                        else -> {
                            val claim = YmixVideoClaim(item.id, meta.title.ifEmpty { item.title }, meta.channel.ifEmpty { item.channelTitle.orEmpty() }, meta.durationMs, live = false)
                            if (!put(listOf(claim), more)) return@launch
                        }
                    }
                }
            } finally {
                looking = looking - rest.map { it.id }.toSet()
            }
        }
    }

    /**
     * Puts [claims] in the draft. False once the station is full with some of them, or [more] rows after them, left
     * out, which it says.
     */
    private fun put(claims: List<YmixVideoClaim>, more: Boolean): Boolean {
        val full = editor.add(claims) > 0 || (more && editor.videos.size >= StationEditor.MAX_VIDEOS)
        if (full) scope.launch { say(getPluralString(Res.plurals.ymix_station_full, StationEditor.MAX_VIDEOS, StationEditor.MAX_VIDEOS)) }
        return !full
    }

    private fun YtFeedItem.claim(durationMs: Long) = YmixVideoClaim(id, title, channelTitle.orEmpty(), durationMs, live = false)

    private companion object {
        const val SEARCH_DELAY_MS = 400L
        const val MIN_QUERY = 2

        /** The signed-in YouTube account's playlists, the app's own feed link like its library's fixed rows. */
        const val OWN_PLAYLISTS = "/feed/playlists"
    }
}

/** Phone: Add videos is its own page, closed by its ×. */
@Composable
internal fun AddVideosBar(onDone: () -> Unit) {
    ReplaceAppBar(enabled = true) {
        AppBarRow {
            ActionIcon(Icons.Default.Close, stringResource(Res.string.cd_close), onClick = onDone)
            AppBarTitle(stringResource(Res.string.ymix_add_videos))
        }
    }
}

/** Tablets: Add videos as a dialog over the editor, its footer in the dialog's bar. */
@Composable
internal fun AddVideosDialog(state: AddVideosState, onDone: () -> Unit) {
    ElevatedBarDialog(
        title = stringResource(Res.string.ymix_add_videos),
        onDismiss = onDone,
        canScrollBackward = false,
        canScrollForward = false,
        maxWidth = CreatorMetrics.AddDialogWidth,
        titleAction = { ActionIcon(Icons.Default.Close, stringResource(Res.string.cd_close), onClick = onDone) },
        buttons = { AddSummary(state, onDone) },
    ) {
        AddVideosContent(state, Modifier.fillMaxWidth().height(CreatorMetrics.AddDialogHeight), footer = false, onDone = onDone)
    }
}

/** The tabs, then the tab's field and list; with [footer], the count and Done under them. */
@Composable
internal fun AddVideosContent(state: AddVideosState, modifier: Modifier, footer: Boolean, onDone: () -> Unit) {
    val youTubeSignedIn by state.youTubeSignedIn.collectAsStateWithLifecycle()
    Column(modifier) {
        SegmentTabs(
            AddTab.entries,
            state.tab,
            { state.tab = it },
            { stringResource(it.label) },
            Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space8, bottom = DesignSpacing.Space16 - DesignSpacing.Space4),
        )
        Box(Modifier.weight(1f).fillMaxWidth()) {
            when (state.tab) {
                AddTab.Search -> SearchTab(state)
                AddTab.Playlists -> PlaylistsTab(state, youTubeSignedIn)
                AddTab.Link -> LinkTab(state)
            }
        }
        if (footer) {
            Column(Modifier.fillMaxWidth().background(DesignColors.SurfaceDim)) {
                HorizontalDivider(color = DesignColors.Divider)
                Row(
                    Modifier.fillMaxWidth().padding(
                        start = DesignSpacing.Space16,
                        end = DesignSpacing.Space16,
                        top = DesignSpacing.Space16 - DesignSpacing.Space4,
                        bottom = DesignSpacing.Space16 - DesignSpacing.Space4 + LocalMiniPlayerInset.current,
                    ),
                    verticalAlignment = Alignment.CenterVertically,
                ) { AddSummary(state, onDone) }
            }
        }
    }
}

/** "16 videos" over "1 h 04 min · new ones go to the end", then Done. */
@Composable
private fun RowScope.AddSummary(state: AddVideosState, onDone: () -> Unit) {
    val editor = state.editor
    val count = editor.videos.size
    Column(Modifier.weight(1f).padding(start = DesignSpacing.Space8), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
        Text(
            pluralStringResource(Res.plurals.ymix_video_count, count, count),
            style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong),
        )
        Text(
            stringResource(Res.string.ymix_new_go_to_end, lengthLabel(editor.totalMs)),
            style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft, fontFeatureSettings = "tnum"),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
    AccentPill(stringResource(Res.string.dialog_ok_done), onDone, height = CreatorMetrics.CompactPrimaryHeight, modifier = Modifier.padding(vertical = DesignSpacing.Space4))
}

/** A segmented control of [options], like the station's Up next | Chat. */
@Composable
internal fun <T : Any> SegmentTabs(options: List<T>, selected: T, onSelect: (T) -> Unit, label: @Composable (T) -> String, modifier: Modifier) {
    val track = CreatorMetrics.TabCorner
    val gap = DesignSpacing.Space4
    Row(modifier.fillMaxWidth().clip(RoundedCornerShape(track)).background(DesignColors.FieldPill).padding(gap), horizontalArrangement = Arrangement.spacedBy(gap)) {
        options.forEach { option ->
            val chosen = option == selected
            Box(
                Modifier.weight(1f).height(CreatorMetrics.TabHeight).focusClip(RoundedCornerShape(track - gap + 1.dp))
                    .background(if (chosen) TabSelected else Color.Transparent)
                    .selectable(selected = chosen, role = Role.Tab) { onSelect(option) },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    label(option),
                    style = TextStyle(fontSize = 14.sp, fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Medium, color = if (chosen) DesignColors.InkStrong else DesignColors.InkMuted),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun SearchTab(state: AddVideosState) {
    Column(Modifier.fillMaxSize()) {
        CreatorSearchField(
            state.query,
            state::type,
            stringResource(Res.string.search_youtube),
            Modifier.padding(horizontal = DesignSpacing.Space16),
            onSubmit = { state.searchNow() },
        )
        FeedList(state, state.search, Modifier.weight(1f).fillMaxWidth(), empty = stringResource(Res.string.ymix_nothing_found)) {
            AddHint(stringResource(Res.string.ymix_add_videos_search_empty))
        }
    }
}

@Composable
private fun PlaylistsTab(state: AddVideosState, signedIn: Boolean) {
    val open = state.openPlaylist
    when {
        !signedIn -> AddHint(stringResource(Res.string.ymix_playlists_signed_out))
        open != null -> {
            NestedBackHandler(enabled = true) { state.closePlaylist() }
            Column(Modifier.fillMaxSize()) {
                Row(
                    Modifier.fillMaxWidth().padding(start = DesignSpacing.Space8, end = DesignSpacing.Space16),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
                ) {
                    ActionIcon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(Res.string.cd_back), onClick = state::closePlaylist)
                    Text(open.title, style = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    val pages = state.playlist
                    if (pages.loadingAll || pages.more || pages.items.orEmpty().any { !it.live && !state.added(it.id) }) AddAllPill(state, pages)
                }
                FeedList(state, state.playlist, Modifier.weight(1f).fillMaxWidth(), empty = stringResource(Res.string.ymix_nothing_found)) {}
            }
        }
        else -> {
            LaunchedEffect(state) { state.showPlaylists() }
            FeedList(state, state.playlists, Modifier.fillMaxSize(), empty = stringResource(Res.string.ymix_playlists_empty)) {}
        }
    }
}

@Composable
private fun LinkTab(state: AddVideosState) {
    Column(Modifier.fillMaxSize()) {
        CreatorSearchField(
            state.link,
            state::typeLink,
            stringResource(Res.string.ymix_link_hint),
            Modifier.padding(horizontal = DesignSpacing.Space16),
            icon = Icons.Outlined.Link,
            onSubmit = state::resolveLink,
        )
        val failure = state.linkFailure
        val items = state.linked.items
        when {
            state.resolving -> Box(Modifier.fillMaxWidth().padding(DesignSpacing.Space24), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = YmixAccent) }
            failure != null -> AddHint(failure.resolve())
            else -> {
                val pages = state.linked
                if (items != null && (pages.loadingAll || pages.more || items.count { !it.live && !state.added(it.id) } > 1)) {
                    Row(Modifier.fillMaxWidth().padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space8), horizontalArrangement = Arrangement.End) {
                        AddAllPill(state, pages)
                    }
                }
                FeedList(state, state.linked, Modifier.weight(1f).fillMaxWidth(), empty = stringResource(Res.string.ymix_nothing_found)) {}
            }
        }
    }
}

/** Add all; while the rest of [pages] is read it spins and counts the rows read so far. */
@Composable
private fun AddAllPill(state: AddVideosState, pages: FeedPages) {
    val text = if (pages.loadingAll) formatCount(pages.items.orEmpty().size) else stringResource(Res.string.ymix_add_all)
    OutlinedPill(text, { state.addAll(pages) }, icon = Icons.Default.Add, busy = pages.loadingAll)
}

/** [pages]' rows, the next page asked for near the end; [idle] before anything was asked. */
@Composable
private fun FeedList(state: AddVideosState, pages: FeedPages, modifier: Modifier, empty: String, idle: @Composable () -> Unit) {
    val items = pages.items
    val failure = pages.failure
    Box(modifier) {
        when {
            !pages.started -> idle()
            items == null && failure != null -> ListMessage(failure.resolve(), onRetry = pages::retry)
            items == null -> ListSpinner()
            items.isEmpty() -> AddHint(empty)
            else -> {
                val list = rememberLazyListState()
                LaunchedEffect(list, pages) {
                    snapshotFlow { list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0 }
                        .distinctUntilChanged()
                        .collect { last -> if (last >= list.layoutInfo.totalItemsCount - LOAD_AHEAD) pages.loadMore() }
                }
                LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(vertical = DesignSpacing.Space8)) {
                    items(items, key = { it.id }) { item ->
                        if (item.kind == YtFeedItem.KIND_PLAYLIST) PlaylistItemRow(item) { state.open(item) } else AddRow(state, item)
                    }
                    if (failure != null) item(key = "more-failure") { ListMessage(failure.resolve(), onRetry = pages::retry) }
                    if (pages.loadingMore) item(key = "more") { ListSpinner() }
                }
            }
        }
    }
}

@Composable
private fun AddHint(text: String) {
    Text(
        text,
        style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted, textAlign = TextAlign.Center),
        modifier = Modifier.fillMaxWidth().padding(DesignSpacing.Space24),
    )
}

/** A video: its thumbnail (LIVE marked), title and "channel · 4:03", and the round add / added button. */
@Composable
private fun AddRow(state: AddVideosState, item: YtFeedItem) {
    val added = state.added(item.id)
    val looking = item.id in state.looking
    val live = item.live
    val toggle = { state.toggle(item) }
    Row(
        Modifier.fillMaxWidth().clickable(enabled = !live, role = Role.Checkbox, onClick = toggle)
            .padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space8 - DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16 - DesignSpacing.Space4),
    ) {
        Box {
            Box(Modifier.alpha(if (live) DISABLED_ALPHA else 1f)) { WideVideoThumb(item.id, CreatorMetrics.AddThumbWidth) }
            if (live) {
                Text(
                    stringResource(Res.string.badge_live),
                    style = TextStyle(fontSize = 10.sp, fontWeight = FontWeight.ExtraBold, color = Color.White),
                    modifier = Modifier.align(Alignment.BottomStart).padding(DesignSpacing.Space4).clip(RoundedCornerShape(DesignSpacing.Space2))
                        .background(LiveBadgeRed).padding(horizontal = DesignSpacing.Space4),
                )
            }
        }
        val line = if (live) stringResource(Res.string.ymix_live_cant_go_in) else listOfNotNull(item.duration, item.channelTitle?.takeIf { it.isNotEmpty() }).joinToString(" · ")
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
            Text(
                item.title,
                style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = if (live) DesignColors.InkFaint else DesignColors.InkStrong),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(line, style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft, fontFeatureSettings = "tnum"), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        val description = if (live) stringResource(Res.string.ymix_cd_cant_add_live) else stringResource(Res.string.ymix_cd_add_video, item.title)
        Box(
            Modifier.size(CreatorMetrics.RoundButton).clip(RoundedCornerShape(50))
                .background(if (added) YmixAccent else DesignColors.FieldPill)
                .alpha(if (live) DISABLED_ALPHA else 1f)
                .semantics { contentDescription = description },
            contentAlignment = Alignment.Center,
        ) {
            when {
                looking -> CircularProgressIndicator(Modifier.size(CreatorMetrics.RoundIcon - DesignSpacing.Space2), color = YmixAccent, strokeWidth = 2.dp)
                added -> Icon(Icons.Default.Check, null, Modifier.size(CreatorMetrics.RoundIcon + DesignSpacing.Space2), tint = OnYmixAccent)
                else -> Icon(Icons.Default.Add, null, Modifier.size(CreatorMetrics.RoundIcon + DesignSpacing.Space2), tint = DesignColors.InkStrong)
            }
        }
    }
}

/** One of the account's playlists: its picture, title and count; a tap lists its videos. */
@Composable
private fun PlaylistItemRow(item: YtFeedItem, onOpen: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onOpen)
            .padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space8 - DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16 - DesignSpacing.Space4),
    ) {
        val shape = RoundedCornerShape(StationMetrics.SmallThumbCorner)
        Box(Modifier.size(CreatorMetrics.AddThumbWidth, CreatorMetrics.AddThumbWidth * 9 / 16).clip(shape).background(DesignColors.Placeholder)) {
            ArtImage(item.thumbs.lastOrNull()?.url, shape)
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
            Text(item.title, style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.InkStrong), maxLines = 2, overflow = TextOverflow.Ellipsis)
            listOfNotNull(item.subtitleLine1, item.itemCount).firstOrNull()?.let {
                Text(it, style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, Modifier.size(CreatorMetrics.LineIcon + DesignSpacing.Space4), tint = DesignColors.InkMuted)
    }
}

private val LiveBadgeRed = Color(0xFFE53935)
private const val DISABLED_ALPHA = 0.4f

/** The list asks for its next page this many rows before its end. */
private const val LOAD_AHEAD = 6
