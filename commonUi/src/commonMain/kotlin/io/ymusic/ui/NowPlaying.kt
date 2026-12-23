package io.ymusic.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.outlined.PlaylistAdd
import androidx.compose.material.icons.automirrored.outlined.QueueMusic
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.ClosedCaption
import androidx.compose.material.icons.filled.CropFree
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.FastForward
import androidx.compose.material.icons.filled.FastRewind
import androidx.compose.material.icons.filled.FitScreen
import androidx.compose.material.icons.filled.Fullscreen
import androidx.compose.material.icons.filled.FullscreenExit
import androidx.compose.material.icons.filled.GpsFixed
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.RepeatOne
import androidx.compose.material.icons.filled.ScreenRotation
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.StayCurrentLandscape
import androidx.compose.material.icons.filled.StayCurrentPortrait
import androidx.compose.material.icons.outlined.ClosedCaptionOff
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Equalizer
import androidx.compose.material.icons.outlined.FileDownload
import androidx.compose.material.icons.outlined.GraphicEq
import androidx.compose.material.icons.outlined.Image
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.Lyrics
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material.icons.outlined.Sensors
import androidx.compose.material.icons.outlined.Share
import androidx.compose.material.icons.outlined.Speed
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.dynamicengine.yt.YtFeedItem
import io.ymusic.mediastore.model.MediaStoreItem
import io.ymusic.player.LoopMode
import io.ymusic.player.PlayableItem
import io.ymusic.player.PlaybackState
import io.ymusic.player.PlaybackStatus
import io.ymusic.player.Player
import io.ymusic.player.Progress
import io.ymusic.player.QueueMore
import io.ymusic.player.QueueState
import io.ymusic.player.VideoQualityOption
import io.ymusic.player.VideoQualityState
import io.ymusic.player.isEnded
import io.ymusic.player.isPlaying
import io.ymusic.settings.AppSettings
import io.ymusic.settings.SettingsStore
import io.ymusic.settings.flow
import io.ymusic.settings.put
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.a11y_behind_live
import io.ymusic.ui.resources.a11y_downloaded
import io.ymusic.ui.resources.a11y_now_playing
import io.ymusic.ui.resources.a11y_playback_position
import io.ymusic.ui.resources.a11y_x_of_y
import io.ymusic.ui.resources.audio_only
import io.ymusic.ui.resources.badge_live
import io.ymusic.ui.resources.captions_auto_translate
import io.ymusic.ui.resources.captions_off
import io.ymusic.ui.resources.cd_captions
import io.ymusic.ui.resources.cd_close
import io.ymusic.ui.resources.cd_download
import io.ymusic.ui.resources.cd_exit_fullscreen
import io.ymusic.ui.resources.cd_fill_video
import io.ymusic.ui.resources.cd_fit_video
import io.ymusic.ui.resources.cd_forward10
import io.ymusic.ui.resources.cd_fullscreen
import io.ymusic.ui.resources.cd_hide_queue
import io.ymusic.ui.resources.cd_more
import io.ymusic.ui.resources.cd_next
import io.ymusic.ui.resources.cd_pause
import io.ymusic.ui.resources.cd_play
import io.ymusic.ui.resources.cd_previous
import io.ymusic.ui.resources.cd_repeat_all
import io.ymusic.ui.resources.cd_repeat_off
import io.ymusic.ui.resources.cd_repeat_one
import io.ymusic.ui.resources.cd_rewind10
import io.ymusic.ui.resources.cd_screen_rotation
import io.ymusic.ui.resources.cd_scroll_to_now_playing
import io.ymusic.ui.resources.cd_share
import io.ymusic.ui.resources.cd_show_queue
import io.ymusic.ui.resources.cd_shuffle
import io.ymusic.ui.resources.download_audio_track
import io.ymusic.ui.resources.download_quality
import io.ymusic.ui.resources.error_captcha
import io.ymusic.ui.resources.error_network
import io.ymusic.ui.resources.error_supervised_account
import io.ymusic.ui.resources.ic_sponsor_block
import io.ymusic.ui.resources.media_engine_unavailable
import io.ymusic.ui.resources.menu_add_to_playlist
import io.ymusic.ui.resources.menu_details_comments
import io.ymusic.ui.resources.menu_go_to_album
import io.ymusic.ui.resources.menu_go_to_artist
import io.ymusic.ui.resources.menu_reload_player
import io.ymusic.ui.resources.menu_search_lyrics
import io.ymusic.ui.resources.menu_speed_pitch
import io.ymusic.ui.resources.menu_start_radio
import io.ymusic.ui.resources.play_again_track_of
import io.ymusic.ui.resources.playback_add_folder_again
import io.ymusic.ui.resources.playback_botguard_failed
import io.ymusic.ui.resources.playback_failed
import io.ymusic.ui.resources.playback_file_missing
import io.ymusic.ui.resources.playback_folder_access_lost
import io.ymusic.ui.resources.playback_retry_later
import io.ymusic.ui.resources.playback_sign_in_required
import io.ymusic.ui.resources.playback_unavailable
import io.ymusic.ui.resources.playback_video_unsupported
import io.ymusic.ui.resources.queue_end
import io.ymusic.ui.resources.queue_load_failed
import io.ymusic.ui.resources.queue_load_more
import io.ymusic.ui.resources.queue_loading_more
import io.ymusic.ui.resources.queue_next
import io.ymusic.ui.resources.queue_save_as_yt_playlist
import io.ymusic.ui.resources.remove_from_queue
import io.ymusic.ui.resources.retry
import io.ymusic.ui.resources.rotation_free
import io.ymusic.ui.resources.rotation_lock_landscape
import io.ymusic.ui.resources.rotation_lock_portrait
import io.ymusic.ui.resources.signin_button
import io.ymusic.ui.resources.sound_eq
import io.ymusic.ui.resources.sponsor_block_excluded
import io.ymusic.ui.resources.sponsor_block_included
import io.ymusic.ui.resources.up_next
import io.ymusic.ui.resources.video_quality_auto
import io.ymusic.ui.resources.ymix_cant_play_here
import io.ymusic.ui.resources.ymix_create_station_from_queue
import io.ymusic.ui.resources.ymix_station_by
import io.ymusic.ui.resources.ymix_sync_with_everyone
import io.ymusic.ui.resources.yt_playlist_queue_empty
import io.ymusic.ui.sponsorblock.SponsorBlockState
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.StringResource
import org.jetbrains.compose.resources.painterResource
import org.jetbrains.compose.resources.stringResource
import projectcommon.error.Playability
import projectcommon.error.errorCode
import kotlin.math.roundToInt
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds
import kotlin.time.TimeSource

internal fun formatMillis(ms: Long): String {
    val total = (ms / 1000).coerceAtLeast(0)
    val h = total / 3600
    val m = (total % 3600) / 60
    val s = total % 60
    return if (h > 0) {
        "$h:${m.toString().padStart(2, '0')}:${s.toString().padStart(2, '0')}"
    } else {
        "$m:${s.toString().padStart(2, '0')}"
    }
}

/** True when the portrait title/seek/transport block (list item 0) has left the viewport. */
private fun inlineControlsOffscreen(listState: LazyListState): Boolean {
    val visible = listState.layoutInfo.visibleItemsInfo
    if (visible.isEmpty()) return false
    if (listState.firstVisibleItemIndex >= 1) return true
    val item0 = visible.find { it.index == 0 }
    return item0 == null || item0.offset + item0.size <= 0
}

/** True when list item 0 is taller than the list itself: in a window this short the inline transport never shows whole. */
private fun inlineControlsClipped(listState: LazyListState): Boolean {
    val layoutInfo = listState.layoutInfo
    val item0 = layoutInfo.visibleItemsInfo.find { it.index == 0 } ?: return false
    return item0.size > layoutInfo.viewportEndOffset - layoutInfo.viewportStartOffset
}

/**
 * The docked mini-player (design/final/library.html `.mini`): tap to expand to Now Playing.
 *
 * [surface] is the shared video container, kept mounted under the cover so playback goes on while Now Playing is
 * closed.
 */
@Composable
fun MiniPlayer(
    coordinator: PlaybackCoordinator,
    surface: (@Composable (Modifier) -> Unit)? = null,
    onExpand: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val status by coordinator.player.status.collectAsStateWithLifecycle()
    val progress by coordinator.player.progress.collectAsStateWithLifecycle()
    val queue by coordinator.player.queue.collectAsStateWithLifecycle()
    val item = queue.currentItem ?: return

    val density = LocalDensity.current
    var colH by remember { mutableIntStateOf(0) }
    val tileH = with(density) { if (colH > 0) colH.toDp() else 48.dp }
    SwipeDownDismissBox(
        onDismiss = {
            coordinator.player.stop()
            coordinator.player.clearQueue()
        },
        modifier = modifier.fillMaxWidth(),
        commitFractionOfHeight = 1f / 3f,
        restingShadow = true,
        enabled = platformUsesTouch && !desktopLayoutHole,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClick = onExpand),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val station = LocalLiveStation.current?.title
            MiniArtTile(coordinator, item, surface, onExpand, Modifier.height(tileH).aspectRatio(16f / 9f), coverOnly = true, liveTag = station == null)
            Column(
                Modifier.weight(1f)
                    .background(DesignColors.SurfaceDim)
                    .onSizeChanged { colH = it.height },
            ) {
                MiniProgress({ progress }, Modifier.fillMaxWidth().height(4.dp))
                Row(
                    Modifier.fillMaxWidth().padding(start = 12.dp, end = 8.dp, top = 6.dp, bottom = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(
                            item.displayTitle,
                            style = TextStyle(fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.Ink),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        val artistStyle = TextStyle(fontSize = 11.sp, color = DesignColors.InkSecondary)
                        val playingOn = LocalPlayingOn.current
                        if (playingOn != null) {
                            PlayingOnLine(playingOn, artistStyle)
                        } else {
                            PlayerArtistLine(station ?: artistText(item, status), artistStyle, tag = station != null)
                        }
                    }
                    IconButton(
                        onClick = { coordinator.player.togglePlay() },
                        modifier = Modifier.a11yActionLabel(
                            stringResource(if (status.showsPause()) Res.string.cd_pause else Res.string.cd_play),
                        ),
                    ) {
                        Icon(
                            if (status.showsPause()) Icons.Default.Pause else Icons.Default.PlayArrow,
                            null,
                            tint = DesignColors.InkMuted,
                        )
                    }
                    val liveLocked = LocalLiveLocked.current
                    IconButton(
                        onClick = { coordinator.transport.skipNext() },
                        enabled = !liveLocked,
                        modifier = Modifier.a11yActionLabel(stringResource(Res.string.cd_next)),
                    ) {
                        Icon(Icons.Default.SkipNext, null, tint = DesignColors.InkMuted.lockedAlpha(liveLocked))
                    }
                }
            }
        }
    }
}

/** The mini player's picture: the shared video [surface] while one is passed, else the cover. */
@Composable
internal fun MiniArtTile(
    coordinator: PlaybackCoordinator,
    item: PlayableItem,
    surface: (@Composable (Modifier) -> Unit)?,
    onExpand: () -> Unit,
    modifier: Modifier = Modifier,
    /** Shows the cover over the [surface], which stays mounted so playback keeps going. */
    coverOnly: Boolean = false,
    /** While following a room, "• ymix" in the picture's corner. */
    liveTag: Boolean = false,
) {
    val status by coordinator.player.status.collectAsStateWithLifecycle()
    Box(
        modifier.then(if (desktopLayoutHole) Modifier else Modifier.background(Color.Black)),
        contentAlignment = Alignment.Center,
    ) {
        val audioOnly = showsAudioOnly(coordinator.player)
        if (surface != null) {
            VideoHole(coordinator.player, surface, Modifier.fillMaxSize())
        }
        if (coverOnly || audioOnly || surface == null) {
            AudioOnlyCover(item.displayThumbnailUrl, Modifier.fillMaxSize())
        }
        BufferingIndicator(status, size = 22.dp, strokeWidth = 2.dp)
        if (liveTag && LocalLiveFollowing.current) YmixThumbTag(Modifier.align(Alignment.TopStart).padding(DesignSpacing.Space4))
        Box(
            Modifier.matchParentSize()
                .focusProperties { canFocus = false }
                .a11ySilent()
                .clickable(onClick = onExpand),
        )
    }
}

@Composable
internal fun MiniProgress(progress: () -> Progress, modifier: Modifier = Modifier) {
    val livePlay = livePlayShown()
    LinearProgressIndicator(
        progress = {
            val current = progress().trimmedFor(livePlay)
            if (current.durationMs > 0) current.positionMs.toFloat() / current.durationMs else 0f
        },
        modifier = modifier.a11ySilent(),
        color = DesignColors.Accent,
        trackColor = Color.Transparent,
        strokeCap = StrokeCap.Butt,
        drawStopIndicator = {},
        gapSize = 0.dp,
    )
}

/**
 * Full Now Playing (design/final/now-playing.html). Layout follows the window's shape:
 * portrait/tablet = the top-bar · video · meta · seek · transport · queue column; landscape
 * (width > height, from [SideBySideMinWidth]) = the split — video fills the left with the controls
 * overlaid on it, and a fixed right pane carries the top bar and the queue; its queue toggle leaves the
 * video alone, edge to edge. Full screen hides the system bars and keeps the landscape layout; in
 * portrait it is the video alone, without the queue toggle.
 */
private val LocalOpenChannel = staticCompositionLocalOf<(url: String, title: String) -> Unit> { { _, _ -> } }

private val LocalOpenLogin = staticCompositionLocalOf<() -> Unit> { {} }

/** Opens the screen of the station with this id; null where there is none to open. */
private val LocalOpenStation = staticCompositionLocalOf<((stationId: String) -> Unit)?> { null }

