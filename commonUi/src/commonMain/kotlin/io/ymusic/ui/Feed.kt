package io.ymusic.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Sort
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.SubdirectoryArrowLeft
import androidx.compose.material.icons.filled.SubdirectoryArrowRight
import androidx.compose.material.icons.outlined.CloudOff
import androidx.compose.material.icons.outlined.Inbox
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.download.StillProcessingException
import io.ymusic.dynamicengine.yt.YtChip
import io.ymusic.dynamicengine.yt.YtCustomFeedForm
import io.ymusic.dynamicengine.yt.YtFeedItem
import io.ymusic.dynamicengine.yt.YtSection
import io.ymusic.dynamicengine.yt.YtSectionHeader
import io.ymusic.dynamicengine.yt.subscribeChannel
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_download
import io.ymusic.ui.resources.cd_more
import io.ymusic.ui.resources.cd_share
import io.ymusic.ui.resources.cd_sort
import io.ymusic.ui.resources.custom_feed_building
import io.ymusic.ui.resources.custom_feed_create
import io.ymusic.ui.resources.custom_feed_delete
import io.ymusic.ui.resources.custom_feed_delete_message
import io.ymusic.ui.resources.custom_feed_delete_title
import io.ymusic.ui.resources.custom_feed_deleted
import io.ymusic.ui.resources.custom_feed_prompt_hint
import io.ymusic.ui.resources.custom_feed_title
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.error_captcha
import io.ymusic.ui.resources.error_disk_full
import io.ymusic.ui.resources.error_generic
import io.ymusic.ui.resources.error_live_still_processing
import io.ymusic.ui.resources.error_network
import io.ymusic.ui.resources.error_playlist_backup_invalid
import io.ymusic.ui.resources.error_playlist_backup_newer
import io.ymusic.ui.resources.error_supervised_account
import io.ymusic.ui.resources.feed_empty
import io.ymusic.ui.resources.media_engine_unavailable
import io.ymusic.ui.resources.menu_add_to_playlist
import io.ymusic.ui.resources.menu_play_single
import io.ymusic.ui.resources.menu_remove
import io.ymusic.ui.resources.menu_remove_from_playlist
import io.ymusic.ui.resources.menu_remove_from_watch_history
import io.ymusic.ui.resources.menu_start_radio
import io.ymusic.ui.resources.queue_last
import io.ymusic.ui.resources.queue_next
import io.ymusic.ui.resources.quick_download_menu
import io.ymusic.ui.resources.reload
import io.ymusic.ui.resources.retry
import io.ymusic.ui.resources.show_less
import io.ymusic.ui.resources.show_more
import io.ymusic.ui.resources.show_more_n
import io.ymusic.ui.resources.subscribe
import io.ymusic.ui.resources.subscribed
import io.ymusic.ui.resources.unsubscribe
import io.ymusic.ui.resources.unsubscribed
import io.ymusic.ui.strings.getString
import io.ymusic.ui.strings.stringResource
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.flow.updateAndGet
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeout
import projectcommon.error.DISK_FULL_CODE
import projectcommon.error.PLAYBACK_UNAVAILABLE_CODE
import projectcommon.error.codedError
import projectcommon.error.errorCode
import projectcommon.log.captureUnlessEnvironmental

/** Paged feed loading over any yt page source (browse / search / watch-next continuations).
 *  [fetchTimeoutMs] is the watchdog for a wedged engine (seen live: Android CookieManager deadlocking
 *  against WebView browser-process startup) — a Failed page with Retry instead of an eternal spinner.
 *  It must outlast the HTTP execute timeout (10s), so a plain network stall fails first as the
 *  network error, and [TIMEOUT_CODE] means the engine itself hung. [reloadFetch] serves a user
 *  [reload] when the surface must bypass the engine's held session (null = [fetch]). [customFeeds]
 *  makes and deletes the surface's custom feeds (Home only). */