@Composable
fun NowPlayingScreen(
    graph: AppGraph,
    coordinator: PlaybackCoordinator,
    onClose: () -> Unit,
    onPeek: (Float) -> Unit = {},
    onOpenChannel: (url: String, title: String) -> Unit = { _, _ -> },
    onLogin: () -> Unit = {},
    onOpenStation: ((stationId: String) -> Unit)? = null,
) {
    var fullscreen by remember { mutableStateOf(graph.pip.fullscreenRequested.value) }
    val fullscreenRequested by graph.pip.fullscreenRequested.collectAsStateWithLifecycle()
    LaunchedEffect(fullscreenRequested) {
        if (!fullscreenRequested) return@LaunchedEffect
        fullscreen = true
        graph.pip.fullscreenRequested.value = false
    }
    var queueShown by graph.nowPlayingQueueShown
    if (fullscreen) {
        SyncImmersiveSystemBars(immersive = true)
        SyncSensorRotation(graph.videoRotation.value)
    }
    DisposableEffect(fullscreen) {
        graph.pip.videoFullscreen.value = fullscreen
        onDispose {
            graph.pip.videoFullscreen.value = false
            graph.videoFillScreen.value = false
        }
    }
    val status by coordinator.player.status.collectAsStateWithLifecycle()
    val showsPause = status.showsPause()
    val audioOnly = showsAudioOnly(coordinator.player)
    KeepScreenOn(status.state.isPlaying() && !status.state.isEnded() && !audioOnly)
    val armed = VideoOverlayNative.armed
    val overlayVisible = VideoOverlayNative.visible
    val showGen = VideoOverlayNative.showGen
    val scrubbing = VideoOverlayNative.scrubbing
    val menusOpen = VideoOverlayNative.menusOpen
    LaunchedEffect(showsPause, armed, overlayVisible, showGen, scrubbing, menusOpen) {
        if (armed && overlayVisible && showsPause && !scrubbing && menusOpen == 0) {
            delay(OVERLAY_HIDE_DELAY_MS)
            VideoOverlayNative.visible = false
        }
    }
    DisposableEffect(Unit) {
        onDispose { VideoOverlayNative.armed = false }
    }
    val shell = @Composable {
        BoxWithConstraints {
            val wide = maxWidth > maxHeight
            val landscape = wide && maxWidth >= SideBySideMinWidth
            val toggleFullscreen = { fullscreen = !fullscreen }
            val toggleQueue = { queueShown = !queueShown }
            when {
                landscape && queueShown -> LandscapeNowPlaying(
                    graph,
                    coordinator,
                    onClose,
                    fullscreen = fullscreen,
                    onToggleFullscreen = toggleFullscreen,
                    onHideQueue = toggleQueue,
                )
                landscape || fullscreen -> VideoOnlyNowPlaying(
                    graph,
                    coordinator,
                    fullscreen = fullscreen,
                    onToggleFullscreen = toggleFullscreen,
                    onShowQueue = if (landscape) toggleQueue else null,
                    onClose = if (fullscreen) null else onClose,
                )
                else -> PortraitNowPlaying(
                    graph,
                    coordinator,
                    onClose,
                    onFullscreen = { fullscreen = true },
                    videoHeight = if (wide) minOf(maxWidth * 9f / 16f, maxHeight * WideStackedVideoShare) else null,
                )
            }
        }
    }
    SwipeDownDismissBox(
        onDismiss = onClose,
        modifier = Modifier.then(if (fullscreen) Modifier else Modifier.statusBarsPadding()).fillMaxSize(),
        onPeek = onPeek,
        enabled = platformUsesTouch && !desktopLayoutHole,
    ) {
        // No full-screen fill: the video hole is opaque (TextureView) and the chrome paints
        // Surface itself. A wrapping Surface under the picture is 1× overdraw on every pixel.
        CompositionLocalProvider(LocalOpenChannel provides onOpenChannel, LocalOpenLogin provides onLogin, LocalOpenStation provides onOpenStation) {
            // A key press brings back auto-hidden video controls, so Tab can reach them again.
            Box(
                Modifier.fillMaxSize().onPreviewKeyEvent { event ->
                    if (event.type == KeyEventType.KeyDown && VideoOverlayNative.armed) VideoOverlayNative.show()
                    false
                },
            ) {
                if (platformUsesTouch) shell() else FocusCatcher { shell() }
            }
        }
    }
}

/**
 * Without touch, focus must never fall out of Now Playing: when the focused control goes away (Full screen swaps the
 * layout, auto-hidden controls leave composition), a catcher takes focus so keys cannot reach anything else composed.
 * It can take focus only while armed, so it is never a D-pad target otherwise; any key on it brings the controls back
 * and moves focus to the first one, or to the seek bar for Left/Right.
 */
/** The overlay control a [FocusCatcher] hands focus to: play/pause. */
private val LocalOverlayEntryFocus = staticCompositionLocalOf<FocusRequester?> { null }

/** The video overlay's seek bar, where a [FocusCatcher] sends Left/Right. */
private val LocalOverlaySeekFocus = staticCompositionLocalOf<FocusRequester?> { null }

@Composable
private fun FocusCatcher(content: @Composable () -> Unit) {
    val catcher = remember { FocusRequester() }
    val entry = remember { FocusRequester() }
    val seekBar = remember { FocusRequester() }
    var enterSeekBar by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    var armed by remember { mutableStateOf(false) }
    var held by remember { mutableStateOf(false) }
    var rootHasFocus by remember { mutableStateOf(false) }
    var enterControls by remember { mutableStateOf(0) }
    LaunchedEffect(enterControls) {
        if (enterControls == 0) return@LaunchedEffect
        // The controls compose a frame or two after show(); hand focus over once play/pause exists.
        repeat(ENTRY_FOCUS_FRAMES) {
            withFrameNanos { }
            if (enterSeekBar && seekBar.requestFocus(FocusDirection.Enter)) return@LaunchedEffect
            if (entry.requestFocus(FocusDirection.Enter)) return@LaunchedEffect
        }
    }
    Box(
        Modifier.fillMaxSize()
            .onFocusChanged { state ->
                rootHasFocus = state.hasFocus
                if (state.hasFocus) return@onFocusChanged
                // A frame later, in case focus was only moving between controls.
                scope.launch {
                    withFrameNanos { }
                    if (rootHasFocus) return@launch
                    armed = true
                    withFrameNanos { }
                    catcher.requestFocus(FocusDirection.Enter)
                }
            }
            .focusGroup(),
    ) {
        Box(
            Modifier.size(1.dp)
                .focusProperties { canFocus = armed }
                .focusRequester(catcher)
                .onFocusChanged { state ->
                    if (state.isFocused) {
                        held = true
                    } else if (held) {
                        held = false
                        armed = false
                    }
                }
                .onKeyEvent { event ->
                    if (event.type == KeyEventType.KeyDown) {
                        VideoOverlayNative.show()
                        enterSeekBar = event.key == Key.DirectionLeft || event.key == Key.DirectionRight
                        enterControls++
                    }
                    true
                }
                .focusable(),
        )
        CompositionLocalProvider(LocalOverlayEntryFocus provides entry, LocalOverlaySeekFocus provides seekBar) { content() }
    }
}

private const val ENTRY_FOCUS_FRAMES = 10

/** The item's artist, or for a YouTube video queued without one, the channel its player response names. */
internal fun artistText(current: PlayableItem?, status: PlaybackStatus): String? =
    current?.displaySubtitle ?: currentDetails(current as? PlayableItem.YtMedia, status)?.channelTitle

private fun currentDetails(video: PlayableItem.YtMedia?, status: PlaybackStatus) =
    status.details?.takeIf { video != null && it.videoId == video.videoId }

/** The current item's artist line. A YouTube video's opens its channel — from the queue item, or
 *  once the player response names it. */
@Composable
private fun ArtistLine(current: PlayableItem?, status: PlaybackStatus, style: TextStyle, modifier: Modifier) {
    val text = artistText(current, status) ?: return
    val video = current as? PlayableItem.YtMedia
    val url = video?.channelUrl ?: currentDetails(video, status)?.channelUrl
    val openChannel = LocalOpenChannel.current
    Text(
        text,
        style = style,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier.then(
            if (url != null) {
                Modifier.bleed(DesignSpacing.Space8, DesignSpacing.Space4).focusClip(RoundedCornerShape(6.dp))
                    .clickable { openChannel(url, text) }
                    .padding(horizontal = DesignSpacing.Space8, vertical = DesignSpacing.Space4)
            } else {
                Modifier
            },
        ),
    )
}

/**
 * The video alone, edge to edge, with the auto-hiding overlay: landscape with the queue hidden, and full screen in
 * portrait. [onShowQueue] null leaves out the queue toggle, [onClose] null the close button.
 */
@Composable
private fun VideoOnlyNowPlaying(
    graph: AppGraph,
    coordinator: PlaybackCoordinator,
    fullscreen: Boolean,
    onToggleFullscreen: () -> Unit,
    onShowQueue: (() -> Unit)?,
    onClose: (() -> Unit)?,
) {
    val player = coordinator.player
    val status by player.status.collectAsStateWithLifecycle()
    val progress by player.progress.collectAsStateWithLifecycle()
    val queue by player.queue.collectAsStateWithLifecycle()
    val current = queue.currentItem
    val live = rememberLiveRoomView(graph)

    SideEffect { VideoOverlayNative.armed = true }
    LaunchedEffect(Unit) { VideoOverlayNative.show() }
    DisposableEffect(Unit) {
        onDispose { graph.videoFillScreen.value = false }
    }
    val rotation by graph.videoRotation
    val fillScreen by graph.videoFillScreen
    var controlsStrip by remember { mutableStateOf<Dp?>(null) }
    // Out here: the overlay leaves composition while hidden, and a reload on every show pops the button in late.
    val sponsorBlock = rememberSponsorBlockState(coordinator)
    Box(Modifier.fillMaxSize()) {
        PlayerSurfaceHole(
            player,
            graph.playerSurface,
            current?.displayThumbnailUrl,
            Modifier.fillMaxSize(),
            fill = fillScreen,
            settings = graph.settings,
        )
        VideoOverlayHost(
            Modifier.fillMaxSize().then(if (fullscreen) Modifier else Modifier.windowInsetsPadding(WindowInsets.navigationBars)),
        ) {
            BufferingIndicator(status)
            AutoHidingOverlay {
                VideoOnlyControls(
                    coordinator, status, { progress }, current,
                    sponsorBlock = sponsorBlock,
                    fullscreen = fullscreen,
                    fillScreen = fillScreen,
                    onToggleFill = { graph.videoFillScreen.value = !graph.videoFillScreen.value },
                    rotation = rotation,
                    onSelectRotation = if (fullscreen && rotationLockSupported) {
                        { graph.videoRotation.value = it }
                    } else {
                        null
                    },
                    onToggleFullscreen = onToggleFullscreen,
                    onShowQueue = onShowQueue,
                    onClose = onClose,
                    onStripHeight = { controlsStrip = it },
                )
            }
            status.error?.let { PlaybackFailure(graph, it, VideoOverlayNative.showing, controlsStrip) }
            PlayerCaptionOverlay(graph, graph.player, VideoOverlayNative.showing, fill = fillScreen, controlsStrip = controlsStrip)
            live?.let { LiveListeners(it, Modifier.align(Alignment.TopEnd).keepBelowStatusBar().fullscreenSidePadding()) }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun PortraitNowPlaying(
    graph: AppGraph,
    coordinator: PlaybackCoordinator,
    onClose: () -> Unit,
    onFullscreen: () -> Unit,
    videoHeight: Dp? = null,
) {
    val player = coordinator.player
    val status by player.status.collectAsStateWithLifecycle()
    val progress by player.progress.collectAsStateWithLifecycle()
    val queue by player.queue.collectAsStateWithLifecycle()
    val current = queue.currentItem
    val live = rememberLiveRoomView(graph)
    val ranking = live?.takeUnless { it.isStation }

    // Everything under the video scrolls as one list; once the meta/seek/transport block (item 0)
    // scrolls away, those controls re-appear overlaid on the video and the queue header pins.
    val listState = rememberLazyListState()
    val controlsOnVideo by remember {
        derivedStateOf { inlineControlsOffscreen(listState) }
    }
    // Do not onDispose armed=false here: Compose disposes Portrait after Landscape
    // has set armed=true, which left clicks ignored (poke requires armed).
    LaunchedEffect(listState) {
        snapshotFlow { inlineControlsOffscreen(listState) || inlineControlsClipped(listState) }.collect { off ->
            val becameArmed = off && !VideoOverlayNative.armed
            VideoOverlayNative.armed = off
            // Only when item 0 first leaves the viewport — not on later queue scrolls.
            if (becameArmed) VideoOverlayNative.show()
        }
    }
    // Queue rows sit after the controls item and the sticky header in this list.
    val dragState = rememberReorderDragState(listState, indexOffset = 2) { from, to -> player.move(from, to) }
    val locateCurrent = rememberLocateCurrent(listState, queue.currentIndex, indexOffset = 2)
    // Opens on item 0 (video, title, seek bar, transport): the queue shares this list, so jumping to the
    // playing row would scroll the controls away.

    Column(
        Modifier.fillMaxSize()
            .windowInsetsPadding(WindowInsets.navigationBars)
            .then(if (desktopLayoutHole) Modifier.background(Color.Transparent) else Modifier),
    ) {
        PlayerTopBar(coordinator, onClose)

        // Video surface — the shell's shared container; each engine shows/hides its own picture.
        // Black: HW overlay letterbox is transparent, so this fill is the bars.
        Box(
            Modifier.fillMaxWidth()
                .then(if (videoHeight != null) Modifier.height(videoHeight) else Modifier.aspectRatio(16f / 9f))
                .then(if (desktopLayoutHole) Modifier else Modifier.background(Color.Black)),
        ) {
            PlayerSurfaceHole(
                player,
                graph.playerSurface,
                current?.displayThumbnailUrl,
                Modifier.fillMaxSize(),
                settings = graph.settings,
            )
            VideoOverlayHost(Modifier.fillMaxSize()) {
                // Stay composed: remounting after scroll-up missed the next scroll-down
                // (chrome window kept a stale content lambda).
                BufferingIndicator(status)
                AutoHidingOverlay {
                    VideoOverlayControls(
                        coordinator, status, { progress }, current,
                        onToggleFullscreen = onFullscreen,
                    )
                }
                status.error?.let { PlaybackFailure(graph, it, VideoOverlayNative.showing) }
                val overlayOn = VideoOverlayNative.showing
                PlayerCaptionOverlay(graph, player, overlayVisible = overlayOn)
                live?.let { LiveListeners(it, Modifier.align(Alignment.TopEnd)) }
                if (!overlayOn) {
                    Row(
                        Modifier.align(Alignment.BottomEnd).padding(end = 6.dp, bottom = 4.dp),
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        CaptionToggle(player, graph.settings, offTint = Color(0xFFDCDCDC))
                        if (LocalPlayingOn.current == null) {
                            ActionIcon(
                                Icons.Default.Fullscreen,
                                stringResource(Res.string.cd_fullscreen),
                                tint = Color(0xFFDCDCDC),
                                onClick = onFullscreen,
                            )
                        }
                    }
                }
            }
        }

        val queueMoreFocus = remember { LoadMoreFocus() }
        QueueMoreSettle(queueMoreFocus, queue)
        val rankingFocus = rememberFocusReleasedOffScreen(listState)
        Box(Modifier.weight(1f)) {
            LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxSize().background(DesignColors.Surface)
                    .then(if (ranking != null) Modifier.liveLeaderCard(listState, ranking) else Modifier).itemList(),
                overscrollEffect = null,
            ) {
                item {
                    Column(Modifier.fillMaxWidth()) {
                        Column(
                            Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 4.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            Text(
                                current?.displayTitle.orEmpty(),
                                style = TextStyle(fontSize = 18.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                textAlign = TextAlign.Center,
                            )
                            ArtistLine(
                                current,
                                status,
                                TextStyle(fontSize = 13.sp, color = DesignColors.InkSecondary),
                                Modifier.padding(top = 5.dp),
                            )
                        }
                        SeekBar(coordinator.transport, progress)
                        TransportRow(coordinator, status.showsPause())
                    }
                }
                stickyHeader(key = QUEUE_HEADER_KEY) {
                    // Pinned (= item 0 scrolled away, the same condition that overlays the controls):
                    // the header lifts off the scrolling queue with a shadow and an elevated fill.
                    val pinned = controlsOnVideo
                    val headerShadow by animateDpAsState(if (pinned) 4.dp else 0.dp)
                    val headerColor by animateColorAsState(
                        if (pinned) DesignColors.SurfaceElevated else DesignColors.Surface,
                    )
                    Column(
                        Modifier.fillMaxWidth().then(
                            if (pinned) Modifier.shadow(headerShadow).background(headerColor)
                            else Modifier,
                        ),
                    ) {
                        QueueHeader(coordinator, queue.currentIndex, queue.displayTotal, queue.shuffle, queue.loopMode, locateCurrent, ranking)
                        HorizontalDivider(color = DesignColors.Divider)
                    }
                }
                if (ranking != null) {
                    liveRankingItems(ranking, rankingFocus)
                } else {
                    itemsIndexed(queue.items) { index, item ->
                        val current = index == queue.currentIndex
                        StationQueueHeading(queue, index)
                        QueueRow(coordinator, index, item, current = current, dragState, modifier = queueMoreFocus.item(index))
                    }
                    queue.more?.let { more -> item { QueueMoreRow(player, more, queue.items.size, queueMoreFocus) } }
                }
            }
            ranking?.let { LiveRoomDialogs(it) }
        }
    }
}

private const val QUEUE_HEADER_KEY = "queue-header"

/** "• 1,204 listening" over the video while the player follows a ymix room. */
@Composable
private fun LiveListeners(live: LiveRoomView, modifier: Modifier) {
    val listeners = live.listeners ?: return
    ListeningBadge(listeners, modifier.padding(DesignSpacing.Space8))
}

/** Landscape split (mockup `.ls`): video left with overlaid controls; the queue pane on the right,
 *  [queuePaneWidth] wide. */
@Composable
private fun LandscapeNowPlaying(
    graph: AppGraph,
    coordinator: PlaybackCoordinator,
    onClose: () -> Unit,
    fullscreen: Boolean,
    onToggleFullscreen: () -> Unit,
    onHideQueue: () -> Unit,
) {
    val player = coordinator.player
    val status by player.status.collectAsStateWithLifecycle()
    val progress by player.progress.collectAsStateWithLifecycle()
    val queue by player.queue.collectAsStateWithLifecycle()
    val current = queue.currentItem
    val live = rememberLiveRoomView(graph)
    SideEffect { VideoOverlayNative.armed = true }
    LaunchedEffect(Unit) { VideoOverlayNative.show() }

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val paneWidth = queuePaneWidth(maxWidth)
        val largeRows = paneWidth >= QueueLargeRowsFrom
        Row(Modifier.fillMaxSize()) {
            Box(Modifier.weight(1f).fillMaxHeight()) {
                PlayerSurfaceHole(
                    player,
                    graph.playerSurface,
                    current?.displayThumbnailUrl,
                    Modifier.fillMaxSize(),
                    settings = graph.settings,
                )
                VideoOverlayHost(
                    Modifier.fillMaxSize()
                        .windowInsetsPadding(WindowInsets.navigationBars),
                ) {
                    BufferingIndicator(status)
                    AutoHidingOverlay {
                        VideoOverlayControls(
                            coordinator, status, { progress }, current,
                            onToggleFullscreen = onToggleFullscreen,
                            fullscreen = fullscreen,
                            onHideQueue = onHideQueue,
                        )
                    }
                    status.error?.let { PlaybackFailure(graph, it, VideoOverlayNative.showing) }
                    PlayerCaptionOverlay(graph, player, VideoOverlayNative.showing)
                    live?.let { LiveListeners(it, Modifier.align(Alignment.TopEnd)) }
                }
            }
            VerticalDivider(color = DesignColors.Divider)
            Column(
                Modifier.width(paneWidth).fillMaxHeight()
                    .windowInsetsPadding(WindowInsets.navigationBars)
                    .background(DesignColors.Surface).clipToBounds(),
            ) {
                live?.takeUnless { it.isStation }?.let { room ->
                    PlayerTopBar(coordinator, onClose)
                    LiveRankingPane(coordinator, queue.shuffle, queue.loopMode, room)
                    return@Column
                }
                val queueListState = rememberLazyListState()
                val locateCurrent = rememberLocateCurrent(queueListState, queue.currentIndex, indexOffset = 0)
                // Rows scrolled under it: the pane's top lifts off them with a shadow and an elevated fill, as portrait's header.
                val scrolled by remember { derivedStateOf { queueListState.canScrollBackward } }
                val topShadow by animateDpAsState(if (scrolled) 4.dp else 0.dp)
                val topColor by animateColorAsState(if (scrolled) DesignColors.SurfaceElevated else DesignColors.Surface)
                Column(Modifier.zIndex(1f).shadow(topShadow).background(topColor)) {
                    PlayerTopBar(coordinator, onClose, fill = topColor)
                    QueueHeader(coordinator, queue.currentIndex, queue.displayTotal, queue.shuffle, queue.loopMode, locateCurrent)
                    HorizontalDivider(color = DesignColors.Divider)
                }
                val dragState = rememberReorderDragState(queueListState, indexOffset = 0) { from, to -> player.move(from, to) }
                FollowCurrentQueueItem(queueListState, queue.currentIndex, song = if (LocalLiveFollowing.current) queue.currentItem else queue.currentIndex)
                // Keyboard entry lands on the playing row, as in portrait.
                val currentRowFocus = remember { FocusRequester() }
                if (!platformUsesTouch) {
                    LaunchedEffect(Unit) {
                        if (queue.currentIndex >= 0) currentRowFocus.focusListItem(queueListState, queue.currentIndex)
                    }
                }
                val queueMoreFocus = remember { LoadMoreFocus() }
                QueueMoreSettle(queueMoreFocus, queue)
                LazyColumn(state = queueListState, modifier = Modifier.weight(1f).listKeyboardNavigation(items = true)) {
                    itemsIndexed(queue.items) { index, item ->
                        val current = index == queue.currentIndex
                        StationQueueHeading(queue, index)
                        QueueRow(coordinator, index, item, current = current, dragState, large = largeRows,
                            focusRequester = if (current) currentRowFocus else null, modifier = queueMoreFocus.item(index))
                    }
                    queue.more?.let { more -> item { QueueMoreRow(player, more, queue.items.size, queueMoreFocus) } }
                }
            }
        }
    }
}

/** The landscape pane's ranking while the player follows a voting room, under a header whose repeat and shuffle are off. */
@Composable
private fun ColumnScope.LiveRankingPane(coordinator: PlaybackCoordinator, shuffle: Boolean, loopMode: LoopMode, live: LiveRoomView) {
    QueueHeader(coordinator, -1, 0, shuffle, loopMode, onLocateCurrent = null, live = live)
    HorizontalDivider(color = DesignColors.Divider)
    val list = rememberLazyListState()
    val focused = rememberFocusReleasedOffScreen(list)
    Box(Modifier.weight(1f).fillMaxWidth()) {
        LazyColumn(Modifier.fillMaxSize().liveLeaderCard(list, live), state = list) { liveRankingItems(live, focused) }
    }
    LiveRoomDialogs(live)
}

/** Scrolls list item [index] (the one carrying this requester) into view and focuses it once it is composed. */
private suspend fun FocusRequester.focusListItem(listState: LazyListState, index: Int) {
    listState.scrollToItem(index)
    snapshotFlow { listState.layoutInfo.visibleItemsInfo.any { it.index == index } }.first { it }
    requestFocus()
}

/**
 * Brings the playing row back into view when the song changes: only if it left the view or sits more
 * than 3 rows below the middle, and never within 5s of the user scrolling the list themselves; it
 * lands around the middle. List indices must equal queue indices. [song] is what changes with the song:
 * a station's list turns over under a song that plays on.
 */
@Composable
internal fun FollowCurrentQueueItem(listState: LazyListState, currentIndex: Int, song: Any? = currentIndex) {
    var lastUserScroll by remember { mutableStateOf<TimeSource.Monotonic.ValueTimeMark?>(null) }
    var following by remember { mutableStateOf(false) }
    LaunchedEffect(listState) {
        snapshotFlow { listState.isScrollInProgress }.collect { scrolling ->
            if (scrolling && !following) lastUserScroll = TimeSource.Monotonic.markNow()
        }
    }
    var previous by remember { mutableIntStateOf(-1) }
    val index by rememberUpdatedState(currentIndex)
    LaunchedEffect(song) {
        val currentIndex = index
        val before = previous
        previous = currentIndex
        if (currentIndex < 0 || before < 0) return@LaunchedEffect
        if ((lastUserScroll?.elapsedNow() ?: Duration.INFINITE) < 5.seconds) return@LaunchedEffect
        val visible = listState.layoutInfo.visibleItemsInfo
        if (visible.isEmpty()) return@LaunchedEffect
        val first = visible.first().index
        val last = visible.last().index
        if (currentIndex >= last || currentIndex < first || currentIndex >= (first + last) / 2 + 3) {
            following = true
            try {
                listState.animateScrollToItem(maxOf(currentIndex - (last - first) / 2, 0))
            } finally {
                following = false
            }
        }
    }
}

/**
 * Scrolls the playing row (list index [indexOffset] + [currentIndex]) to the middle of [listState];
 * null while any part of that row is on screen.
 */
@Composable
private fun rememberLocateCurrent(listState: LazyListState, currentIndex: Int, indexOffset: Int): (() -> Unit)? {
    val target = indexOffset + currentIndex
    val onScreen by remember(listState, target) {
        derivedStateOf { currentIndex < 0 || listState.layoutInfo.visibleItemsInfo.any { it.index == target } }
    }
    val scope = rememberCoroutineScope()
    if (onScreen) return null
    return {
        scope.launch {
            val rows = listState.layoutInfo.visibleItemsInfo.size
            listState.animateScrollToItem(maxOf(target - rows / 2, 0))
        }
    }
}

private val QueuePaneMinWidth = 320.dp

/** The landscape queue pane: 30% of the window, kept between 320dp (phones) and 480dp (desktops). */
private fun queuePaneWidth(windowWidth: Dp): Dp = (windowWidth * 0.3f).coerceIn(QueuePaneMinWidth, 480.dp)

/** Below this the queue pane would out-size the video, as on a phone's split-screen half, so video and
 *  queue stack. A full-screen 360×640dp phone in landscape still fits side by side. */
private val SideBySideMinWidth = QueuePaneMinWidth * 2

/** Most of a wider-than-tall window's height the stacked video may take, so the list below stays usable. */
private const val WideStackedVideoShare = 0.6f

/** Pane width from which queue rows take the larger thumb and text. */
private val QueueLargeRowsFrom = 380.dp

/**
 * Hosts video-overlay [content] with player-style auto-hide: it fades out after a few seconds of
 * playback, and a tap/click on the video toggles it. Dragging the seek bar or keyboard focus inside
 * holds it visible. While paused nothing auto-hides.
 */
@Composable
private fun BoxScope.AutoHidingOverlay(
    content: @Composable BoxScope.() -> Unit,
) {
    val armed = VideoOverlayNative.armed
    val visible = VideoOverlayNative.visible
    val show = armed && visible
    if (armed) {
        Box(
            Modifier
                .matchParentSize()
                .pointerInput(Unit) {
                    detectTapGestures { VideoOverlayNative.poke() }
                },
        )
    }
    // Focus inside does not hold the controls: every key restarts the hide timer, and once they hide the
    // FocusCatcher keeps focus in Now Playing until the next key brings them back.
    if (show) {
        Box(Modifier.fillMaxSize(), content = content)
    }
}

private const val OVERLAY_HIDE_DELAY_MS = 3_000L

private fun PlaybackStatus.isBufferingOrLoading(): Boolean = when (val s = state) {
    is PlaybackState.Prepared -> s.buffering
    is PlaybackState.Uninitialized -> s.isInitializing
    PlaybackState.Idle -> playWhenReady
    is PlaybackState.Error -> false
}

/** Stays on the video while overlay chrome auto-hides; transport play/pause stays tappable. */
@Composable
private fun BoxScope.BufferingIndicator(
    status: PlaybackStatus,
    size: Dp = 72.dp,
    strokeWidth: Dp = 3.dp,
) {
    if (!status.isBufferingOrLoading()) return
    CircularProgressIndicator(
        Modifier.align(Alignment.Center).size(size),
        color = Color.White,
        strokeWidth = strokeWidth,
    )
}

/**
 * The controls drawn over the video: landscape beside the queue, portrait once the inline controls scroll away or
 * can't fit. [onHideQueue] adds the queue toggle, shown on.
 */
@Composable
private fun BoxScope.VideoOverlayControls(
    coordinator: PlaybackCoordinator,
    status: PlaybackStatus,
    progress: () -> Progress,
    current: PlayableItem?,
    onToggleFullscreen: () -> Unit,
    fullscreen: Boolean = false,
    onHideQueue: (() -> Unit)? = null,
) {
    val player = coordinator.player
    val scale = LocalVideoOverlayScale.current
    val iconSize = 24.dp * scale
    val hitSize = 40.dp * scale
    VideoOverlayChrome(coordinator, status, current, isFullscreen = fullscreen)

    var scrubMs by remember { mutableStateOf<Long?>(null) }
    Column(
        Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(start = 11.dp * scale, end = 11.dp * scale, bottom = 8.dp * scale),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            OverlayTimeLabel(player, progress, { scrubMs })
            Box(Modifier.weight(1f))
            CaptionToggle(player, coordinator.graph.settings, offTint = OverlayInk, iconSize = iconSize, hitSize = hitSize)
            if (onHideQueue != null) QueueToggle(shown = true, iconSize, hitSize, onHideQueue)
            FullscreenToggle(fullscreen, iconSize, hitSize, onToggleFullscreen)
        }
        OverlaySeekSlider(coordinator.transport, progress, onScrubMs = { scrubMs = it })
    }
}

/**
 * The video-only controls: the shared chrome over three bottom rows — time with the picture controls, the
 * full-width seek bar, then the player actions, scrolling sideways when a narrow screen can't fit them.
 * [onStripHeight] reports how far the rows reach up from the bottom edge, for captions and errors.
 */
@Composable
private fun BoxScope.VideoOnlyControls(
    coordinator: PlaybackCoordinator,
    status: PlaybackStatus,
    progress: () -> Progress,
    current: PlayableItem?,
    sponsorBlock: SponsorBlockState,
    fullscreen: Boolean,
    fillScreen: Boolean,
    onToggleFill: () -> Unit,
    rotation: VideoRotation,
    onSelectRotation: ((VideoRotation) -> Unit)?,
    onToggleFullscreen: () -> Unit,
    onShowQueue: (() -> Unit)?,
    onClose: (() -> Unit)?,
    onStripHeight: (Dp) -> Unit,
) {
    val player = coordinator.player
    val scale = LocalVideoOverlayScale.current
    val iconSize = 24.dp * scale
    val hitSize = 40.dp * scale
    val density = LocalDensity.current
    VideoOverlayChrome(coordinator, status, current, isFullscreen = fullscreen, onClose = onClose)

    var scrubMs by remember { mutableStateOf<Long?>(null) }
    Column(
        Modifier.align(Alignment.BottomCenter)
            .fillMaxWidth()
            .onSizeChanged { onStripHeight(with(density) { it.height.toDp() }) }
            .fullscreenSidePadding()
            .padding(start = DesignSpacing.Space8 * scale, end = DesignSpacing.Space8 * scale, bottom = DesignSpacing.Space8),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            OverlayTimeLabel(player, progress, { scrubMs }, Modifier.weight(1f).padding(start = DesignSpacing.Space8 * scale))
            qualityChoices(player)?.let { choices ->
                QualityChip(
                    choices.label,
                    choices.options,
                    choices.selectedId,
                    ink = OverlayInk,
                    outline = OverlayInk.copy(alpha = 0.6f),
                    scale = scale,
                ) { player.selectVideoQuality(it) }
                Spacer(Modifier.width(DesignSpacing.Space4 * scale))
            }
            CaptionToggle(player, coordinator.graph.settings, offTint = OverlayInk, iconSize = iconSize, hitSize = hitSize)
            if (onSelectRotation != null) RotationMenuButton(rotation, onSelectRotation, iconSize, hitSize)
            if (onShowQueue != null) QueueToggle(shown = false, iconSize, hitSize, onShowQueue)
            if (!showsAudioOnly(player)) {
                ActionIcon(
                    if (fillScreen) Icons.Default.FitScreen else Icons.Default.CropFree,
                    stringResource(if (fillScreen) Res.string.cd_fit_video else Res.string.cd_fill_video),
                    iconSize = iconSize,
                    hitSize = hitSize,
                    tint = OverlayInk,
                    onClick = onToggleFill,
                )
            }
            FullscreenToggle(fullscreen, iconSize, hitSize, onToggleFullscreen)
        }
        OverlaySeekSlider(
            coordinator.transport,
            progress,
            onScrubMs = { scrubMs = it },
            modifier = Modifier.padding(horizontal = DesignSpacing.Space8 * scale),
        )
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            VideoDetailsAction(coordinator, current, OverlayInk, iconSize, hitSize)
            SpeedAction(player, OverlayInk, iconSize, hitSize, scale)
            EqualizerAction(coordinator, OverlayInk, iconSize, hitSize)
            SponsorBlockToggle(coordinator, sponsorBlock, offTint = OverlayInk, iconSize = iconSize, hitSize = hitSize)
            DownloadAction(coordinator, tint = OverlayInk, iconSize = iconSize, hitSize = hitSize)
            PlayerSleepTimerButton(coordinator, offTint = OverlayInk, iconSize = iconSize, hitSize = hitSize)
            ShareAction(current, OverlayInk, iconSize, hitSize)
        }
    }
}