class Pager(
    private val scope: CoroutineScope,
    private val fetchTimeoutMs: Long = 15_000,
    private val logger: Logger? = null,
    private val reloadFetch: (suspend (continuation: String?) -> io.ymusic.dynamicengine.yt.YtFeedPage)? = null,
    private val customFeeds: CustomFeedSource? = null,
    private val fetch: suspend (continuation: String?) -> io.ymusic.dynamicengine.yt.YtFeedPage,
) {
    sealed interface State {
        data object Loading : State

        data class Failed(val code: String, val detail: String?) : State

        data class Ready(
            val sections: List<YtSection>,
            val chips: List<YtChip>,
            val selectedChipToken: String?,
            /** The page's sort menu (music library): option tokens are server continuations. */
            val sort: List<YtChip> = emptyList(),
            /** Engine layout intent: wrap the chip row instead of scrolling it (YtFeedPage.chipsWrap). */
            val chipsWrap: Boolean = false,
            /** The source's own empty-state explainer (YtFeedPage.emptyTitle/emptyMessage) —
             *  YouTube's localized words, shown over the app's generic empty text when present. */
            val emptyTitle: String? = null,
            val emptyMessage: String? = null,
            val continuation: String?,
            val loadingMore: Boolean,
            /** A keep-content [reload] in flight: the list stays on screen until the new page lands. */
            val refreshing: Boolean = false,
            /** The chip whose page that reload fetches: the chip spins instead of the pull indicator. */
            val reloadingChipToken: String? = null,
            /** Search surfaces only: the server's filter submenu (empty elsewhere). */
            val filterGroups: List<io.ymusic.dynamicengine.yt.YtFilterGroup> = emptyList(),
            /** Detail surfaces only (channel / playlist browse). */
            val pageHeader: io.ymusic.dynamicengine.yt.YtPageHeader? = null,
            val pageTabs: List<io.ymusic.dynamicengine.yt.YtPageTab> = emptyList(),
            /** The load from the top ([Pager.loads]) this came from. */
            val load: Int = 0,
            /** That load's page as it landed, before [loadMore] added to it. */
            val firstPage: List<YtSection> = sections,
            /** The page is the create-a-custom-feed form: it shows in place of the feed. */
            val customFeedForm: YtCustomFeedForm? = null,
            /** The form's prompt as typed, at most [CUSTOM_FEED_PROMPT_MAX] characters. */
            val customFeedPrompt: String = "",
            /** The submitted prompt is building its feed. */
            val customFeedSubmitting: Boolean = false,
            /** Why the last submit made no feed; cleared by the next one. */
            val customFeedFailure: CustomFeedFailure? = null,
            /** A saved custom feed's delete is in flight. */
            val customFeedDeleting: Boolean = false,
        ) : State
    }

    /** [code] as every failure carries it, [userMessage] YouTube's own words when it turned the prompt down. */
    data class CustomFeedFailure(val code: String, val userMessage: String?)

    val supportsCustomFeeds: Boolean get() = customFeeds != null

    private val _state = MutableStateFlow<State>(State.Loading)
    val state: StateFlow<State> = _state.asStateFlow()

    /** Error codes from a keep-content [reload] (the list stays put) or a page's failed part — the UI shows a snackbar. */
    private val _errors = kotlinx.coroutines.flow.MutableSharedFlow<String>(extraBufferCapacity = 1)
    val errors: kotlinx.coroutines.flow.SharedFlow<String> = _errors.asSharedFlow()

    private val _loads = MutableStateFlow(0)

    /** How many loads from the top ([refresh], [reload]) have started. */
    val loads: StateFlow<Int> = _loads.asStateFlow()
    private val _customFeedDeleted = kotlinx.coroutines.flow.MutableSharedFlow<String>(extraBufferCapacity = 1)

    /** The title of each custom feed [deleteCustomFeed] deleted — the UI says so in a snackbar. */
    val customFeedDeleted: kotlinx.coroutines.flow.SharedFlow<String> = _customFeedDeleted.asSharedFlow()

    private var job: Job? = null

    /** (Re)load from the top; [chipToken] re-requests the feed filtered by that chip. */
    fun refresh(chipToken: String? = null) = load(chipToken, fetch)

    private fun load(
        chipToken: String?,
        source: suspend (continuation: String?) -> io.ymusic.dynamicengine.yt.YtFeedPage,
    ) {
        job?.cancel()
        // A CHIP-CLICKED page often carries no chip row/filters of its own — keep the ones we came
        // from. A plain refresh is a new surface (a channel tab switch): stale chips must NOT leak
        // into it, or a Playlists tab shows the Videos tab's sort chips and replays their tokens.
        val carryOver = chipToken != null
        val previous = if (carryOver) _state.value as? State.Ready else null
        val previousChips = previous?.chips.orEmpty()
        val previousSort = previous?.sort.orEmpty()
        val previousWrap = previous?.chipsWrap == true
        val previousFilters = previous?.filterGroups.orEmpty()
        _state.value = State.Loading
        val load = _loads.updateAndGet { it + 1 }
        job = scope.launch {
            _state.value = try {
                val page = withTimeout(fetchTimeoutMs) { source(chipToken) }
                readyFrom(page, load, chipToken, previousChips, previousSort, previousWrap, previousFilters)
            } catch (e: TimeoutCancellationException) {
                logger?.log(Logger.Level.WARN, "fetch timed out after ${fetchTimeoutMs}ms", e)
                State.Failed(TIMEOUT_CODE, "fetch timed out after ${fetchTimeoutMs}ms")
            } catch (e: CancellationException) {
                throw e // a newer refresh took over the state — this coroutine just dies
            } catch (e: Exception) {
                logger?.captureUnlessEnvironmental(e)
                State.Failed(e.errorCode() ?: "E20032", e.message)
            }
        }
    }

    /** Keep-content reload (pull-to-refresh AND chip taps): the visible list stays on screen with
     *  only the pull indicator spinning, then the fresh page swaps in when it lands. A failed or
     *  timed-out reload keeps the old data and emits an error code ([errors], shown as a snackbar)
     *  instead of dropping the user onto a full-screen error page. [chipToken] filters by that chip;
     *  null reloads the surface's default top-of-feed. */
    fun reload(chipToken: String? = null) {
        val source = reloadFetch ?: fetch
        val ready = _state.value as? State.Ready ?: return load(chipToken, source)
        // Another chip takes over a chip reload; a pull, or the same chip again, waits for it.
        if (ready.refreshing && (chipToken == null || chipToken == ready.reloadingChipToken)) return
        job?.cancel()
        // The cancel ends any custom feed submit and [loadMore], so their spinners must not survive a failed reload.
        _state.value = ready.copy(refreshing = true, reloadingChipToken = chipToken, customFeedSubmitting = false, loadingMore = false)
        val carryOver = chipToken != null
        val load = _loads.updateAndGet { it + 1 }
        job = scope.launch {
            try {
                val page = withTimeout(fetchTimeoutMs) { source(chipToken) }
                updateReady { now ->
                    readyFrom(
                        page,
                        load,
                        chipToken,
                        previousChips = if (carryOver) now.chips else emptyList(),
                        previousSort = if (carryOver) now.sort else emptyList(),
                        previousWrap = carryOver && now.chipsWrap,
                        previousFilters = if (carryOver) now.filterGroups else emptyList(),
                    ).copy(customFeedDeleting = now.customFeedDeleting)
                }
            } catch (e: CancellationException) {
                if (e !is TimeoutCancellationException) throw e
                logger?.log(Logger.Level.WARN, "reload timed out after ${fetchTimeoutMs}ms", e)
                _errors.tryEmit(TIMEOUT_CODE)
                updateReady { it.copy(refreshing = false, reloadingChipToken = null) }
            } catch (e: Exception) {
                logger?.captureUnlessEnvironmental(e)
                _errors.tryEmit(e.errorCode() ?: "E20033")
                updateReady { it.copy(refreshing = false, reloadingChipToken = null) }
            }
        }
    }

    /** [change] on the page as it is now: a removal or a custom feed's delete can settle while a load is in flight. */
    private inline fun updateReady(change: (State.Ready) -> State.Ready) {
        _state.update { state -> if (state is State.Ready) change(state) else state }
    }

    private fun readyFrom(
        page: io.ymusic.dynamicengine.yt.YtFeedPage,
        load: Int,
        chipToken: String?,
        previousChips: List<YtChip>,
        previousSort: List<YtChip>,
        previousWrap: Boolean,
        previousFilters: List<io.ymusic.dynamicengine.yt.YtFilterGroup>,
    ): State.Ready {
        // Selection can't ride on token identity across reloads: a chip-filtered page that DOES
        // return its own row returns fresh tokens (the clicked one matches nothing), with the
        // applied chip server-marked selected instead. So trust a fresh row's own marks; only when
        // the row lacks them (carried-over channel sort chips) re-mark it by the clicked token.
        page.partialErrorCode?.let { _errors.tryEmit(it) }
        val rawChips = page.chips.ifEmpty { previousChips }
        val chips = when {
            page.chips.any { it.selected } -> page.chips
            chipToken != null -> rawChips.map { it.copy(selected = it.token == chipToken) }
            else -> rawChips
        }
        return State.Ready(
            sections = page.sections,
            chips = chips,
            selectedChipToken = chips.firstOrNull { it.selected }?.token ?: chipToken,
            sort = page.sort.ifEmpty { previousSort },
            // The serving command stamps this on every response of its surface; OR-ing in the
            // carried value just guards a chip-tapped page that forgot it.
            chipsWrap = page.chipsWrap || previousWrap,
            emptyTitle = page.emptyTitle,
            emptyMessage = page.emptyMessage,
            continuation = page.continuation,
            loadingMore = false,
            filterGroups = page.filterGroups.ifEmpty { previousFilters },
            pageHeader = page.pageHeader,
            pageTabs = page.pageTabs,
            load = load,
            customFeedForm = page.customFeedForm,
        )
    }

    fun updateCustomFeedPrompt(prompt: String) {
        _state.update { state ->
            if (state !is State.Ready || state.customFeedForm == null || state.customFeedSubmitting) return@update state
            state.copy(customFeedPrompt = prompt.take(CUSTOM_FEED_PROMPT_MAX))
        }
    }

    /** A suggestion adds to the prompt, as on YouTube. */
    fun appendCustomFeedSuggestion(suggestion: String) {
        val prompt = (_state.value as? State.Ready)?.customFeedPrompt?.trimEnd().orEmpty()
        updateCustomFeedPrompt(if (prompt.isEmpty()) suggestion else "$prompt $suggestion")
    }

    /** Make a custom feed from the form's prompt: on success its chip joins the row where YouTube
     *  puts it, selected, and the feed replaces the form. */
    fun createCustomFeed() {
        val source = customFeeds ?: return
        val ready = _state.value as? State.Ready ?: return
        val form = ready.customFeedForm ?: return
        val prompt = ready.customFeedPrompt.trim()
        if (prompt.isEmpty() || ready.customFeedSubmitting) return
        job?.cancel()
        _state.value = ready.copy(
            refreshing = false,
            reloadingChipToken = null,
            loadingMore = false,
            customFeedSubmitting = true,
            customFeedFailure = null,
        )
        val load = _loads.updateAndGet { it + 1 }
        job = scope.launch {
            try {
                val page = withTimeout(CUSTOM_FEED_CREATE_TIMEOUT_MS) { source.create(form.submitToken, prompt) }
                updateReady { withCreatedFeed(it, page, load) }
            } catch (e: CancellationException) {
                if (e !is TimeoutCancellationException) throw e
                logger?.log(Logger.Level.WARN, "custom feed create timed out after ${CUSTOM_FEED_CREATE_TIMEOUT_MS}ms", e)
                updateReady { it.copy(customFeedSubmitting = false, customFeedFailure = CustomFeedFailure(TIMEOUT_CODE, null)) }
            } catch (e: Exception) {
                val coded = e.codedError()
                // YouTube turning the prompt down in its own words is an answer, not a crash.
                if (coded?.userMessage != null) {
                    logger?.log(Logger.Level.WARN, "custom feed create refused", e)
                } else {
                    logger?.captureUnlessEnvironmental(e)
                }
                val failure = CustomFeedFailure(coded?.code ?: "E20170", coded?.userMessage)
                updateReady { it.copy(customFeedSubmitting = false, customFeedFailure = failure) }
            }
        }
    }

    private fun withCreatedFeed(from: State.Ready, page: io.ymusic.dynamicengine.yt.YtFeedPage, load: Int): State.Ready {
        val inserted = page.insertedChip?.copy(selected = true)
        val chips = from.chips.map { it.copy(selected = false) }.toMutableList()
        if (inserted != null) chips.add((page.insertedChipIndex ?: 0).coerceIn(0, chips.size), inserted)
        return readyFrom(page, load, inserted?.token, chips, from.sort, from.chipsWrap, from.filterGroups)
            .copy(customFeedDeleting = from.customFeedDeleting)
    }

    /** Delete a saved custom feed ([YtChip.deleteToken]): its chip leaves the row and the surface
     *  reloads its default feed; a failure keeps everything and reports through [errors]. */
    fun deleteCustomFeed(chip: YtChip) {
        val source = customFeeds ?: return
        val token = chip.deleteToken ?: return
        val ready = _state.value as? State.Ready ?: return
        if (ready.customFeedDeleting) return
        _state.value = ready.copy(customFeedDeleting = true)
        scope.launch {
            try {
                withTimeout(fetchTimeoutMs) { source.delete(token) }
            } catch (e: CancellationException) {
                if (e !is TimeoutCancellationException) throw e
                logger?.log(Logger.Level.WARN, "custom feed delete timed out after ${fetchTimeoutMs}ms", e)
                deleteSettled(token, deleted = false)
                _errors.tryEmit(TIMEOUT_CODE)
                return@launch
            } catch (e: Exception) {
                logger?.captureUnlessEnvironmental(e)
                deleteSettled(token, deleted = false)
                _errors.tryEmit(e.errorCode() ?: "E20171")
                return@launch
            }
            deleteSettled(token, deleted = true)
            _customFeedDeleted.tryEmit(chip.title)
            reload()
        }
    }

    /** A deleted feed that was showing hands the selection to the row's token-less chip ("All", the
     *  default feed the reload brings back). */
    private fun deleteSettled(token: String, deleted: Boolean) {
        _state.update { state ->
            if (state !is State.Ready) return@update state
            if (!deleted) return@update state.copy(customFeedDeleting = false)
            val wasShowing = state.chips.any { it.selected && it.deleteToken == token }
            val rest = state.chips.filterNot { it.deleteToken == token }
            val chips = if (wasShowing) rest.map { it.copy(selected = it.token == null && !it.createsFeed) } else rest
            state.copy(
                chips = chips,
                selectedChipToken = if (wasShowing) null else state.selectedChipToken,
                customFeedDeleting = false,
            )
        }
    }

    /** Drop the loaded items matching [predicate] in place (a confirmed server-side removal), with a section this
     *  leaves empty — no refetch. */
    fun removeItems(predicate: (YtFeedItem) -> Boolean) {
        updateReady { state ->
            state.copy(
                sections = state.sections.mapNotNull { section ->
                    val kept = section.items.filterNot(predicate)
                    when (kept.size) {
                        section.items.size -> section
                        0 -> null
                        else -> section.copy(items = kept)
                    }
                },
            )
        }
    }

    fun loadMore() {
        val current = _state.value as? State.Ready ?: return
        val token = current.continuation ?: return
        if (current.loadingMore) return
        _state.value = current.copy(loadingMore = true)
        job = scope.launch {
            try {
                val page = withTimeout(fetchTimeoutMs) { fetch(token) }
                updateReady {
                    it.copy(
                        sections = appendSections(it.sections, page.sections),
                        continuation = page.continuation,
                        loadingMore = false,
                    )
                }
            } catch (e: CancellationException) {
                if (e !is TimeoutCancellationException) throw e
                logger?.log(Logger.Level.WARN, "loadMore timed out after ${fetchTimeoutMs}ms", e)
                updateReady { it.copy(loadingMore = false) } // timed out — the tail button stays for a retry
            } catch (e: Exception) {
                logger?.captureUnlessEnvironmental(e)
                // Keep what we have; the tail button stays for a retry.
                updateReady { it.copy(loadingMore = false) }
            }
        }
    }

    fun close() {
        job?.cancel()
        job = null
    }

    companion object {
        /** The watchdog's error code — the retry page for a hung (not failed) fetch. */
        const val TIMEOUT_CODE = "E20031"

        const val CUSTOM_FEED_PROMPT_MAX = 600

        /** Outlasts the engine's own 30 s wait for YouTube to build the feed. */
        private const val CUSTOM_FEED_CREATE_TIMEOUT_MS = 40_000L
    }

    private fun appendSections(current: List<YtSection>, more: List<YtSection>): List<YtSection> {
        // A continuation usually keeps feeding the run it left off in — an incoming section with
        // the tail's header (none, or the same one re-sent) continues it rather than starting a break.
        val last = current.lastOrNull()
        val first = more.firstOrNull()
        if (last == null || first == null || last.header != first.header) return current + more
        return current.dropLast(1) + last.copy(items = last.items + first.items) + more.drop(1)
    }
}