/** Scrim, title and artist, and the transport: what every video overlay layout shares. [onClose] puts a close
 *  button before the title, for a layout without the top bar. */
@Composable
private fun BoxScope.VideoOverlayChrome(
    coordinator: PlaybackCoordinator,
    status: PlaybackStatus,
    current: PlayableItem?,
    isFullscreen: Boolean,
    onClose: (() -> Unit)? = null,
) {
    val scale = LocalVideoOverlayScale.current
    Box(Modifier.matchParentSize().background(Color.Black.copy(alpha = 0.24f)))

    Row(
        Modifier.align(Alignment.TopStart)
            .then(if (isFullscreen) Modifier.keepBelowStatusBar() else Modifier)
            .padding(start = if (onClose != null) 4.dp * scale else 16.dp * scale, end = 16.dp * scale, top = 11.dp * scale),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (onClose != null) {
            ActionIcon(
                Icons.Default.KeyboardArrowDown,
                stringResource(Res.string.cd_close),
                iconSize = 24.dp * scale,
                hitSize = 40.dp * scale,
                tint = Color.White,
                onClick = onClose,
            )
        }
        Column {
            Text(
                current?.displayTitle.orEmpty(),
                style = TextStyle(fontSize = 13.5.sp * scale, fontWeight = FontWeight.Bold, color = Color.White),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            ArtistLine(
                current,
                status,
                TextStyle(fontSize = 11.sp * scale, color = Color(0xFFDADADA)),
                Modifier.padding(top = 3.dp * scale),
            )
        }
    }

    Box(Modifier.align(Alignment.Center)) {
        TransportRow(
            coordinator,
            status.showsPause(),
            iconTint = Color.White,
            playBackground = Color.Black.copy(alpha = 0.42f),
            playForeground = Color.White,
            playSize = 58.dp * scale,
            scale = scale,
        )
    }
}

@Composable
private fun QueueToggle(shown: Boolean, iconSize: Dp, hitSize: Dp, onClick: () -> Unit) {
    ActionIcon(
        Icons.AutoMirrored.Outlined.QueueMusic,
        stringResource(if (shown) Res.string.cd_hide_queue else Res.string.cd_show_queue),
        iconSize = iconSize,
        hitSize = hitSize,
        tint = if (shown) DesignColors.Accent else OverlayInk,
        onClick = onClick,
    )
}

@Composable
private fun FullscreenToggle(fullscreen: Boolean, iconSize: Dp, hitSize: Dp, onClick: () -> Unit) {
    if (!fullscreen && LocalPlayingOn.current != null) return
    ActionIcon(
        if (fullscreen) Icons.Default.FullscreenExit else Icons.Default.Fullscreen,
        stringResource(if (fullscreen) Res.string.cd_exit_fullscreen else Res.string.cd_fullscreen),
        iconSize = iconSize,
        hitSize = hitSize,
        tint = OverlayInk,
        onClick = onClick,
    )
}

/** Opens a menu holding the video in landscape or portrait, or letting it rotate freely; its glyph shows the mode. */
@Composable
private fun RotationMenuButton(rotation: VideoRotation, onSelect: (VideoRotation) -> Unit, iconSize: Dp, hitSize: Dp) {
    var menuOpen by remember { mutableStateOf(false) }
    HoldVideoOverlay(menuOpen)
    Box {
        ActionIcon(
            rotation.icon,
            "${stringResource(Res.string.cd_screen_rotation)}, ${stringResource(rotation.label)}",
            iconSize = iconSize,
            hitSize = hitSize,
            tint = OverlayInk,
            onClick = { menuOpen = true },
        )
        DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
            listOf(VideoRotation.Landscape, VideoRotation.Portrait, VideoRotation.Free).forEach { option ->
                val selected = option == rotation
                DropdownMenuItem(
                    text = {
                        Text(
                            stringResource(option.label),
                            color = if (selected) DesignColors.Accent else DesignColors.Ink,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                        )
                    },
                    leadingIcon = { Icon(option.icon, contentDescription = null, Modifier.size(20.dp), tint = DesignColors.InkMuted) },
                    trailingIcon = selectedCheck(selected),
                    onClick = {
                        onSelect(option)
                        menuOpen = false
                    },
                    modifier = Modifier.menuChoice(selected),
                )
            }
        }
    }
}

private val VideoRotation.icon: ImageVector
    get() = when (this) {
        VideoRotation.Free -> Icons.Default.ScreenRotation
        VideoRotation.Landscape -> Icons.Default.StayCurrentLandscape
        VideoRotation.Portrait -> Icons.Default.StayCurrentPortrait
    }

private val VideoRotation.label: StringResource
    get() = when (this) {
        VideoRotation.Free -> Res.string.rotation_free
        VideoRotation.Landscape -> Res.string.rotation_lock_landscape
        VideoRotation.Portrait -> Res.string.rotation_lock_portrait
    }

/** Glyphs and labels over the video. */
private val OverlayInk = Color(0xFFEEEEEE)

/** "position / duration" over the video; [scrubMs] stands in for the position while the seek bar is dragged. Both are
 *  read here, the leaf: they change several times a second. */
@Composable
private fun OverlayTimeLabel(
    player: io.ymusic.player.Player,
    progress: () -> Progress,
    scrubMs: () -> Long?,
    modifier: Modifier = Modifier,
) {
    val scale = LocalVideoOverlayScale.current
    val current = progress()
    val labelProgress = (scrubMs()?.let { current.copy(positionMs = it) } ?: current).liveShown()
    val overlayStyle = TextStyle(fontSize = 10.sp * scale, fontWeight = FontWeight.Bold, color = OverlayInk)
    Row(
        modifier,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        labelProgress.progressLabel?.let {
            Text(it, style = overlayStyle, maxLines = 1, modifier = Modifier.a11ySilent())
            Text(" / ", style = overlayStyle, maxLines = 1, modifier = Modifier.a11ySilent())
        }
        DurationLabel(player, current, overlayStyle)
    }
}

@Composable
private fun OverlaySeekSlider(
    transport: PlayerTransport,
    progress: () -> Progress,
    onScrubMs: (Long?) -> Unit,
    modifier: Modifier = Modifier,
) {
    SeekSlider(
        transport,
        progress(),
        trackColor = Color.White.copy(alpha = 0.32f),
        bufferedColor = Color.White.copy(alpha = 0.55f),
        onScrubMs = onScrubMs,
        modifier = modifier.then(LocalOverlaySeekFocus.current?.let { Modifier.focusRequester(it) } ?: Modifier),
    )
}

/** Height of the inline video controls' bottom strip at 1× overlay scale; captions and errors stay above it while it shows.
 *  Full screen measures its own taller strip instead. */
private val VideoControlsStrip = 72.dp

/** How much the video overlay chrome scales: 1× up to a 400dp short side, growing with the video area to 1.3×. */
private val LocalVideoOverlayScale = compositionLocalOf { 1f }

/** The box over the video picture: sets [LocalVideoOverlayScale] from its own size for the overlay, captions and errors. */
@Composable
private fun VideoOverlayHost(modifier: Modifier, content: @Composable BoxScope.() -> Unit) {
    BoxWithConstraints(modifier) {
        val scale = (minOf(maxWidth, maxHeight) / 400.dp).coerceIn(1f, 1.3f)
        CompositionLocalProvider(LocalVideoOverlayScale provides scale) { content() }
    }
}

/**
 * Captions centered on the picture (the video's contain-fit rect, as [VideoHole] lays it out): in the bar
 * below it when that bar fits two rows clear of the controls strip, otherwise over the picture's bottom.
 */
@Composable
private fun BoxScope.PlayerCaptionOverlay(
    graph: AppGraph,
    player: io.ymusic.player.Player,
    overlayVisible: Boolean,
    fill: Boolean = false,
    controlsStrip: Dp? = null,
) {
    val lines by player.captionLines.collectAsStateWithLifecycle()
    if (lines.isEmpty()) return
    val status by player.status.collectAsStateWithLifecycle()
    val audioOnly = showsAudioOnly(player)
    val strip = controlsStrip ?: (VideoControlsStrip * LocalVideoOverlayScale.current)
    val controlsInset by animateDpAsState(if (overlayVisible) strip else 12.dp)
    val look = rememberCaptionLook(graph)
    val twoRows = captionTwoRowHeight(look.scale)
    BoxWithConstraints(Modifier.matchParentSize()) {
        val ratio = status.videoSize?.aspectRatio?.takeIf { it > 0f } ?: (16f / 9f)
        val pictureWidth: Dp
        val pictureHeight: Dp
        if (fill || audioOnly || maxWidth / maxHeight <= ratio) {
            pictureWidth = maxWidth
            pictureHeight = if (fill || audioOnly) maxHeight else maxWidth / ratio
        } else {
            pictureWidth = maxHeight * ratio
            pictureHeight = maxHeight
        }
        val bar = (maxHeight - pictureHeight) / 2
        if (bar >= twoRows + strip + DesignSpacing.Space8) {
            CaptionOverlay(
                lines,
                look,
                Modifier.align(Alignment.TopCenter)
                    .padding(top = bar + pictureHeight + DesignSpacing.Space8)
                    .width(pictureWidth),
            )
        } else {
            CaptionOverlay(
                lines,
                look,
                Modifier.align(Alignment.BottomCenter)
                    .padding(bottom = maxOf(bar + 12.dp, controlsInset))
                    .width(pictureWidth),
            )
        }
    }
}

/**
 * The video CC control: hidden when the source has no caption tracks. Tapping opens a menu of
 * Off + every available language (checkmark on the active one); the glyph is accent-filled while
 * captions are on. Picking a language turns captions on and selects it; Off hides them.
 */
@Composable
private fun CaptionToggle(
    player: io.ymusic.player.Player,
    settings: SettingsStore,
    offTint: Color,
    iconSize: Dp = 24.dp,
    hitSize: Dp = 40.dp,
) {
    val captions by player.captions.collectAsStateWithLifecycle()
    val config by player.config.collectAsStateWithLifecycle()
    val recentLanguages = rememberRecentCaptionLanguages(settings)
    val scope = rememberCoroutineScope()
    if (captions.tracks.isEmpty() || LocalPlayingOn.current != null) return
    var open by remember { mutableStateOf(false) }
    var translateOpen by remember { mutableStateOf(false) }
    HoldVideoOverlay(open || translateOpen)
    val (translations, tracks) = captions.tracks.partition { it.kind == AUTO_TRANSLATE_KIND }
    fun isOn(track: io.ymusic.player.CaptionTrack) = config.captionVisible &&
        (track.id == captions.selectedLanguage || track.languageCode == captions.selectedLanguage)
    fun pick(track: io.ymusic.player.CaptionTrack) {
        player.selectCaption(track.id)
        player.setCaptionVisible(true)
        open = false
        translateOpen = false
        scope.launch { settings.recordRecentCaptionLanguage(track.languageCode) }
    }
    val onTrack = tracks.firstOrNull { isOn(it) } ?: translations.firstOrNull { isOn(it) }
    val captionState = onTrack?.displayName ?: stringResource(Res.string.captions_off)
    Box {
        ActionIcon(
            if (config.captionVisible) Icons.Default.ClosedCaption else Icons.Outlined.ClosedCaptionOff,
            "${stringResource(Res.string.cd_captions)}, $captionState",
            iconSize = iconSize,
            hitSize = hitSize,
            tint = if (config.captionVisible) DesignColors.Accent else offTint,
            onClick = { open = true },
        )
        if (open) {
            DropdownMenu(expanded = true, onDismissRequest = { open = false }) {
                val off = !config.captionVisible
                DropdownMenuItem(
                    text = { Text(stringResource(Res.string.captions_off)) },
                    onClick = { player.setCaptionVisible(false); open = false },
                    modifier = Modifier.menuChoice(off),
                    trailingIcon = selectedCheck(off),
                )
                tracks.forEach { track ->
                    DropdownMenuItem(
                        text = { Text(track.displayName) },
                        onClick = { pick(track) },
                        modifier = Modifier.menuChoice(isOn(track)),
                        trailingIcon = selectedCheck(isOn(track)),
                    )
                }
                if (translations.isNotEmpty()) {
                    val label = stringResource(Res.string.captions_auto_translate)
                    val current = translations.firstOrNull { isOn(it) }
                    DropdownMenuItem(
                        text = { Text(if (current != null) "$label · ${current.displayName}" else "$label ›") },
                        onClick = {
                            open = false
                            translateOpen = true
                        },
                        modifier = Modifier.menuChoice(current != null),
                        trailingIcon = selectedCheck(current != null),
                    )
                }
            }
        }
        // ~150 languages: a lazy list, so opening it does not compose every row.
        if (translateOpen) {
            DropdownMenu(expanded = true, onDismissRequest = { translateOpen = false }) {
                val recent = translations.inRecentCaptionLanguages(recentLanguages) { it.languageCode }
                LazyColumn(Modifier.size(width = 240.dp, height = 360.dp)) {
                    if (recent.isNotEmpty()) {
                        items(recent, key = { "recent-${it.id}" }) { track ->
                            DropdownMenuItem(
                                text = { Text(track.displayName) },
                                onClick = { pick(track) },
                                modifier = Modifier.menuChoice(isOn(track)),
                                trailingIcon = selectedCheck(isOn(track)),
                            )
                        }
                        item(key = "recent-divider") { MoreMenuDivider() }
                    }
                    items(translations, key = { it.id }) { track ->
                        DropdownMenuItem(
                            text = { Text(track.displayName) },
                            onClick = { pick(track) },
                            modifier = Modifier.menuChoice(isOn(track)),
                            trailingIcon = selectedCheck(isOn(track)),
                        )
                    }
                }
            }
        }
    }
}

/** Engine track kind for YouTube auto-translate languages (clones of a source track, one per language). */
private const val AUTO_TRANSLATE_KIND = "asrt"

/** A playback failure for the user: a known category, the text the source gave for it (YouTube's own words
 *  for a playability verdict), else our message for the verdict, else "Playback failed (code)". */
internal fun playerErrorText(error: io.ymusic.player.PlayerError): UiText = when {
    error.code == CAPTCHA_CODE -> UiText.Resource(Res.string.error_captcha)
    error.code == "network" -> UiText.Resource(Res.string.error_network)
    error.code == SUPERVISED_ACCOUNT_CODE -> UiText.Resource(Res.string.error_supervised_account)
    error.code == io.ymusic.player.PlayerError.FILE_MISSING -> UiText.Resource(Res.string.playback_file_missing)
    error.code == io.ymusic.player.PlayerError.FOLDER_ACCESS_LOST -> UiText.Resource(Res.string.playback_folder_access_lost)
    error.code == io.ymusic.player.PlayerError.PLAYBACK_UNAVAILABLE -> UiText.Resource(Res.string.media_engine_unavailable)
    error.code == io.ymusic.player.PlayerError.VIDEO_DECODER_FAILED -> UiText.Resource(Res.string.playback_video_unsupported)
    error.code == io.ymusic.player.PlayerError.PO_TOKEN_REJECTED -> UiText.Resource(Res.string.playback_botguard_failed)
    else -> error.userMessage?.let(UiText::Plain) ?: when (error.playability()) {
        Playability.SignInRequired -> UiText.Resource(Res.string.playback_sign_in_required)
        Playability.Unavailable -> UiText.Resource(Res.string.playback_unavailable)
        Playability.RetryLater -> UiText.Resource(Res.string.playback_retry_later)
        null -> UiText.Resource(Res.string.playback_failed, error.code)
    }
}

/** [playerErrorText] resolved off composition, for surfaces outside the app UI (Android Auto). */
suspend fun playerErrorMessage(error: io.ymusic.player.PlayerError): String = playerErrorText(error).load()

/** [error] over the picture: a followed station's live song that can't play here says so across it, any other in [PlaybackErrorText]. */
@Composable
private fun BoxScope.PlaybackFailure(graph: AppGraph, error: io.ymusic.player.PlayerError, overlayVisible: Boolean, controlsStrip: Dp? = null) {
    val cantPlay = LocalLiveCantPlay.current?.takeIf { LocalLiveSync.current == null }
    if (cantPlay != null) CantPlayOverlay(cantPlay) else PlaybackErrorText(graph, error, overlayVisible, controlsStrip)
}

/**
 * The playback error on a dark panel at the bottom of the picture, above the overlay chrome so its actions
 * stay tappable, and lifted over the controls strip while that shows: up to two lines of message (a playability verdict, captcha or decoder verdict, else
 * "Failed (code)"), then its actions as text.
 */
@Composable
private fun BoxScope.PlaybackErrorText(
    graph: AppGraph,
    error: io.ymusic.player.PlayerError,
    overlayVisible: Boolean,
    controlsStrip: Dp? = null,
) {
    val player = graph.player
    val strip = controlsStrip ?: (VideoControlsStrip * LocalVideoOverlayScale.current)
    val controlsInset by animateDpAsState(if (overlayVisible) strip else 44.dp)
    val captcha = error.code == CAPTCHA_CODE
    val signIn = error.playability() == Playability.SignInRequired
    val resolver = LocalCaptchaResolver.current
    val openLogin = LocalOpenLogin.current
    val scanController = LocalScanController.current
    val scanFolder = graph.scanLibraryFolder
    val actions = buildList<Pair<String, () -> Unit>> {
        if (signIn) add(stringResource(Res.string.signin_button) to openLogin)
        if (error.code == io.ymusic.player.PlayerError.FOLDER_ACCESS_LOST && scanController != null && scanFolder != null) {
            add(stringResource(Res.string.playback_add_folder_again) to { scanController.start(scanFolder) })
        }
        if (captcha && resolver != null) add(stringResource(resolver.label) to { resolver.resolve { player.play() } })
        // play() reloads the current item after a retryable error. A stream the device cannot decode
        // would fail again, so that retry plays audio only; picking a quality turns video back on.
        if (error.canRetry) {
            add(
                stringResource(Res.string.retry) to {
                    if (error.code == io.ymusic.player.PlayerError.VIDEO_DECODER_FAILED) player.setAudioOnly(true)
                    player.play()
                },
            )
        }
    }
    Column(
        Modifier.align(Alignment.BottomCenter)
            .padding(start = 16.dp, end = 16.dp, bottom = controlsInset)
            .clip(RoundedCornerShape(8.dp))
            .background(Color.Black.copy(alpha = 0.8f))
            .padding(horizontal = 14.dp, vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            playerErrorText(error).resolve(),
            color = Color.White,
            fontSize = 13.sp,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        if (actions.isNotEmpty()) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                actions.forEachIndexed { index, (label, onClick) ->
                    if (index > 0) Text("·", color = Color.White.copy(alpha = 0.6f), fontSize = 13.sp)
                    Text(
                        label,
                        color = DesignColors.Accent,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier
                            .focusClip(RoundedCornerShape(6.dp))
                            .clickable(onClick = onClick)
                            .padding(horizontal = 8.dp, vertical = 4.dp),
                    )
                }
            }
        }
    }
}