/** Makes and deletes a surface's custom feeds (Home's "+ Custom feed"). */
interface CustomFeedSource {
    suspend fun create(submitToken: String, prompt: String): io.ymusic.dynamicengine.yt.YtFeedPage

    suspend fun delete(deleteToken: String)
}

/**
 * A feed surface's retained state — the loaded pages plus the scroll position. Hoist one of these
 * above the navigation switch (the app's layer stack, the Discover tab cache) so leaving and
 * returning to the surface shows it exactly as it was instead of reloading from the top.
 */
class FeedSession(
    scope: CoroutineScope,
    logger: Logger? = null,
    reloadFetch: (suspend (continuation: String?) -> io.ymusic.dynamicengine.yt.YtFeedPage)? = null,
    customFeeds: CustomFeedSource? = null,
    fetch: suspend (continuation: String?) -> io.ymusic.dynamicengine.yt.YtFeedPage,
) {
    val pager = Pager(scope, logger = logger, reloadFetch = reloadFetch, customFeeds = customFeeds, fetch = fetch)
    val listState = LazyListState()

    fun close() {
        pager.close()
    }
}

/**
 * One feed surface (design/final/feed-example.html): filter chips + sections, each rendered as a
 * list on a phone-portrait width or as a 2/3-column grid on tablet/landscape widths. Item tap /
 * queue actions come from [coordinator]; [onOpen] navigates a tapped playlist/channel item (null =
 * those items aren't tappable); [onPlayItem] overrides the default video tap (playlist context
 * plays within the whole list instead of an autoplay queue). [topContent] renders above the
 * sections and scrolls with them (a detail page's header). [inserts] follow videos among the items, by video id; a
 * feed that takes them (non-null, even when empty) moves its entries to make room for one that comes late
 * ([InsertMotion]).
 */
@Composable
fun FeedList(
    pager: Pager,
    coordinator: PlaybackCoordinator,
    modifier: Modifier = Modifier,
    emptyMessage: String = stringResource(Res.string.feed_empty),
    emptyAction: EmptyAction? = null,
    onOpen: ((YtFeedItem) -> Unit)? = null,
    onPlayItem: ((YtFeedItem) -> Unit)? = null,
    topContent: (@Composable () -> Unit)? = null,
    listState: LazyListState? = null,
    onDeeplink: ((link: String, title: String?) -> Unit)? = null,
    inserts: Map<String, FeedInsert>? = null,
) {
    val state by pager.state.collectAsStateWithLifecycle()
    // Pull-to-refresh / F5 reloads the surface from the top: drop any chip filter and take the
    // server's default first response, keeping the current list on screen until the new page lands.
    val reload = { pager.reload() }
    // Desktop F5/Cmd+R: only composed surfaces collect, so the request reaches the visible feed.
    val refreshRequests = LocalRefreshRequests.current
    if (refreshRequests != null) {
        LaunchedEffect(refreshRequests, pager) { refreshRequests.collect { reload() } }
    }
    // A keep-content reload that fails (pull-to-refresh, chip tap) keeps the old list and surfaces
    // the error as a snackbar instead of blanking the screen.
    val showSnackbar = LocalSnackbar.current
    var errorCode by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(pager) { pager.errors.collect { errorCode = it } }
    errorCode?.let { code ->
        val message = errorMessage(code)
        LaunchedEffect(code, message) {
            showSnackbar(message)
            errorCode = null
        }
    }
    LaunchedEffect(pager) {
        pager.customFeedDeleted.collect { title -> showSnackbar(getString(Res.string.custom_feed_deleted, title)) }
    }
    val refreshing = (state as? Pager.State.Ready)?.let { it.refreshing && it.reloadingChipToken == null } == true
    PullToRefreshFeed(refreshing = refreshing, onRefresh = reload) {
        when (val s = state) {
            is Pager.State.Loading -> Column(modifier) {
                topContent?.invoke()
                CenteredBox { CircularProgressIndicator() }
            }
            is Pager.State.Failed -> Column(modifier) {
                topContent?.invoke()
                ErrorState(s.code) { pager.refresh() }
            }
            is Pager.State.Ready -> {
                val form = s.customFeedForm
                if (form != null) {
                    Column(modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = LocalMiniPlayerInset.current)) {
                        topContent?.invoke()
                        FeedChips(s, pager)
                        CustomFeedFormPane(form, s, pager)
                    }
                } else if (s.sections.all { it.items.isEmpty() }) {
                    Column(modifier) {
                        topContent?.invoke()
                        FeedChips(s, pager)
                        // The source's own explainer (anonymous Home's "Try searching to get
                        // started") beats the surface's generic empty text.
                        if (emptyAction != null) {
                            EmptyState(
                                s.emptyMessage ?: emptyMessage,
                                title = s.emptyTitle,
                                actionLabel = emptyAction.label,
                                onSecondaryReload = { pager.refresh(s.selectedChipToken) },
                                onReload = emptyAction.onClick,
                            )
                        } else {
                            EmptyState(
                                s.emptyMessage ?: emptyMessage,
                                title = s.emptyTitle,
                            ) { pager.refresh(s.selectedChipToken) }
                        }
                    }
                } else {
                    FeedSections(s, pager, coordinator, modifier, onOpen, onPlayItem, topContent, listState, onDeeplink, inserts)
                }
            }
        }
    }
}

/**
 * An entry of another kind among a feed's items, after a video's first row or card: [row] in a list ([wide] its 16:9
 * band), [card] in a grid, where it takes a cell.
 */
class FeedInsert(
    val key: String,
    val row: @Composable (modifier: Modifier, wide: Boolean, compactTitle: Boolean) -> Unit,
    val card: @Composable (modifier: Modifier, inset: androidx.compose.ui.unit.Dp) -> Unit,
)

/** Leads an empty feed's actions, for a surface whose emptiness a reload rarely fixes; reload stays
 *  beside it, outlined. */
class EmptyAction(val label: String, val onClick: () -> Unit)

/** Touch platforms wrap the feed in Material's pull-to-refresh; desktop reloads via F5/Cmd+R
 *  instead (a mouse can't over-drag a list), so the wrapper is a no-op there. The indicator spins
 *  for a pull or F5 reload, not a chip tap (the chip spins) nor the first full-screen load (that
 *  state has no list to pull against and shows its own centered spinner). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PullToRefreshFeed(refreshing: Boolean, onRefresh: () -> Unit, content: @Composable () -> Unit) {
    if (!platformUsesTouch) {
        content()
        return
    }
    PullToRefreshBox(isRefreshing = refreshing, onRefresh = onRefresh) {
        content()
    }
}

/** Full-surface empty page: picture + message + an emphasized action (reload by default; none when
 *  [onReload] is null). [title], when the source supplies its own explainer (anonymous Home's nudge),
 *  leads in emphasis over the message. */
@Composable
internal fun EmptyState(
    message: String,
    modifier: Modifier = Modifier,
    title: String? = null,
    actionLabel: String = stringResource(Res.string.reload),
    onSecondaryReload: (() -> Unit)? = null,
    onReload: (() -> Unit)?,
) {
    CenteredBox(modifier) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(
                Icons.Outlined.Inbox,
                null,
                Modifier.size(56.dp).padding(bottom = 4.dp),
                tint = DesignColors.PlaceholderIcon,
            )
            if (title != null) {
                Text(
                    title,
                    style = TextStyle(fontSize = 16.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold),
                    color = DesignColors.InkStrong,
                    textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                )
            }
            Text(
                message,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = androidx.compose.ui.text.style.TextAlign.Center,
            )
            if (onReload == null) return@Column
            Row(
                Modifier.padding(top = DesignSpacing.Space8),
                horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
            ) {
                if (onSecondaryReload != null) {
                    OutlinedButton(
                        onClick = onSecondaryReload,
                        border = BorderStroke(1.dp, DesignColors.Outline),
                        colors = ButtonDefaults.outlinedButtonColors(contentColor = DesignColors.Ink),
                        contentPadding = ButtonDefaults.ButtonWithIconContentPadding,
                    ) {
                        Icon(Icons.Default.Refresh, null, Modifier.size(ButtonDefaults.IconSize))
                        Spacer(Modifier.size(ButtonDefaults.IconSpacing))
                        Text(stringResource(Res.string.reload))
                    }
                }
                Button(onClick = onReload) { Text(actionLabel) }
            }
        }
    }
}

/** Full-surface error page: picture + "Something went wrong (code)" + an emphasized retry action. */
/** A failure for the user: a known category as its own message, any other code as "Something went
 *  wrong (E…)" for them to report. */
@Composable
internal fun errorMessage(code: String): String = errorText(code).resolve()

internal fun errorText(code: String): UiText = when (code) {
    "network" -> UiText.Resource(Res.string.error_network)
    DISK_FULL_CODE -> UiText.Resource(Res.string.error_disk_full)
    PLAYBACK_UNAVAILABLE_CODE -> UiText.Resource(Res.string.media_engine_unavailable)
    StillProcessingException.CODE -> UiText.Resource(Res.string.error_live_still_processing)
    CAPTCHA_CODE -> UiText.Resource(Res.string.error_captcha)
    SUPERVISED_ACCOUNT_CODE -> UiText.Resource(Res.string.error_supervised_account)
    PLAYLIST_BACKUP_INVALID_CODE -> UiText.Resource(Res.string.error_playlist_backup_invalid)
    PLAYLIST_BACKUP_NEWER_CODE -> UiText.Resource(Res.string.error_playlist_backup_newer)
    else -> UiText.Resource(Res.string.error_generic, code)
}

/** YouTube's bot challenge — the engine's category for a google.com/sorry / reCAPTCHA answer. */
internal const val CAPTCHA_CODE = "captcha"

/** The signed-in account is a supervised (Family Link) one, which YouTube's site turns away. */
internal const val SUPERVISED_ACCOUNT_CODE = "supervised_account"

/** A captcha failure leads with the resolver's action (which retries once cleared), Retry beside it. */
@Composable
internal fun ErrorState(code: String, modifier: Modifier = Modifier, onRetry: () -> Unit) {
    CenteredBox(modifier) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Icon(
                Icons.Outlined.CloudOff,
                null,
                Modifier.size(56.dp).padding(bottom = 4.dp),
                tint = DesignColors.PlaceholderIcon,
            )
            Text(
                errorMessage(code),
                color = MaterialTheme.colorScheme.error,
                textAlign = androidx.compose.ui.text.style.TextAlign.Center,
            )
            val captcha = LocalCaptchaResolver.current?.takeIf { code == CAPTCHA_CODE }
            if (captcha == null) {
                Button(onClick = onRetry, modifier = Modifier.padding(top = DesignSpacing.Space8)) {
                    Text(stringResource(Res.string.retry))
                }
            } else {
                Row(
                    Modifier.padding(top = DesignSpacing.Space8),
                    horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
                ) {
                    OutlinedButton(
                        onClick = onRetry,
                        border = BorderStroke(1.dp, DesignColors.Outline),
                        colors = ButtonDefaults.outlinedButtonColors(contentColor = DesignColors.Ink),
                    ) {
                        Text(stringResource(Res.string.retry))
                    }
                    Button(onClick = { captcha.resolve(onRetry) }) { Text(stringResource(captcha.label)) }
                }
            }
        }
    }
}