/** chevron-down · [right:] download · sponsorblock · sleep timer · quality chip · ⋮ (reload + tracks). */
@Composable
private fun PlayerTopBar(coordinator: PlaybackCoordinator, onClose: () -> Unit, fill: Color = DesignColors.Surface) {
    val player = coordinator.player
    Row(
        // Paddings/gaps shave the ActionIcon hit-inset (8dp) so the glyphs keep the bar's metrics.
        Modifier.fillMaxWidth()
            .background(fill)
            .padding(horizontal = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ActionIcon(Icons.Default.KeyboardArrowDown, stringResource(Res.string.cd_close), onClick = onClose)
        Box(Modifier.weight(1f))
        DownloadAction(coordinator)
        SponsorBlockToggle(coordinator, rememberSponsorBlockState(coordinator))
        PlayerSleepTimerButton(coordinator)
        qualityChoices(player)?.let { choices ->
            QualityChip(choices.label, choices.options, choices.selectedId) { player.selectVideoQuality(it) }
        }
        PlayerMoreMenu(coordinator)
    }
}

/** Only for a downloadable item (a non-live YouTube video) where there is a download service. */
@Composable
private fun DownloadAction(
    coordinator: PlaybackCoordinator,
    tint: Color = DesignColors.InkMuted,
    iconSize: Dp = 24.dp,
    hitSize: Dp = 40.dp,
) {
    val queue by coordinator.player.queue.collectAsStateWithLifecycle()
    val downloadLauncher = LocalDownloadLauncher.current ?: return
    val downloadable = coordinator.downloadable(queue.currentItem) ?: return
    ActionIcon(
        Icons.Outlined.FileDownload,
        stringResource(Res.string.cd_download),
        iconSize = iconSize,
        hitSize = hitSize,
        tint = tint,
        onClick = { downloadLauncher.launch(downloadable) },
    )
}

/** The current video's SponsorBlock state, reloaded when the video, its whitelist or the setting changes. */
@Composable
private fun rememberSponsorBlockState(coordinator: PlaybackCoordinator): SponsorBlockState {
    val queue by coordinator.player.queue.collectAsStateWithLifecycle()
    val videoId = queue.currentItem?.videoId
    val sponsorBlock = coordinator.graph.sponsorBlock
    val sbChanges by sponsorBlock.changes.collectAsStateWithLifecycle()
    val sbEnabled by remember(coordinator.graph) {
        coordinator.graph.settings.flow(AppSettings.sponsorBlockEnabled)
    }.collectAsStateWithLifecycle()
    var sbState by remember { mutableStateOf(SponsorBlockState.Unavailable) }
    LaunchedEffect(videoId, sbChanges, sbEnabled) {
        sbState = videoId?.let { sponsorBlock.load(it).state } ?: SponsorBlockState.Unavailable
    }
    return sbState
}

/**
 * Skips the current video's sponsor segments while accent; hidden while the video has none, SponsorBlock is off or the
 * track is a room's play, which the room trims. A station song the listener picked is theirs to trim.
 */
@Composable
private fun SponsorBlockToggle(
    coordinator: PlaybackCoordinator,
    sbState: SponsorBlockState,
    offTint: Color = DesignColors.InkMuted,
    iconSize: Dp = 24.dp,
    hitSize: Dp = 40.dp,
) {
    val queue by coordinator.player.queue.collectAsStateWithLifecycle()
    val videoId = queue.currentItem?.videoId
    val sponsorBlock = coordinator.graph.sponsorBlock
    val scope = rememberCoroutineScope()
    val showSnackbar = LocalSnackbar.current
    val includedMsg = stringResource(Res.string.sponsor_block_included)
    val excludedMsg = stringResource(Res.string.sponsor_block_excluded)
    val roomTrims = LocalLiveFollowing.current && (LocalLiveSync.current == null || LocalLivePlay.current != null)
    if (sbState == SponsorBlockState.Unavailable || roomTrims || LocalPlayingOn.current != null) return
    val included = sbState == SponsorBlockState.Available
    ActionIcon(
        painterResource(Res.drawable.ic_sponsor_block),
        if (included) includedMsg else excludedMsg,
        iconSize = iconSize,
        hitSize = hitSize,
        tint = if (included) DesignColors.Accent else offTint,
        onClick = {
            val id = videoId ?: return@ActionIcon
            showSnackbar(if (included) excludedMsg else includedMsg)
            scope.launch {
                if (included) sponsorBlock.addToWhitelist(id) else sponsorBlock.removeFromWhitelist(id)
            }
        },
    )
}

/** [SleepTimerButton] driving the player, remembering the last minutes chosen. It reads the remaining time itself:
 *  that ticks every second while a timer runs. */
@Composable
internal fun PlayerSleepTimerButton(
    coordinator: PlaybackCoordinator,
    offTint: Color = DesignColors.InkMuted,
    iconSize: Dp = 24.dp,
    hitSize: Dp = 40.dp,
) {
    if (LocalPlayingOn.current != null) return
    val player = coordinator.player
    val sleepMs by player.sleepTimerMs.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val sleepAfterCurrent by player.sleepAfterCurrent.collectAsStateWithLifecycle()
    val settings = coordinator.graph.settings
    val lastSleepMinutes by remember(settings) { settings.flow(AppSettings.sleepTimerMinutes) }.collectAsStateWithLifecycle()
    SleepTimerButton(
        sleepMs = sleepMs,
        afterCurrent = sleepAfterCurrent,
        lastMinutes = lastSleepMinutes,
        offTint = offTint,
        iconSize = iconSize,
        hitSize = hitSize,
    ) { choice ->
        when (choice) {
            is SleepChoice.Timer -> {
                player.setSleepTimer(choice.minutes * 60_000L)
                scope.launch { settings.put(AppSettings.sleepTimerMinutes, choice.minutes) }
            }
            SleepChoice.EndOfTrack -> player.setSleepAfterCurrent(true)
            SleepChoice.Off -> player.setSleepTimer(null)
        }
    }
}

@Composable
internal fun QualityChip(
    label: String,
    options: List<Pair<String, String>>,
    selectedId: String? = null,
    ink: Color = DesignColors.InkMuted,
    outline: Color = DesignColors.OutlineSoft,
    scale: Float = 1f,
    onSelect: (String) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    HoldVideoOverlay(open)
    val qualityDescription = stringResource(Res.string.download_quality)
    Box {
        Text(
            label,
            style = TextStyle(fontSize = 11.sp * scale, fontWeight = FontWeight.Bold, color = ink),
            modifier = Modifier
                .focusClip(RoundedCornerShape(6.dp))
                .border(1.dp, outline, RoundedCornerShape(6.dp))
                .clickable { open = true }
                .a11yActionLabel("$qualityDescription, $label")
                .clearAndSetSemantics { role = Role.DropdownList }
                .padding(horizontal = 8.dp, vertical = 2.dp),
        )
        QualityMenu(open, options, selectedId, onSelect = { onSelect(it); open = false }, onDismiss = { open = false })
    }
}

/** The current quality's label, the choices, and the preferred one; null while the item offers no choice. */
private class QualityChoices(val label: String, val options: List<Pair<String, String>>, val selectedId: String?)

@Composable
private fun qualityChoices(player: io.ymusic.player.Player): QualityChoices? {
    val quality by player.videoQuality.collectAsStateWithLifecycle()
    val audioOnlyLabel = stringResource(Res.string.audio_only)
    val autoQualityLabel = stringResource(Res.string.video_quality_auto)
    fun qualityLabel(option: VideoQualityOption): String = when (option.quality) {
        VideoQualityState.AUDIO_ONLY -> audioOnlyLabel
        VideoQualityState.AUTO -> autoQualityLabel
        else -> option.label
    }
    if (quality.options.isEmpty()) return null
    val label = quality.options.firstOrNull { it.quality == quality.actualQuality }?.let(::qualityLabel)
        ?: when (quality.actualQuality) {
            VideoQualityState.AUTO -> autoQualityLabel
            VideoQualityState.AUDIO_ONLY -> audioOnlyLabel
            else -> quality.actualQuality
        }
    return QualityChoices(label, quality.options.map { it.quality to qualityLabel(it) }, quality.preferredQuality)
}

@Composable
private fun QualityMenu(
    expanded: Boolean,
    options: List<Pair<String, String>>,
    selectedId: String?,
    onSelect: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    DropdownMenu(expanded = expanded, onDismissRequest = onDismiss) {
        options.forEach { (id, text) ->
            val selected = id == selectedId
            DropdownMenuItem(
                text = {
                    Text(
                        text,
                        color = if (selected) DesignColors.Accent else DesignColors.Ink,
                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                    )
                },
                trailingIcon = selectedCheck(selected),
                onClick = { onSelect(id) },
                modifier = Modifier.menuChoice(selected),
            )
        }
    }
}

/** Opens the current YouTube video's details and comments, as the ⋮ menu does; hidden for any other item. */
@Composable
private fun VideoDetailsAction(coordinator: PlaybackCoordinator, current: PlayableItem?, tint: Color, iconSize: Dp, hitSize: Dp) {
    val video = current as? PlayableItem.YtMedia ?: return
    var detailsOpen by remember { mutableStateOf(false) }
    HoldVideoOverlay(detailsOpen)
    ActionIcon(
        Icons.Outlined.Info,
        stringResource(Res.string.menu_details_comments),
        iconSize = iconSize,
        hitSize = hitSize,
        tint = tint,
        onClick = { detailsOpen = true },
    )
    if (detailsOpen) VideoDetails(coordinator, video.videoId) { detailsOpen = false }
}

/** Opens the speed and pitch sheet, as the ⋮ menu does; a speed other than 1× shows beside it. Hidden while a room plays. */
@Composable
private fun SpeedAction(player: io.ymusic.player.Player, tint: Color, iconSize: Dp, hitSize: Dp, scale: Float) {
    if (LocalLiveFollowing.current) return
    var speedOpen by remember { mutableStateOf(false) }
    HoldVideoOverlay(speedOpen)
    val speed = player.config.collectAsStateWithLifecycle().value.speed
    val speedValue = if (speed != 1f) "${trimFloat(speed)}×" else null
    ActionIcon(
        Icons.Outlined.Speed,
        listOfNotNull(stringResource(Res.string.menu_speed_pitch), speedValue).joinToString(", "),
        iconSize = iconSize,
        hitSize = hitSize,
        tint = tint,
        onClick = { speedOpen = true },
    )
    speedValue?.let {
        Text(
            it,
            style = TextStyle(fontSize = 10.sp * scale, fontWeight = FontWeight.Bold, color = tint),
            modifier = Modifier.a11ySilent().padding(end = DesignSpacing.Space4 * scale),
        )
    }
    if (speedOpen) PlaybackFxSheet(player, onDismiss = { speedOpen = false })
}

/** Opens the equalizer sheet, as the ⋮ menu does. */
@Composable
private fun EqualizerAction(coordinator: PlaybackCoordinator, tint: Color, iconSize: Dp, hitSize: Dp) {
    if (LocalPlayingOn.current != null) return
    var eqOpen by remember { mutableStateOf(false) }
    HoldVideoOverlay(eqOpen)
    val config by coordinator.player.config.collectAsStateWithLifecycle()
    val preset = if (config.inAppAudioFx) stringResource(eqPresetLabel(config.eqBands)) else null
    ActionIcon(
        Icons.Outlined.Equalizer,
        listOfNotNull(stringResource(Res.string.sound_eq), preset).joinToString(", "),
        iconSize = iconSize,
        hitSize = hitSize,
        tint = tint,
        onClick = { eqOpen = true },
    )
    if (eqOpen) EqualizerFxSheet(coordinator.graph, onDismiss = { eqOpen = false })
}

/** Shares the current video's link, as the ⋮ menu does; hidden for an item with no video id. */
@Composable
private fun ShareAction(current: PlayableItem?, tint: Color, iconSize: Dp, hitSize: Dp) {
    val shareYoutube = LocalShareYoutube.current ?: return
    val videoId = current?.videoId ?: return
    ActionIcon(
        Icons.Outlined.Share,
        stringResource(Res.string.cd_share),
        iconSize = iconSize,
        hitSize = hitSize,
        tint = tint,
        onClick = { shareYoutube(YtFeedItem.KIND_VIDEO, videoId) },
    )
}

@Composable
private fun VideoDetails(coordinator: PlaybackCoordinator, videoId: String, onDismiss: () -> Unit) {
    val openChannel = LocalOpenChannel.current
    VideoDetailsDialog(
        coordinator.graph,
        videoId,
        onOpenChannel = { url, title -> onDismiss(); openChannel(url, title) },
        onDismiss = onDismiss,
    )
}

private fun Modifier.menuChoice(selected: Boolean) = semantics {
    this.selected = selected
    role = Role.RadioButton
}

private fun selectedCheck(selected: Boolean): (@Composable () -> Unit)? = if (selected) {
    { Icon(Icons.Default.Check, contentDescription = null, tint = DesignColors.Accent) }
} else {
    null
}

/** Material's menu-item width cap; fixed so labels wrap instead of setting the menu's width. */
private val MoreMenuWidth = 280.dp

@Composable
private fun MoreMenuItem(
    icon: ImageVector,
    text: String,
    value: String? = null,
    submenu: Boolean = false,
    onClick: () -> Unit,
) {
    DropdownMenuItem(
        text = { Text(text, maxLines = 2, overflow = TextOverflow.Ellipsis) },
        leadingIcon = { Icon(icon, contentDescription = null, Modifier.size(20.dp), tint = DesignColors.InkMuted) },
        trailingIcon = if (value == null && !submenu) {
            null
        } else {
            {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (value != null) {
                        Text(
                            value,
                            style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSecondary),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.widthIn(max = 96.dp),
                        )
                    }
                    if (submenu) {
                        Icon(
                            Icons.AutoMirrored.Filled.KeyboardArrowRight,
                            contentDescription = null,
                            Modifier.size(18.dp),
                            tint = DesignColors.InkSecondary,
                        )
                    }
                }
            }
        },
        onClick = onClick,
    )
}

@Composable
private fun MoreMenuDivider() {
    HorizontalDivider(Modifier.padding(vertical = DesignSpacing.Space4), color = DesignColors.StackNear)
}

/** The ⋮ menu, grouped: this video + queue · sound · player. Captions live on the video CC control;
 *  audio-only is a quality-chip option, not a toggle here. */
@Composable
private fun PlayerMoreMenu(coordinator: PlaybackCoordinator) {
    val player = coordinator.player
    val audioTracks by player.audioTracks.collectAsStateWithLifecycle()
    var open by remember { mutableStateOf(false) }
    var playbackOpen by remember { mutableStateOf(false) }
    var eqOpen by remember { mutableStateOf(false) }
    var detailsOpen by remember { mutableStateOf(false) }
    val current = player.queue.collectAsStateWithLifecycle().value.currentItem
    val video = current as? PlayableItem.YtMedia
    val shareVideoId = current?.videoId
    val uriHandler = LocalUriHandler.current
    val ytPlaylists = LocalYtPlaylistActions.current
    val shareYoutube = LocalShareYoutube.current
    val snackbar = LocalSnackbar.current
    val noVideos = stringResource(Res.string.yt_playlist_queue_empty)
    val stationCreator = LocalStationCreator.current
    val scope = rememberCoroutineScope()
    var tracksOpen by remember { mutableStateOf(false) }
    val config by player.config.collectAsStateWithLifecycle()
    HoldVideoOverlay(open || tracksOpen || playbackOpen || eqOpen || detailsOpen)

    Box {
        ActionIcon(Icons.Default.MoreVert, stringResource(Res.string.cd_more), onClick = { open = true })
        DropdownMenu(expanded = open, onDismissRequest = { open = false }, modifier = Modifier.width(MoreMenuWidth)) {
            if (video != null) {
                MoreMenuItem(Icons.Outlined.Info, stringResource(Res.string.menu_details_comments)) {
                    detailsOpen = true
                    open = false
                }
                if (ytPlaylists != null) {
                    MoreMenuItem(Icons.AutoMirrored.Outlined.PlaylistAdd, stringResource(Res.string.menu_add_to_playlist)) {
                        ytPlaylists.addToPlaylist(video.videoId)
                        open = false
                    }
                }
            }
            val shareId = shareVideoId
            if (shareYoutube != null && shareId != null) {
                MoreMenuItem(Icons.Outlined.Share, stringResource(Res.string.cd_share)) {
                    shareYoutube(YtFeedItem.KIND_VIDEO, shareId)
                    open = false
                }
            }
            if (ytPlaylists != null) {
                MoreMenuItem(Icons.AutoMirrored.Outlined.QueueMusic, stringResource(Res.string.queue_save_as_yt_playlist)) {
                    open = false
                    scope.launch {
                        val videoIds = player.queue.value.items.mapNotNull { it.videoId }.distinct()
                        if (videoIds.isEmpty()) snackbar(noVideos) else ytPlaylists.saveAsPlaylist(videoIds)
                    }
                }
            }
            if (stationCreator != null) {
                MoreMenuItem(Icons.Outlined.Sensors, stringResource(Res.string.ymix_create_station_from_queue)) {
                    open = false
                    val queue = player.queue.value
                    if (queue.items.none { it.videoId != null }) snackbar(noVideos) else stationCreator.fromQueue(queue)
                }
            }
            if (current != null) {
                MoreMenuItem(Icons.Outlined.Lyrics, stringResource(Res.string.menu_search_lyrics)) {
                    uriHandler.openUri(lyricsSearchUrl(current))
                    open = false
                }
            }
            if (ytPlaylists != null || stationCreator != null || current != null) MoreMenuDivider()
            val playingElsewhere = LocalPlayingOn.current != null
            if (!LocalLiveFollowing.current) {
                MoreMenuItem(
                    Icons.Outlined.Speed,
                    stringResource(Res.string.menu_speed_pitch),
                    value = "${trimFloat(config.speed)}×",
                ) {
                    playbackOpen = true
                    open = false
                }
            }
            if (!playingElsewhere) {
                MoreMenuItem(
                    Icons.Outlined.Equalizer,
                    stringResource(Res.string.sound_eq),
                    value = if (config.inAppAudioFx) stringResource(eqPresetLabel(config.eqBands)) else null,
                ) {
                    eqOpen = true
                    open = false
                }
            }
            if (audioTracks.tracks.size > 1) {
                MoreMenuItem(
                    Icons.Outlined.GraphicEq,
                    stringResource(Res.string.download_audio_track),
                    value = audioTracks.tracks.firstOrNull { it.id == audioTracks.selectedId }?.displayName,
                    submenu = true,
                ) {
                    tracksOpen = true
                    open = false
                }
            }
            if (!playingElsewhere) {
                MoreMenuDivider()
                MoreMenuItem(Icons.Outlined.Refresh, stringResource(Res.string.menu_reload_player)) {
                    player.reload()
                    open = false
                }
            }
        }
        DropdownMenu(expanded = tracksOpen, onDismissRequest = { tracksOpen = false }, modifier = Modifier.width(MoreMenuWidth)) {
            audioTracks.tracks.forEach { track ->
                val selected = track.id == audioTracks.selectedId
                DropdownMenuItem(
                    text = {
                        Text(
                            track.displayName,
                            color = if (selected) DesignColors.Accent else DesignColors.Ink,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                        )
                    },
                    trailingIcon = selectedCheck(selected),
                    onClick = { player.selectAudioTrack(track.id); tracksOpen = false },
                    modifier = Modifier.menuChoice(selected),
                )
            }
        }
    }
    if (playbackOpen) {
        PlaybackFxSheet(player, onDismiss = { playbackOpen = false })
    }
    if (detailsOpen && video != null) {
        VideoDetails(coordinator, video.videoId) { detailsOpen = false }
    }
    if (eqOpen) {
        EqualizerFxSheet(coordinator.graph, onDismiss = { eqOpen = false })
    }
}