@Composable
private fun FeedSections(
    state: Pager.State.Ready,
    pager: Pager,
    coordinator: PlaybackCoordinator,
    modifier: Modifier = Modifier,
    onOpen: ((YtFeedItem) -> Unit)? = null,
    onPlayItem: ((YtFeedItem) -> Unit)? = null,
    topContent: (@Composable () -> Unit)? = null,
    hoistedListState: LazyListState? = null,
    onDeeplink: ((link: String, title: String?) -> Unit)? = null,
    inserts: Map<String, FeedInsert>? = null,
) {
    // Collapsible sections start collapsed; the map survives recomposition, keyed by section slot.
    val expanded = remember { mutableStateMapOf<Int, Boolean>() }
    val sectionFocus = remember { HashMap<Int, LoadMoreFocus>() }
    val moreFocus = remember(pager) { LoadMoreFocus() }
    val itemTotal = state.sections.sumOf { it.items.size }
    moreFocus.Settle(loading = state.loadingMore, count = itemTotal, controlShown = state.continuation != null)
    val removedFocus = remember(pager) { RemovedItemFocus() }
    SideEffect { removedFocus.successorOn(state)?.let(moreFocus::reveal) }
    BoxWithConstraints(modifier.fillMaxSize()) {
        val layoutWidth = railStableWidth(maxWidth)
        val metrics = gridMetricsFor(layoutWidth)
        val layout = feedLayoutFor(layoutWidth)
        val columns = if (layout != FeedLayout.Grid) 1 else gridColumnsFor(layoutWidth)
        val wide = layout == FeedLayout.WideList
        val compactTitle = feedCompactTitleFor(layoutWidth)
        val listState = hoistedListState ?: rememberLazyListState()
        val motion = rememberInsertMotion(state.load, inserts, grid = columns > 1)
        // Report scroll to the shell (which lifts the app bar); the feed doesn't touch the bar itself.
        TrackScroll { listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > 0 }
        LazyColumn(Modifier.fillMaxSize().listKeyboardNavigation(items = true), state = listState, contentPadding = PaddingValues(bottom = LocalMiniPlayerInset.current)) {
            if (topContent != null) item { topContent() }
            // A 0-height chip slot at index 0 makes firstVisibleItemIndex > 0 while still at the top.
            val hasChips = state.chips.isNotEmpty() || state.sort.isNotEmpty()
            if (hasChips) item { FeedChips(state, pager) }
            if (topContent == null && !hasChips) {
                // Nothing above the first item (search results, channel content tabs) — the
                // mockups give the feed a small inset under the app bar (search.html .grid).
                item { Spacer(Modifier.height(6.dp)) }
            }
            var firstIndex = 0
            val pendingInserts = motion?.shown.orEmpty().toMutableMap()
            state.sections.forEachIndexed { index, section ->
                if (index > 0) {
                    // The section separator: a hairline centered in the inter-section air (the
                    // header's own top inset supplies the space below it).
                    val dividerKey = "divider:$index"
                    item(key = dividerKey.takeIf { motion != null }) {
                        HorizontalDivider(
                            movesForInserts(motion, dividerKey).padding(
                                start = DesignSpacing.MarginCompact,
                                end = DesignSpacing.MarginCompact,
                                top = DesignSpacing.Space16,
                            ),
                            color = DesignColors.Divider,
                        )
                    }
                }
                feedSection(
                    section = section,
                    sectionIndex = index,
                    firstIndex = firstIndex,
                    moreFocus = moreFocus,
                    removedFocus = removedFocus,
                    sectionFocus = sectionFocus.getOrPut(index) { LoadMoreFocus() },
                    columns = columns,
                    metrics = metrics,
                    wide = wide,
                    compactTitle = compactTitle,
                    expanded = expanded[index] ?: !section.collapsible,
                    onToggle = { expanded[index] = !(expanded[index] ?: !section.collapsible) },
                    coordinator = coordinator,
                    onOpen = onOpen,
                    onPlayItem = onPlayItem,
                    onDeeplink = onDeeplink,
                    pendingInserts = pendingInserts,
                    motion = motion,
                )
                firstIndex += section.items.size
            }
            if (state.continuation != null) {
                item(key = TAIL_KEY.takeIf { motion != null }) {
                    val moves = movesForInserts(motion, TAIL_KEY)
                    if (state.loadingMore) {
                        Box(moves.fillMaxWidth().padding(12.dp), contentAlignment = Alignment.Center) {
                            LoadingMoreIndicator(moreFocus)
                        }
                    } else {
                        ShowMoreButton(
                            stringResource(Res.string.show_more),
                            expanded = false,
                            modifier = moves.then(moreFocus.control),
                            onClick = {
                                moreFocus.start(itemTotal)
                                pager.loadMore()
                            },
                        )
                    }
                }
            }
        }
    }
}

private const val TAIL_KEY = "tail"

/** Pills shown while a collapsible tag section is collapsed (roughly two rows). */
private const val TAGS_COLLAPSED = 10

/** Default rows a collapsed section keeps by column count — 4 single-column, 3 at two columns,
 *  2 from three up (see YtSection.collapsedRows for the per-section engine override). */
private val COLLAPSED_ROWS_BY_COLUMNS = listOf(4, 3, 2)

private fun androidx.compose.foundation.lazy.LazyListScope.feedSection(
    section: YtSection,
    sectionIndex: Int,
    firstIndex: Int,
    moreFocus: LoadMoreFocus,
    removedFocus: RemovedItemFocus,
    sectionFocus: LoadMoreFocus,
    columns: Int,
    metrics: GridMetrics,
    wide: Boolean,
    compactTitle: Boolean,
    expanded: Boolean,
    onToggle: () -> Unit,
    coordinator: PlaybackCoordinator,
    onOpen: ((YtFeedItem) -> Unit)? = null,
    onPlayItem: ((YtFeedItem) -> Unit)? = null,
    onDeeplink: ((link: String, title: String?) -> Unit)? = null,
    pendingInserts: MutableMap<String, FeedInsert>,
    motion: InsertMotion?,
) {
    if (section.header != null || section.collapsible) {
        val headerKey = "header:$sectionIndex"
        item(key = headerKey.takeIf { motion != null }) {
            val deeplink = section.header?.ctaDeeplink
            SectionHeader(
                section.header,
                movesForInserts(motion, headerKey),
                collapsed = if (section.collapsible) !expanded else null,
                onToggle = if (section.collapsible) onToggle else null,
                onCta = when {
                    section.header?.ctaAction == YtSectionHeader.CTA_PLAY_ALL -> {
                        { coordinator.playAll(section.items, shuffle = false) }
                    }
                    deeplink != null && onDeeplink != null -> {
                        { onDeeplink(deeplink, section.header?.title) }
                    }
                    else -> null
                },
            )
        }
    }
    // A tag section (Explore's Moods & genres, its entry buttons) is a wrap of navigation pills, not
    // list rows or grid cards. A long wrap (37 mood/genre tiles) collapses to a couple rows behind a
    // "Show more" toggle — the header's chevron and the button below both expand it.
    if (section.layout == YtSection.LAYOUT_TAGS) {
        val shown = if (expanded || !section.collapsible) section.items else section.items.take(TAGS_COLLAPSED)
        val tagsKey = "tags:$sectionIndex"
        item(key = tagsKey.takeIf { motion != null }) {
            TagFlow(shown, onOpen, movesForInserts(motion, tagsKey)) { i -> moreFocus.item(firstIndex + i).then(sectionFocus.item(i)) }
        }
        if (section.collapsible && section.items.size > TAGS_COLLAPSED) {
            item(key = showMoreKey(sectionIndex)) {
                SectionToggle(section, TAGS_COLLAPSED, expanded, sectionFocus, onToggle, movesForInserts(motion, showMoreKey(sectionIndex)))
            }
        }
        return
    }
    if (section.layout == YtSection.LAYOUT_CAROUSEL) {
        val carouselKey = "carousel:$sectionIndex"
        item(key = carouselKey.takeIf { motion != null }) {
            ChannelCarousel(section.items, onOpen, movesForInserts(motion, carouselKey)) { i -> moreFocus.item(firstIndex + i) }
        }
        return
    }
    // A collapsed section keeps a few rows, resolved by column count from an engine-supplied
    // ladder (YtSection.collapsedRows, remotely tunable per section) or the app default —
    // index columns-1, the last entry extending to wider layouts.
    val ladder = section.collapsedRows.ifEmpty { COLLAPSED_ROWS_BY_COLUMNS }
    val collapsedCount = columns * ladder[(columns - 1).coerceAtMost(ladder.lastIndex)].coerceAtLeast(1)
    val shown = if (expanded) section.items else section.items.take(collapsedCount)
    val entries = feedEntries(sectionIndex, shown, pendingInserts)
    if (columns == 1) {
        items(entries.size, key = { entries[it].key }) { i ->
            when (val entry = entries[i]) {
                is FeedEntry.Item -> FeedListItem(
                    entry.item,
                    actions = itemActions(entry.item, coordinator),
                    onClick = rememberItemClick(entry.item, section, coordinator, onOpen, onPlayItem),
                    modifier = movesForInserts(motion, entry.key).then(moreFocus.item(firstIndex + entry.index)).then(sectionFocus.item(entry.index))
                        .then(removedFocus.item(entry.item)),
                    wide = wide,
                    compactTitle = compactTitle,
                )
                is FeedEntry.Inserted -> entry.insert.row(movesForInserts(motion, entry.key, inserted = true), wide, compactTitle)
            }
        }
    } else {
        val rows = entries.chunked(columns)
        items(rows.size, key = { "row:${rows[it].first().key}" }) { r ->
            Row(
                // Margin/gutter minus the inset each card re-adds around itself as the hover's
                // breathing room — visual metrics stay margin/gutter exactly. Rows sit a full
                // Space16 apart vertically regardless of the width class's (narrower) gutter —
                // the card meta under each thumb needs more separation than thumbs side by side.
                Modifier
                    .fillMaxWidth()
                    .padding(
                        start = metrics.margin - metrics.inset,
                        end = metrics.margin - metrics.inset,
                        bottom = (DesignSpacing.GridRowGap - metrics.inset * 2).coerceAtLeast(0.dp),
                    ),
                horizontalArrangement = Arrangement.spacedBy(metrics.gutter - metrics.inset * 2),
            ) {
                rows[r].forEach { entry ->
                    key(entry.key) {
                        val cell = Modifier.weight(1f).glidesForInserts(motion, entry.key)
                        when (entry) {
                            is FeedEntry.Item -> FeedGridCard(
                                entry.item,
                                actions = itemActions(entry.item, coordinator),
                                onClick = rememberItemClick(entry.item, section, coordinator, onOpen, onPlayItem),
                                modifier = cell.then(moreFocus.item(firstIndex + entry.index)).then(sectionFocus.item(entry.index))
                                    .then(removedFocus.item(entry.item)),
                                inset = metrics.inset,
                            )
                            is FeedEntry.Inserted -> entry.insert.card(cell.fadesInOnLanding(motion), metrics.inset)
                        }
                    }
                }
                repeat(columns - rows[r].size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
    if (section.collapsible && section.items.size > collapsedCount) {
        item(key = showMoreKey(sectionIndex)) {
            SectionToggle(section, collapsedCount, expanded, sectionFocus, onToggle, movesForInserts(motion, showMoreKey(sectionIndex)))
        }
    }
}

/** Keyed, so a focused toggle keeps its node (and focus) when the rows above it come and go. */
private fun showMoreKey(sectionIndex: Int) = "show-more:$sectionIndex"

/** A section's row or card: its [index]th item, or a [FeedInsert] after one. */
private sealed interface FeedEntry {
    val key: String

    class Item(override val key: String, val index: Int, val item: YtFeedItem) : FeedEntry

    class Inserted(override val key: String, val insert: FeedInsert) : FeedEntry
}

/**
 * [items] in order, each video followed by its entry of [pendingInserts], taken out as it is placed so that only the
 * video's first showing has it. One lazy key per entry: a feed can list the same video twice, and a repeated key
 * crashes the list.
 */
private fun feedEntries(sectionIndex: Int, items: List<YtFeedItem>, pendingInserts: MutableMap<String, FeedInsert>): List<FeedEntry> {
    val seen = HashMap<String, Int>()
    val entries = ArrayList<FeedEntry>(items.size + pendingInserts.size)
    items.forEachIndexed { index, item ->
        val key = "item:$sectionIndex:${item.kind}:${item.id}"
        val repeat = seen[key] ?: 0
        seen[key] = repeat + 1
        entries += FeedEntry.Item(if (repeat == 0) key else "$key#$repeat", index, item)
        if (item.kind != YtFeedItem.KIND_VIDEO) return@forEachIndexed
        pendingInserts.remove(item.id)?.let { entries += FeedEntry.Inserted("insert:${it.key}", it) }
    }
    return entries
}

/** A collapsible section's "Show more (N)" / "Show less": expanding focuses the first revealed item,
 *  collapsing keeps focus on the toggle. */
@Composable
private fun SectionToggle(section: YtSection, collapsedCount: Int, expanded: Boolean, focus: LoadMoreFocus, onToggle: () -> Unit, modifier: Modifier = Modifier) {
    val label = if (expanded) {
        stringResource(Res.string.show_less)
    } else {
        stringResource(Res.string.show_more_n, section.items.size - collapsedCount)
    }
    ShowMoreButton(
        label,
        expanded = expanded,
        modifier = modifier.then(focus.control),
        onClick = {
            if (expanded) focus.collapse() else focus.reveal(collapsedCount)
            onToggle()
        },
    )
    focus.Settle(loading = false, count = section.items.size, controlShown = true)
}

/** An item's tap, the same instance across recompositions: a page appended to [section] copies it, and the row must
 *  still skip. */
@Composable
private fun rememberItemClick(
    item: YtFeedItem,
    section: YtSection,
    coordinator: PlaybackCoordinator,
    onOpen: ((YtFeedItem) -> Unit)?,
    onPlayItem: ((YtFeedItem) -> Unit)?,
): (() -> Unit)? {
    val currentSection by rememberUpdatedState(section)
    val currentOnOpen by rememberUpdatedState(onOpen)
    val currentOnPlayItem by rememberUpdatedState(onPlayItem)
    val opens = onOpen != null
    return remember(item, coordinator, opens) {
        when (item.kind) {
            YtFeedItem.KIND_VIDEO -> ({
                val play = currentOnPlayItem
                val playSection = currentSection
                when {
                    play != null -> play(item)
                    playSection.playMode == YtSection.PLAY_QUEUE -> {
                        val videos = playSection.items.filter { it.kind == YtFeedItem.KIND_VIDEO }
                        coordinator.playAll(videos, startIndex = videos.indexOfFirst { it.id == item.id }.coerceAtLeast(0))
                    }
                    else -> coordinator.playNow(item)
                }
            })
            YtFeedItem.KIND_PLAYLIST, YtFeedItem.KIND_CHANNEL, YtFeedItem.KIND_TAG -> if (opens) ({ currentOnOpen?.invoke(item) }) else null
            else -> null
        }
    }
}

/** Overflow "Remove from playlist" on the viewer's own playlist (items carrying a removeToken). */
internal val LocalRemoveFromYtPlaylist = compositionLocalOf<((YtFeedItem) -> Unit)?> { null }

/** Overflow "Remove from watch history" on the account's history (items carrying a historyRemoveToken). */
internal val LocalRemoveFromWatchHistory = compositionLocalOf<((YtFeedItem) -> Unit)?> { null }

/** Overflow "Remove" on Discover Top tracks. Null everywhere else hides the item. */
internal val LocalRemoveFromTopTracks = compositionLocalOf<((YtFeedItem) -> Unit)?> { null }

@Composable
private fun itemActions(item: YtFeedItem, coordinator: PlaybackCoordinator): ItemActions {
    val downloadLauncher = LocalDownloadLauncher.current
    val quickPreset = downloadLauncher?.quickPreset?.collectAsStateWithLifecycle()?.value
    val removeFromTopTracks = LocalRemoveFromTopTracks.current
    val ytPlaylists = LocalYtPlaylistActions.current
    val removeFromYtPlaylist = LocalRemoveFromYtPlaylist.current
    val removeFromWatchHistory = LocalRemoveFromWatchHistory.current
    val share = LocalShareYoutube.current
    val subscribe = if (item.kind == YtFeedItem.KIND_CHANNEL) rememberChannelSubscriber(coordinator) else null
    val queueNext = stringResource(Res.string.queue_next)
    val queueLast = stringResource(Res.string.queue_last)
    val queueLocked = LocalLiveFollowing.current
    val entries = if (item.kind == YtFeedItem.KIND_VIDEO) {
        buildList {
            add(stringResource(Res.string.menu_play_single) to { coordinator.playSingle(item) })
            add(stringResource(Res.string.menu_start_radio) to { coordinator.playNow(item) })
            if (!queueLocked) {
                add(queueNext to { coordinator.playNext(item) })
                add(queueLast to { coordinator.playLater(item) })
            }
            if (ytPlaylists != null) {
                add(stringResource(Res.string.menu_add_to_playlist) to { ytPlaylists.addToPlaylist(item.id) })
            }
            if (downloadLauncher != null && !item.live) {
                add(stringResource(Res.string.cd_download) to { downloadLauncher.launch(item) })
            }
            if (share != null) add(stringResource(Res.string.cd_share) to { share(item.kind, item.id) })
            if (removeFromYtPlaylist != null && item.removeToken != null) {
                add(stringResource(Res.string.menu_remove_from_playlist) to { removeFromYtPlaylist(item) })
            }
            if (removeFromWatchHistory != null && item.historyRemoveToken != null) {
                add(stringResource(Res.string.menu_remove_from_watch_history) to { removeFromWatchHistory(item) })
            }
            if (removeFromTopTracks != null) {
                add(stringResource(Res.string.menu_remove) to { removeFromTopTracks(item) })
            }
            // Kept last: quickest to reach with a screen reader (#340).
            if (downloadLauncher != null && !item.live && quickPreset != null) {
                add(stringResource(Res.string.quick_download_menu, quickPreset.label()) to { downloadLauncher.quickLaunch(item) })
            }
        }
    } else {
        buildList {
            val channelId = (item.channelId ?: item.id).takeIf { item.kind == YtFeedItem.KIND_CHANNEL }
            if (channelId != null && subscribe != null) {
                add(stringResource(Res.string.subscribe) to { subscribe(channelId, true) })
                add(stringResource(Res.string.unsubscribe) to { subscribe(channelId, false) })
            }
            if (share != null && youtubeShareLink(item.kind, item.id) != null) {
                add(stringResource(Res.string.cd_share) to { share(item.kind, item.id) })
            }
        }
    }
    // Keyed by everything the entries capture (a new capture joins the keys): equal inputs hand back the same instance,
    // so the row can skip.
    val labels = entries.map { it.first }
    return remember(
        item, coordinator, downloadLauncher, quickPreset, removeFromTopTracks, ytPlaylists, removeFromYtPlaylist, removeFromWatchHistory, share, subscribe,
        labels,
    ) {
        ItemActions(entries)
    }
}

/** A channel row's Subscribe / Unsubscribe, reported by snackbar; null while signed out. */
@Composable
private fun rememberChannelSubscriber(coordinator: PlaybackCoordinator): ((channelId: String, subscribe: Boolean) -> Unit)? {
    val signIn = LocalSignInResolver.current
    if (signIn == null || !signIn.signedIn) return null
    val graph = coordinator.graph
    val scope = rememberCoroutineScope()
    val snackbar = LocalSnackbar.current
    return remember(graph, scope, snackbar) {
        { channelId, subscribe ->
            scope.launch {
                val log = graph.logger?.fork("channel-subscribe", mapOf("channelId" to channelId))
                val message = try {
                    graph.engines.subscribeChannel(channelId, subscribe, log)
                    getString(if (subscribe) Res.string.subscribed else Res.string.unsubscribed)
                } catch (error: CancellationException) {
                    throw error
                } catch (error: Throwable) {
                    log?.log(Logger.Level.WARN, "subscribe from a channel row failed", error)
                    errorText(error.errorCode() ?: "E20161").load()
                }
                snackbar(message)
            }
        }
    }
}

/** The feed filter chips ("All / Music / Gaming…"); tapping one reloads the feed through its token.
 *  The engine picks the layout ([Pager.State.Ready.chipsWrap]): wrapped to as many lines as needed
 *  (the music library's fixed filter set), or the default horizontal scroll (the open-ended strips
 *  everywhere else). A sort menu, when the page publishes one, rides inline at the end either way. */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun FeedChips(state: Pager.State.Ready, pager: Pager) {
    if (state.chips.isEmpty() && state.sort.isEmpty()) return
    var deleting by remember { mutableStateOf<YtChip?>(null) }
    deleting?.let { chip ->
        DeleteCustomFeedDialog(
            onConfirm = {
                deleting = null
                pager.deleteCustomFeed(chip)
            },
            onDismiss = { deleting = null },
        )
    }
    // Keep-content reload either way: the list stays put with the tapped chip spinning, so a
    // failed chip fetch keeps the current data (error → snackbar) instead of blanking the screen.
    if (state.chipsWrap) {
        androidx.compose.foundation.layout.FlowRow(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = DesignSpacing.MarginCompact, vertical = DesignSpacing.Space8),
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
        ) {
            state.chips.forEach { chip ->
                FeedChipItem(chip, state, pager) { deleting = it }
            }
            if (state.sort.isNotEmpty()) {
                FeedSortMenu(state.sort) { token -> pager.reload(token) }
            }
        }
        return
    }
    val chipScroll = rememberLazyListState()
    LazyRow(
        Modifier.fillMaxWidth().horizontalWheelScroll(chipScroll),
        state = chipScroll,
        contentPadding = PaddingValues(horizontal = DesignSpacing.MarginCompact, vertical = DesignSpacing.Space8),
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        items(state.chips) { chip ->
            FeedChipItem(chip, state, pager) { deleting = it }
        }
        if (state.sort.isNotEmpty()) {
            item { FeedSortMenu(state.sort) { token -> pager.reload(token) } }
        }
    }
}

/** The server sort menu ("Recent activity ⌄"): the current order named on the trigger, the options
 *  in a dropdown; picking one re-serves the feed through its continuation token (keep-content). */
@Composable
private fun FeedSortMenu(options: List<YtChip>, modifier: Modifier = Modifier, onSelect: (String?) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val current = options.firstOrNull { it.selected } ?: options.first()
    Box(modifier) {
        ChipTapArea({ open = true }) { indication ->
            Row(
                Modifier
                    .focusClip(RoundedCornerShape(999.dp))
                    .then(indication)
                    .chipPadding(leadingIcon = true),
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    Icons.AutoMirrored.Filled.Sort,
                    null,
                    Modifier.size(16.dp).spokenAs(stringResource(Res.string.cd_sort)),
                    tint = DesignColors.InkSoft,
                )
                Text(
                    current.title,
                    style = TextStyle(fontSize = ChipTextSize, fontWeight = FontWeight.Medium, color = DesignColors.Ink),
                    maxLines = 1,
                )
            }
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            options.forEach { option ->
                DropdownMenuItem(
                    text = { Text(option.title) },
                    leadingIcon = {
                        if (option.selected) {
                            Icon(Icons.Default.Check, null, Modifier.size(18.dp), tint = DesignColors.Accent)
                        }
                    },
                    onClick = {
                        open = false
                        if (!option.selected) onSelect(option.token)
                    },
                )
            }
        }
    }
}

private fun YtChip.isReloading(state: Pager.State.Ready): Boolean =
    state.refreshing && token != null && token == state.reloadingChipToken

/** One chip of a feed's row: the create-a-custom-feed chip leads with "+", and the selected saved
 *  custom feed carries ⋮ → Delete, which [onDelete] confirms. */
@Composable
private fun FeedChipItem(chip: YtChip, state: Pager.State.Ready, pager: Pager, onDelete: (YtChip) -> Unit) {
    val deletable = chip.selected && chip.deleteToken != null && pager.supportsCustomFeeds
    var menuOpen by remember { mutableStateOf(false) }
    Box {
        FeedChip(
            chip.title,
            selected = chip.selected,
            loading = chip.isReloading(state) || (deletable && state.customFeedDeleting),
            leadingIcon = if (chip.createsFeed) Icons.Default.Add else null,
            onMore = if (deletable && !state.customFeedDeleting) ({ menuOpen = true }) else null,
        ) { pager.reload(chip.token) }
        DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
            DropdownMenuItem(
                text = { Text(stringResource(Res.string.custom_feed_delete)) },
                onClick = {
                    menuOpen = false
                    onDelete(chip)
                },
            )
        }
    }
}

@Composable
private fun DeleteCustomFeedDialog(onConfirm: () -> Unit, onDismiss: () -> Unit) {
    ElevatedBarDialog(
        title = stringResource(Res.string.custom_feed_delete_title),
        onDismiss = onDismiss,
        canScrollBackward = false,
        canScrollForward = false,
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss)
            TextButton(onClick = onConfirm) {
                Text(stringResource(Res.string.custom_feed_delete), color = MaterialTheme.colorScheme.error)
            }
        },
    ) {
        Text(
            stringResource(Res.string.custom_feed_delete_message),
            Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space16),
            style = MaterialTheme.typography.bodyMedium,
            color = DesignColors.Ink,
        )
    }
}