/** A YouTube item's artist is the uploading channel, which only muddies the search. */
private fun lyricsSearchUrl(item: PlayableItem): String {
    val artist = (item as? PlayableItem.LocalMedia)?.artist
    val query = listOfNotNull(artist, item.displayTitle, "lyrics").joinToString(" ")
    return "https://www.google.com/search?q=${percentEncode(query)}"
}

/** 3dp track, orange fill, 13dp orange thumb; the m:ss / h:mm:ss labels underneath. */
@Composable
private fun SeekBar(transport: PlayerTransport, progress: Progress) {
    var scrubMs by remember { mutableStateOf<Long?>(null) }
    val labelProgress = (scrubMs?.let { progress.copy(positionMs = it) } ?: progress).liveShown()
    Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 2.dp)) {
        SeekSlider(transport, progress, trackColor = DesignColors.OutlineSoft, onScrubMs = { scrubMs = it })
        MediaLtr {
            Row(Modifier.fillMaxWidth().padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                val timeStyle = TextStyle(fontSize = 11.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.InkSecondary)
                Text(labelProgress.progressLabel.orEmpty(), style = timeStyle, modifier = Modifier.a11ySilent())
                Spacer(Modifier.weight(1f))
                DurationLabel(transport.player, progress, timeStyle)
            }
        }
    }
}

@Composable
internal fun DurationLabel(
    player: io.ymusic.player.Player,
    progress: Progress,
    style: TextStyle,
) {
    val queue by player.queue.collectAsStateWithLifecycle()
    if (liveTagShown(queue.currentItem)) {
        val sync = LocalLiveSync.current
        val tap = if (sync == null) {
            Modifier
        } else {
            Modifier.bleed(DesignSpacing.Space8, DesignSpacing.Space4).focusClip(RoundedCornerShape(50))
                .clickable(role = Role.Button, onClick = sync)
                .a11yActionLabel(stringResource(Res.string.ymix_sync_with_everyone))
                .padding(horizontal = DesignSpacing.Space8, vertical = DesignSpacing.Space4)
        }
        YmixLiveTag(style, Modifier.padding(start = DesignSpacing.Space8).then(tap))
        return
    }
    val text = if (progress.durationIsLive) {
        stringResource(Res.string.badge_live)
    } else {
        progress.liveShown().durationLabel ?: "--:--"
    }
    Text(
        text,
        style = if (progress.highlightDuration) style.copy(color = DesignColors.Accent) else style,
        modifier = if (progress.durationIsLive && progress.seekable) {
            Modifier.bleed(DesignSpacing.Space8, DesignSpacing.Space4).focusClip(RoundedCornerShape(50))
                .clickable(role = Role.Button) { player.seekTo(progress.durationMs.coerceAtLeast(0L)) }
                .padding(horizontal = DesignSpacing.Space8, vertical = DesignSpacing.Space4)
        } else {
            Modifier.a11ySilent()
        },
    )
}

/** The bare slider (3dp [trackColor] track, orange fill + thumb) — SeekBar's core, reused by the
 *  landscape video overlay. */
@Composable
internal fun SeekSlider(
    transport: PlayerTransport,
    progress: Progress,
    trackColor: Color,
    bufferedColor: Color = DesignColors.Accent.copy(alpha = 0.35f),
    onScrubMs: ((Long?) -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val player = transport.player
    val skipSegments by player.skipSegments.collectAsStateWithLifecycle()
    val queue by player.queue.collectAsStateWithLifecycle()
    val streamed = queue.currentItem !is PlayableItem.LocalMedia
    if (LocalLiveLocked.current) {
        val live = progress.liveShown()
        MediaLtr {
            SlimSeekBar(
                fraction = if (live.durationMs > 0) live.positionMs.toFloat() / live.durationMs else 0f,
                enabled = false,
                onSeek = {},
                trackColor = trackColor,
                fillColor = DesignColors.Accent,
                thumbSize = 0.dp,
                modifier = modifier.fillMaxWidth(),
                a11y = SliderA11y(stringResource(Res.string.a11y_playback_position), stringResource(Res.string.badge_live), 0f),
            )
        }
        return
    }
    // A followed play's trim is left out of the bar: a seek lands that far into the media.
    val trim = livePlayShown()?.takeIf { it.skipStartMs > 0 || it.skipEndMs > 0 }
    val shown = progress.trimmedFor(trim)
    val durationMs = shown.durationMs
    val offsetMs = trim?.skipStartMs ?: 0L
    val skipFractions = remember(skipSegments, durationMs, trim) { if (trim != null) emptyList() else skipSegmentFractions(skipSegments, durationMs) }
    MediaLtr {
        SlimSeekBar(
            fraction = if (durationMs > 0) shown.positionMs.toFloat() / durationMs else 0f,
            bufferedFraction = if (streamed && durationMs > 0) shown.bufferedPositionMs.toFloat() / durationMs else 0f,
            bufferedColor = bufferedColor,
            enabled = progress.seekable && durationMs > 0,
            onSeek = { f -> transport.seekTo((f * durationMs).toLong() + offsetMs) },
            onScrub = { f -> onScrubMs?.invoke(if (f == null || durationMs <= 0) null else (f * durationMs).toLong() + offsetMs) },
            trackColor = trackColor,
            skipFractions = skipFractions,
            modifier = modifier.fillMaxWidth(),
            a11y = seekBarA11y(shown),
        )
    }
}

/** The seek bar for screen readers: "Playback position, 1 minute 5 seconds of 3 minutes 45 seconds";
 *  the arrow keys step it 5 seconds. */
@Composable
fun seekBarA11y(progress: Progress): SliderA11y {
    val durationMs = progress.durationMs
    val value = when {
        progress.isLive && progress.atLiveHead() -> stringResource(Res.string.badge_live)
        progress.isLive -> stringResource(Res.string.a11y_behind_live, spokenDuration(durationMs - progress.positionMs))
        durationMs > 0 -> stringResource(Res.string.a11y_x_of_y, spokenDuration(progress.positionMs), spokenDuration(durationMs))
        else -> spokenDuration(progress.positionMs)
    }
    val keyStep = if (durationMs > 0) SEEK_KEY_STEP_MS.toFloat() / durationMs else 0f
    return SliderA11y(stringResource(Res.string.a11y_playback_position), value, keyStep)
}

private const val SEEK_KEY_STEP_MS = 5_000L

/** rewind · prev · [play circle] · next · forward. Dark-on-white by default; the video overlay
 *  passes white glyphs on a translucent play circle. */
@Composable
private fun TransportRow(
    coordinator: PlaybackCoordinator,
    playing: Boolean,
    iconTint: Color = DesignColors.InkStrong,
    playBackground: Color = DesignColors.InkStrong,
    playForeground: Color = DesignColors.OnInk,
    playSize: Dp = 64.dp,
    scale: Float = 1f,
) {
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        MediaLtr { TransportButtons(coordinator.transport, playing, iconTint, playBackground, playForeground, playSize, scale) }
    }
}

/** [this] at an even pixel count, so nested centred boxes split their difference exactly — an odd
 *  difference rounds half a pixel down at every level. */
@Composable
private fun Dp.evenPx(): Dp {
    val density = LocalDensity.current.density
    return ((value * density / 2).roundToInt() * 2 / density).dp
}

/** Media controls and the seek bar stay left-to-right in RTL locales: time runs left to right. */
@Composable
internal fun MediaLtr(content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr, content = content)
}

@Composable
private fun TransportButtons(
    transport: PlayerTransport,
    playing: Boolean,
    iconTint: Color,
    playBackground: Color,
    playForeground: Color,
    playSize: Dp,
    scale: Float,
) {
    val iconSize = (24.dp * scale).evenPx()
    val hitSize = (40.dp * scale).evenPx()
    val circle = playSize.evenPx()
    val liveLocked = LocalLiveLocked.current
    Row(
        // SpaceEvenly inside a capped width: the gaps grow with the window (≈ the mockup's 26dp
        // at phone width) up to the cap, instead of a fixed cluster.
        Modifier
            .widthIn(max = 480.dp * scale)
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 14.dp),
        horizontalArrangement = Arrangement.SpaceEvenly,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ActionIcon(
            Icons.Default.FastRewind,
            stringResource(Res.string.cd_rewind10),
            iconSize = iconSize,
            hitSize = hitSize,
            tint = iconTint.lockedAlpha(liveLocked),
            enabled = !liveLocked,
            onClick = { transport.rewind() },
        )
        ActionIcon(
            Icons.Default.SkipPrevious,
            stringResource(Res.string.cd_previous),
            iconSize = iconSize,
            hitSize = hitSize,
            tint = iconTint.lockedAlpha(liveLocked),
            enabled = !liveLocked,
            onClick = { transport.skipPrev() },
        )
        Box(
            Modifier.size(circle).focusClip(CircleShape).background(playBackground)
                .then(LocalOverlayEntryFocus.current?.let { Modifier.focusRequester(it) } ?: Modifier)
                .clickable(role = Role.Button) { transport.player.togglePlay() }
                .a11yActionLabel(stringResource(if (playing) Res.string.cd_pause else Res.string.cd_play)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                if (playing) Icons.Default.Pause else Icons.Default.PlayArrow,
                null,
                Modifier.size((26.dp * scale).evenPx()),
                tint = playForeground,
            )
        }
        ActionIcon(
            Icons.Default.SkipNext,
            stringResource(Res.string.cd_next),
            iconSize = iconSize,
            hitSize = hitSize,
            tint = iconTint.lockedAlpha(liveLocked),
            enabled = !liveLocked,
            onClick = { transport.skipNext() },
        )
        ActionIcon(
            Icons.Default.FastForward,
            stringResource(Res.string.cd_forward10),
            iconSize = iconSize,
            hitSize = hitSize,
            tint = iconTint.lockedAlpha(liveLocked),
            enabled = !liveLocked,
            onClick = { transport.fastForward() },
        )
    }
}

/** "Up next" · "n / total" · [right:] repeat · shuffle. */
/** The playlist's length while its queue is still loading, else the queue's own size. */
private val QueueState.displayTotal: Int
    get() = more?.totalCount?.coerceAtLeast(items.size) ?: items.size

@Composable
private fun QueueMoreSettle(focus: LoadMoreFocus, queue: QueueState) {
    val more = queue.more
    focus.Settle(more?.loading == true, queue.items.size, controlShown = more != null && (more.error != null || more.hasMore))
}

/** The end of a growing queue: Load more, its progress, a failure with Retry, or the list's end. */
@Composable
private fun QueueMoreRow(player: Player, more: QueueMore, count: Int, focus: LoadMoreFocus) {
    val loadMore = {
        focus.start(count)
        player.loadMore()
    }
    Box(
        Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space16),
        contentAlignment = Alignment.Center,
    ) {
        val noteStyle = TextStyle(fontSize = 13.sp, color = DesignColors.InkSecondary)
        val error = more.error
        when {
            more.loading -> LoadingMoreIndicator(focus, label = stringResource(Res.string.queue_loading_more)) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp)
                    Text(stringResource(Res.string.queue_loading_more), style = noteStyle, modifier = Modifier.a11ySilent())
                }
            }
            error != null -> Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
            ) {
                Text(stringResource(Res.string.queue_load_failed), style = noteStyle)
                Text(
                    errorMessage(error.errorCode() ?: "E60063"),
                    style = TextStyle(fontSize = 12.sp, color = DesignColors.InkFaint),
                    textAlign = TextAlign.Center,
                )
                Box(Modifier.padding(top = DesignSpacing.Space4)) {
                    PlayPill(Icons.Default.Refresh, stringResource(Res.string.retry), filled = false, modifier = focus.control, onClick = loadMore)
                }
            }
            more.hasMore -> PlayPill(
                Icons.Default.ExpandMore,
                stringResource(Res.string.queue_load_more),
                filled = false,
                modifier = focus.control,
                onClick = loadMore,
            )
            else -> Text(stringResource(Res.string.queue_end), style = noteStyle)
        }
    }
}