/** The "+ Custom feed" chip's page: YouTube's form for describing a feed, its example prompts
 *  (each adds to the prompt) and the submit, which then waits on the feed being built. */
@Composable
private fun CustomFeedFormPane(form: YtCustomFeedForm, state: Pager.State.Ready, pager: Pager) {
    val failure = state.customFeedFailure
    val failureText = failure?.let { it.userMessage?.let { said -> "$said (${it.code})" } ?: errorMessage(it.code) }
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier
                .widthIn(max = DesignSpacing.FormMaxWidth)
                .fillMaxWidth()
                .padding(horizontal = DesignSpacing.MarginCompact, vertical = DesignSpacing.Space16),
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
        ) {
            Text(
                form.title ?: stringResource(Res.string.custom_feed_title),
                style = TextStyle(fontSize = 18.sp, fontWeight = FontWeight.SemiBold),
                color = DesignColors.InkStrong,
            )
            AppTextField(
                value = state.customFeedPrompt,
                onValueChange = pager::updateCustomFeedPrompt,
                label = form.placeholder ?: stringResource(Res.string.custom_feed_prompt_hint),
                singleLine = false,
                isError = failure != null,
                supportingText = failureText ?: "${state.customFeedPrompt.length}/${Pager.CUSTOM_FEED_PROMPT_MAX}",
            )
            if (form.suggestions.isNotEmpty()) {
                Column {
                    val arrow = if (LocalLayoutDirection.current == LayoutDirection.Rtl) {
                        Icons.Default.SubdirectoryArrowLeft
                    } else {
                        Icons.Default.SubdirectoryArrowRight
                    }
                    form.suggestions.forEach { suggestion ->
                        Row(
                            Modifier
                                .bleed(DesignSpacing.Space8, 0.dp)
                                .fillMaxWidth()
                                .focusClip(RoundedCornerShape(DesignSpacing.Space8))
                                .clickable(enabled = !state.customFeedSubmitting, role = Role.Button) {
                                    pager.appendCustomFeedSuggestion(suggestion)
                                }
                                .padding(DesignSpacing.Space8),
                            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
                        ) {
                            Icon(arrow, null, Modifier.size(18.dp), tint = DesignColors.InkSoft)
                            Text(suggestion, style = MaterialTheme.typography.bodyMedium, color = DesignColors.Ink)
                        }
                    }
                }
            }
            if (state.customFeedSubmitting) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
                ) {
                    CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                    Text(
                        form.pendingMessage ?: stringResource(Res.string.custom_feed_building),
                        style = MaterialTheme.typography.bodyMedium,
                        color = DesignColors.InkSoft,
                    )
                }
            } else {
                Button(
                    onClick = pager::createCustomFeed,
                    enabled = state.customFeedPrompt.isNotBlank(),
                    modifier = Modifier.focusRing(ButtonDefaults.shape),
                ) { Text(stringResource(Res.string.custom_feed_create)) }
            }
            form.disclaimer?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = DesignColors.InkSoft)
            }
        }
    }
}

/** One feed filter pill; [onClick] null = a non-interactive label in the same style. [choice] false
 *  when [selected] only emphasizes an action, so screen readers don't call it selected. [loading]
 *  spins after the title while the page it filters to loads. [onMore] adds a trailing ⋮ of its own. */
@Composable
fun FeedChip(
    title: String,
    selected: Boolean,
    choice: Boolean = true,
    loading: Boolean = false,
    leadingIcon: ImageVector? = null,
    onMore: (() -> Unit)? = null,
    onClick: (() -> Unit)?,
) {
    val contentColor = if (selected) Color.White else DesignColors.InkSoft
    ChipTapArea(onClick, selected = selected.takeIf { choice }) { indication ->
        Row(
            Modifier
                .focusClip(RoundedCornerShape(999.dp))
                .background(if (selected) DesignColors.Accent else Color.Transparent)
                .border(1.dp, if (selected) DesignColors.Accent else DesignColors.Outline, RoundedCornerShape(999.dp))
                .then(indication)
                .chipPadding(leadingIcon = leadingIcon != null),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (leadingIcon != null) 5.dp else DesignSpacing.Space8),
        ) {
            if (leadingIcon != null) Icon(leadingIcon, null, Modifier.size(16.dp), tint = contentColor)
            Text(title, style = TextStyle(fontSize = ChipTextSize, color = contentColor), maxLines = 1)
            if (loading) {
                CircularProgressIndicator(Modifier.size(12.dp), color = contentColor, strokeWidth = 2.dp)
            }
            if (onMore != null) {
                // Laid out at the icon's size so the pill keeps its height; the overhang widens the touch target.
                Box(
                    Modifier
                        .bleed(4.dp, 4.dp)
                        .size(24.dp)
                        .focusClip(RoundedCornerShape(999.dp))
                        .clickable(role = Role.Button, onClick = onMore)
                        .a11yActionLabel(stringResource(Res.string.cd_more)),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(Icons.Default.MoreVert, null, Modifier.size(16.dp), tint = contentColor)
                }
            }
        }
    }
}

/**
 * Music-first ordering for the Home feed (a music app's home): YouTube Mixes (the endless RD…
 * radios) first, then music videos, then videos from an Official Artist Channel, then verified
 * channels, then the rest. Every other item type (regular playlists, channels) is PINNED — it
 * keeps its exact slot while the ranked items reorder through the remaining slots (stable within
 * each band).
 */
internal fun rankMusicFirst(items: List<YtFeedItem>): List<YtFeedItem> {
    fun band(item: YtFeedItem): Int? = when {
        item.kind == YtFeedItem.KIND_PLAYLIST && item.id.startsWith("RD") -> 0
        item.kind != YtFeedItem.KIND_VIDEO -> null // pinned
        item.musicVideo -> 1
        item.ownerBadge == YtFeedItem.OWNER_BADGE_ARTIST -> 2
        item.ownerBadge == YtFeedItem.OWNER_BADGE_VERIFIED -> 3
        else -> 4
    }
    val movable = items.filter { band(it) != null }.sortedBy { band(it) }
    var next = 0
    return items.map { item -> if (band(item) == null) item else movable[next++] }
}

/** The three feed layout bands a surface width falls into. */
internal enum class FeedLayout { SquareList, WideList, Grid }

/** Where the grid starts: two [GRID_CARD_MIN_WIDTH] cards fit at the compact margin and gutter. */
internal val FEED_GRID_MIN_WIDTH: androidx.compose.ui.unit.Dp
    get() = GRID_CARD_MIN_WIDTH * 2 + DesignSpacing.Space8 + DesignSpacing.MarginCompact * 2

/** The ONE place the feed breakpoints live: square list under 320dp, 16:9 list below
 *  [FEED_GRID_MIN_WIDTH], then the grid ([gridColumnsFor] columns). */
internal fun feedLayoutFor(width: androidx.compose.ui.unit.Dp): FeedLayout = when {
    width < 320.dp -> FeedLayout.SquareList
    width < FEED_GRID_MIN_WIDTH -> FeedLayout.WideList
    else -> FeedLayout.Grid
}

/** Feed list rows under 380dp use [ListTitleCompactStyle]. */
internal fun feedCompactTitleFor(width: androidx.compose.ui.unit.Dp): Boolean = width < 380.dp

/** Min-item-width model: the MOST columns (≥2) keeping every card ≥ [GRID_CARD_MIN_WIDTH], with
 *  the gutter between columns counted. Cards grow toward the next column, never below the min. */
internal fun gridColumnsFor(width: androidx.compose.ui.unit.Dp): Int {
    val metrics = gridMetricsFor(width)
    return kotlin.math.floor((width - metrics.margin * 2 + metrics.gutter) / (GRID_CARD_MIN_WIDTH + metrics.gutter))
        .toInt()
        .coerceAtLeast(2)
}

@Composable
internal fun CenteredBox(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Box(modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) { content() }
}