/** The queue's header: "Up next" and the place in it, or the followed room or station; then repeat and shuffle, or "ymix sync". */
@Composable
private fun QueueHeader(
    coordinator: PlaybackCoordinator,
    currentIndex: Int,
    total: Int,
    shuffle: Boolean,
    loopMode: LoopMode,
    onLocateCurrent: (() -> Unit)?,
    live: LiveRoomView? = null,
) {
    val player = coordinator.player
    val following = LocalLiveFollowing.current
    val sync = LocalLiveSync.current
    val station = LocalLiveStation.current
    // A station's title starts where the headings of its list do.
    val start = if (station != null) DesignSpacing.Space16 else 20.dp
    Row(
        Modifier.fillMaxWidth().padding(start = start, end = 20.dp, top = 6.dp, bottom = 6.dp).heightIn(min = QueueHeaderActions),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        when {
            station != null -> StationQueueTitle(station, Modifier.weight(1f))
            live != null -> {
                LiveRoomTitle(live)
                Box(Modifier.weight(1f))
            }
            else -> {
                Text(
                    stringResource(Res.string.up_next),
                    style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = DesignColors.Ink),
                    modifier = Modifier.semantics { heading() },
                )
                QueuePosition(currentIndex, total, onLocateCurrent)
                Box(Modifier.weight(1f))
            }
        }
        when {
            sync != null -> YmixSyncChip(sync, 13.sp)
            station == null -> {
                ActionIcon(
                    if (loopMode == LoopMode.One) Icons.Default.RepeatOne else Icons.Default.Repeat,
                    stringResource(loopMode.label()),
                    tint = (if (loopMode != LoopMode.None) DesignColors.Accent else DesignColors.InkSoft).lockedAlpha(following),
                    enabled = !following,
                    onClick = { player.setLoopMode(loopMode.cycled()) },
                )
                ToggleActionIcon(
                    Icons.Default.Shuffle,
                    stringResource(Res.string.cd_shuffle),
                    checked = shuffle,
                    tint = (if (shuffle) DesignColors.Accent else DesignColors.InkSoft).lockedAlpha(following),
                    enabled = !following,
                    onCheckedChange = { player.setShuffle(it) },
                )
            }
        }
    }
}

/** The followed [station] as the queue's header: its title over the mark and its creator; a tap opens its screen. */
@Composable
private fun StationQueueTitle(station: LiveStation, modifier: Modifier) {
    val open = LocalOpenStation.current
    Box(modifier) {
        val tap = if (open == null) {
            Modifier
        } else {
            Modifier.bleed(DesignSpacing.Space8, DesignSpacing.Space4).focusClip(RoundedCornerShape(6.dp))
                .clickable(role = Role.Button) { open(station.id) }
                .padding(horizontal = DesignSpacing.Space8, vertical = DesignSpacing.Space4)
        }
        Column(tap.semantics { heading() }) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    station.title,
                    Modifier.weight(1f, fill = false),
                    style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = DesignColors.Ink),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (open != null) Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, Modifier.size(18.dp), tint = DesignColors.InkSoft)
            }
            val slip = remember { BaselineSlip() }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
                YmixMark(11.sp, Modifier.alignByBaseline(), beside = slip)
                Text(
                    "· " + stringResource(Res.string.ymix_station_by, station.creator),
                    Modifier.alignByBaseline(),
                    style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    onTextLayout = slip::read,
                )
            }
        }
    }
}

/** A followed station's queue starts at its live song: the headings of rows 0 and 1 while it does. */
@Composable
private fun StationQueueHeading(queue: QueueState, index: Int) {
    if (index > 1) return
    val head = LocalLiveHead.current ?: return
    StationRowHeading(index, startsLive = (queue.items.firstOrNull() as? PlayableItem.YtMedia)?.videoId == head)
}

/** The height of the header's [ActionIcon]s, kept while the sync chip stands in for them so the list stays put. */
private val QueueHeaderActions = 40.dp

@Composable
private fun QueuePosition(currentIndex: Int, total: Int, onLocateCurrent: (() -> Unit)?) {
    Text(
        "${currentIndex + 1} / $total",
        style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.InkFaint),
        modifier = Modifier.spokenAs(stringResource(Res.string.play_again_track_of, currentIndex + 1, total)),
    )
    if (onLocateCurrent != null) {
        ActionIcon(
            Icons.Default.GpsFixed,
            stringResource(Res.string.cd_scroll_to_now_playing),
            tint = DesignColors.InkSoft,
            onClick = onLocateCurrent,
        )
    }
}

internal fun LoopMode.label(): StringResource = when (this) {
    LoopMode.None -> Res.string.cd_repeat_off
    LoopMode.All -> Res.string.cd_repeat_all
    LoopMode.One -> Res.string.cd_repeat_one
}

internal fun LoopMode.cycled(): LoopMode = when (this) {
    LoopMode.None -> LoopMode.All
    LoopMode.All -> LoopMode.One
    LoopMode.One -> LoopMode.None
}

@Composable
private fun QueueRow(
    coordinator: PlaybackCoordinator,
    index: Int,
    item: io.ymusic.player.PlayableItem,
    current: Boolean,
    dragState: ReorderDragState,
    large: Boolean = false,
    focusRequester: FocusRequester? = null,
    modifier: Modifier = Modifier,
) {
    val dragging = dragState.draggingIndex == index
    val swipeState = rememberSwipeToDismissBoxState()
    val currentIndex by rememberUpdatedState(index)
    // Rows are keyed by position: once the swiped row is gone its slot shows the next item, so the
    // state must be back at Settled in the same frame.
    LaunchedEffect(swipeState.currentValue) {
        if (swipeState.currentValue != SwipeToDismissBoxValue.Settled) {
            coordinator.player.removeAt(currentIndex)
            swipeState.snapTo(SwipeToDismissBoxValue.Settled)
        }
    }
    SwipeToDismissBox(
        swipeState,
        backgroundContent = {
            if (swipeState.dismissDirection != SwipeToDismissBoxValue.Settled) {
                Box(
                    Modifier.fillMaxSize().background(DesignColors.SurfaceDim).padding(horizontal = 16.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Icon(Icons.Outlined.Delete, null, Modifier.size(20.dp), tint = DesignColors.InkSecondary)
                }
            }
        },
        modifier = Modifier
            .zIndex(if (dragging) 1f else 0f)
            .graphicsLayer { translationY = if (dragging) dragState.dragOffset else 0f },
        enableDismissFromEndToStart = false,
        gesturesEnabled = dragState.draggingIndex == null && !LocalLiveFollowing.current,
    ) {
        val swiping = swipeState.dismissDirection != SwipeToDismissBoxValue.Settled
        QueueRowContent(coordinator, index, item, current, dragState, large, dragging, swiping, focusRequester, modifier)
    }
}

@Composable
private fun QueueRowContent(
    coordinator: PlaybackCoordinator,
    index: Int,
    item: io.ymusic.player.PlayableItem,
    current: Boolean,
    dragState: ReorderDragState,
    large: Boolean,
    dragging: Boolean,
    swiping: Boolean,
    focusRequester: FocusRequester? = null,
    modifier: Modifier = Modifier,
) {
    val sub = listOfNotNull(item.displayDuration, item.displaySubtitle).joinToString(" · ")
    val playLabel = stringResource(Res.string.cd_play)
    val videoId = (item as? PlayableItem.YtMedia)?.videoId
    val offline = videoId != null && videoId in LocalAvailableOffline.current
    val liveHead = videoId != null && videoId == LocalLiveHead.current
    val cantPlay = liveHead && LocalLiveCantPlay.current != null
    val cantPlayHere = stringResource(Res.string.ymix_cant_play_here)
    val label = listOfNotNull(
        if (current) stringResource(Res.string.a11y_now_playing) else null,
        if (liveHead) stringResource(Res.string.badge_live) else null,
        item.displayTitle,
        if (cantPlay) cantPlayHere else null,
        item.displayDuration?.let { spokenLength(item.durationMs, it) },
        item.displaySubtitle,
        if (offline) stringResource(Res.string.a11y_downloaded) else null,
    ).joinToString(", ")
    Row(
        Modifier
            .fillMaxWidth()
            .then(
                when {
                    dragging -> Modifier.shadow(4.dp).background(DesignColors.SurfaceElevated)
                    swiping -> Modifier.background(DesignColors.Surface)
                    else -> Modifier
                },
            )
            .then(if (cantPlay) Modifier.background(CantPlaySoft) else if (current) Modifier.background(DesignColors.Accent.copy(alpha = 0.1f)) else Modifier)
            .then(if (focusRequester != null) Modifier.focusRequester(focusRequester) else Modifier)
            .then(modifier)
            .clickable(role = Role.Button, onClickLabel = playLabel) { coordinator.transport.playAt(index) }
            .a11yRowLabel(label)
            // The end shaves the menu's hit-inset (8dp): its dots line up with the top bar's.
            .padding(start = DesignSpacing.Space16, end = DesignSpacing.Space8)
            .padding(vertical = if (large) 10.dp else 8.dp),
        horizontalArrangement = Arrangement.spacedBy(if (large) 12.dp else 8.dp),
        verticalAlignment = Alignment.Top,
    ) {
        if (!LocalLiveFollowing.current) {
            Icon(
                Icons.Default.DragHandle,
                null,
                Modifier
                    .align(Alignment.CenterVertically)
                    .size(18.dp)
                    .pointerInput(dragState, index) {
                        detectDragGestures(
                            onDragStart = { dragState.start(index) },
                            onDragEnd = dragState::end,
                            onDragCancel = dragState::end,
                        ) { change, amount ->
                            change.consume()
                            dragState.drag(amount.y)
                        }
                    },
                tint = if (current) DesignColors.Accent else DesignColors.Outline,
            )
        }
        Box(
            Modifier.size(if (large) 60.dp else 48.dp).clip(RoundedCornerShape(6.dp)).a11ySilent(),
            contentAlignment = Alignment.Center,
        ) {
            ArtImage(item.displayThumbnailUrl, RoundedCornerShape(6.dp)) {
                ThumbPlaceholder(Icons.Outlined.Image, 18.dp)
            }
            if (offline) AvailableOfflineMark(Modifier.align(Alignment.TopStart))
        }
        Column(Modifier.weight(1f).a11ySilent()) {
            Text(
                item.displayTitle,
                style = TextStyle(
                    fontSize = if (large) 14.sp else 12.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = if (current) DesignColors.Accent else DesignColors.Ink,
                ),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (sub.isNotEmpty() || cantPlay) {
                val line = TextStyle(fontSize = if (large) 12.5.sp else 11.sp, color = DesignColors.InkSecondary)
                Text(
                    if (cantPlay) cantPlayHere else sub,
                    Modifier.padding(top = if (large) 4.dp else 2.dp),
                    style = if (cantPlay) line.copy(fontWeight = FontWeight.Bold, color = CantPlayInk) else line,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        MoreMenu(queueItemActions(coordinator, index, item, current))
    }
}

/** A queue row's menu (the legacy app's queue item menu): a local file gets the song actions, a YouTube
 *  video the video ones; both can jump next in line or leave the queue. */
@Composable
private fun queueItemActions(coordinator: PlaybackCoordinator, index: Int, item: PlayableItem, current: Boolean): ItemActions {
    val player = coordinator.player
    val playNext = stringResource(Res.string.queue_next)
    val removeFromQueue = stringResource(Res.string.remove_from_queue)
    val addToPlaylistLabel = stringResource(Res.string.menu_add_to_playlist)
    val shareLabel = stringResource(Res.string.cd_share)
    val song by produceState<MediaStoreItem?>(null, item) {
        val mediaId = (item as? PlayableItem.LocalMedia)?.mediaId ?: return@produceState
        value = coordinator.graph.mediaStore?.findItem(mediaId)
    }
    val addSongToPlaylist = LocalAddToPlaylist.current
    val goToGroup = LocalGoToLibraryGroup.current
    val goToArtist = stringResource(Res.string.menu_go_to_artist)
    val goToAlbum = stringResource(Res.string.menu_go_to_album)
    val shareYoutube = LocalShareYoutube.current
    val ytPlaylists = LocalYtPlaylistActions.current
    val downloadLauncher = LocalDownloadLauncher.current
    val startRadio = stringResource(Res.string.menu_start_radio)
    val download = stringResource(Res.string.cd_download)
    val following = LocalLiveFollowing.current
    return ItemActions(
        buildList {
            val video = coordinator.downloadable(item)
            if (video != null) add(startRadio to { coordinator.playNow(video) })
            if (!current && !following) add(playNext to { player.moveToPlayNext(index) })
            when (item) {
                is PlayableItem.LocalMedia -> song?.let { local ->
                    if (addSongToPlaylist != null) add(addToPlaylistLabel to { addSongToPlaylist(local) })
                    if (goToGroup != null) {
                        add(goToArtist to { goToGroup(LibraryGroupKind.Artist, local) })
                        add(goToAlbum to { goToGroup(LibraryGroupKind.Album, local) })
                    }
                }
                is PlayableItem.YtMedia -> {
                    if (ytPlaylists != null) add(addToPlaylistLabel to { ytPlaylists.addToPlaylist(item.videoId) })
                    if (video != null && downloadLauncher != null) add(download to { downloadLauncher.launch(video) })
                    if (shareYoutube != null) add(shareLabel to { shareYoutube(YtFeedItem.KIND_VIDEO, item.videoId) })
                }
            }
            if (!following) add(removeFromQueue to { player.removeAt(index) })
        },
    )
}

/** The play button shows Pause while playback is wanted, but not once the track has ended. */
fun PlaybackStatus.showsPause(): Boolean = playWhenReady && !state.isEnded()
