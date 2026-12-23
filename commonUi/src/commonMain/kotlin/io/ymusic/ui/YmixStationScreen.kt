package io.ymusic.ui

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.outlined.Block
import androidx.compose.material.icons.outlined.FavoriteBorder
import androidx.compose.material.icons.outlined.SensorsOff
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.structuralEqualityPolicy
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.currentStateAsState
import io.ymusic.player.Player
import io.ymusic.player.PlayerError
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_back
import io.ymusic.ui.resources.cd_more
import io.ymusic.ui.resources.cd_play
import io.ymusic.ui.resources.download_action
import io.ymusic.ui.resources.ymix_cant_play_here
import io.ymusic.ui.resources.ymix_cant_play_title
import io.ymusic.ui.resources.ymix_chat_input_station
import io.ymusic.ui.resources.ymix_error_unknown_station
import io.ymusic.ui.resources.ymix_like
import io.ymusic.ui.resources.ymix_listening
import io.ymusic.ui.resources.ymix_off_air
import io.ymusic.ui.resources.ymix_off_air_body
import io.ymusic.ui.resources.ymix_save_as_yt_playlist
import io.ymusic.ui.resources.ymix_station_likes
import io.ymusic.ui.resources.ymix_tab_chat
import io.ymusic.ui.resources.ymix_tab_up_next
import io.ymusic.ui.resources.ymix_unlike
import io.ymusic.ymix.YmixConnection
import io.ymusic.ymix.YmixMe
import io.ymusic.ymix.YmixPlay
import io.ymusic.ymix.YmixPlaylist
import io.ymusic.ymix.YmixRefusal
import io.ymusic.ymix.YmixRoom
import io.ymusic.ymix.YmixRoomState
import io.ymusic.ymix.YmixStation
import io.ymusic.ymix.YmixTrack
import io.ymusic.ymusicaccount.YmusicAccountState
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.stringResource
import projectcommon.log.captureUnlessEnvironmental
import kotlin.math.roundToInt

/**
 * A station: the radio card (the square art, what plays and how far it is) and Up next | Chat, laid out by
 * [stationLayout]. Opening it plays nothing: the station shows from [YmixServices.room] when that is on it, else from
 * [YmixServices.preview] ([StationSource]), and the play button over the card tunes in, moving the played room to it;
 * the player follows its `now` through [LiveMode] and keeps the station when the screen is left. While the app plays
 * on another device, that device tunes in and this screen shows what it reports. Up next is the
 * station's whole playlist, the song on for everyone marked live in it and the player's own in accent; a song tapped in
 * it plays for this listener alone, out of sync, until "ymix sync" or the live song is tapped. A video the player
 * can't play here shows why (ST-unavailable*.dc.html); [LiveMode] reports it.
 */
@Composable
internal fun StationScreen(graph: AppGraph, ymix: YmixServices, page: StationPage.Station, voting: YmixVoting, onDownload: ((String, Pager) -> Unit)?, onBack: () -> Unit) {
    val room = ymix.room
    val preview = ymix.preview
    val live = ymix.live
    val stationId = page.stationId
    val scope = rememberCoroutineScope()
    val log = remember(graph, stationId) { graph.logger?.fork("ymix-station", mapOf("station" to stationId)) }
    val say = LocalSnackbar.current
    val lifecycle by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    val started = lifecycle.isAtLeast(Lifecycle.State.STARTED)
    val roomState = room.state.collectAsStateWithLifecycle()
    val previewState = preview.state.collectAsStateWithLifecycle()
    val source = remember(stationId, room, preview, roomState, previewState) { StationSource(stationId, room, preview, roomState, previewState) }
    val following = live.following.collectAsStateWithLifecycle()
    val outOfSync = live.outOfSync.collectAsStateWithLifecycle()
    val failure = live.failed.collectAsStateWithLifecycle()
    val playingHere = remember(graph, stationId) {
        graph.player.queue.map { queue -> queue.currentItem?.videoId()?.takeIf { queue.queueId == queueIdOf(stationId) } }.distinctUntilChanged()
    }.collectAsStateWithLifecycle(null)
    val accountMe = room.me.collectAsStateWithLifecycle()
    val account = (ymix.accounts.state.collectAsStateWithLifecycle().value as? YmusicAccountState.SignedIn)?.account
    val accountId = rememberUpdatedState(account?.id)
    val clock = remember(source) { YmixClock { source.shown.serverNow() } }
    LaunchedEffect(clock, started) { if (started) clock.run() }
    val extras = remember(page) { StationExtras() }
    LaunchedEffect(page, account?.id) {
        try {
            val detail = ymix.stations.get(stationId)
            extras.detail = detail.station
            extras.liked = detail.liked
            extras.missing = false
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            if ((error as? YmixRefusal)?.reason == "unknown_station") extras.missing = true else log?.log(Logger.Level.WARN, "ymix: station detail failed", error)
        }
    }
    val plays = remember(stationId) { mutableStateListOf<YmixPlay>() }
    val openedPlays = remember(stationId) { mutableStateSetOf<Long>() }
    val ui = remember(page, source, accountMe, extras, clock, failure, following, outOfSync, voting) {
        StationUi(
            stationId,
            source,
            graph.player,
            accountMe,
            page.seed,
            extras,
            clock,
            failure,
            following,
            outOfSync,
            playingHere,
            accountId,
            voting.actions,
            onSignIn = { voting.showAccount = true },
            onStore = voting.onStore,
            onStart = { live.join(stationId) },
            onSync = live::syncWithEveryone,
            onPick = { track ->
                val isLive = track.videoId == source.state.value.playingAt(source.shown.serverNow())?.videoId
                val inSync = following.value && source.playedHere && !outOfSync.value
                if (!isLive) live.pick(stationId, track) else if (!inSync) live.join(stationId)
            },
            onLike = {
                when {
                    !voting.signedIn -> voting.showAccount = true
                    !extras.liking -> scope.launch { like(ymix, stationId, extras, source.state.value.station, log, say) }
                }
            },
            plays = plays,
            openedPlays = openedPlays,
        )
    }
    val isHost by remember(ui) { derivedStateOf { ui.accountId.value.let { id -> id != null && ui.station?.creator?.userId == id } } }
    val host = remember(page) { StationHost(stationId, ymix, voting, scope, log, say) }
    val hosting = host.takeIf { isHost }
    if (hosting != null) HostRefresh(hosting, ui, ymix)
    LaunchedEffect(ui) {
        snapshotFlow { ui.now }.collect { now ->
            if (now != null && plays.none { it.seq == now.seq }) {
                plays += now
                if (plays.size > MAX_CHAT_PLAYS) plays.removeAt(0)
            }
        }
    }

    val chatTab = rememberSaveable(stationId) { mutableStateOf(false) }
    var size by rememberScreenSize()
    val layout = stationLayout(size)
    val viewer = remember { Any() }
    val bothPanels = layout == StationLayout.ThreeColumns
    val showsUpNext = bothPanels || !chatTab.value
    val showsChat = bothPanels || chatTab.value
    // On both rooms, for this station only: the played room's join to it then carries the view already.
    LaunchedEffect(source, viewer, started, showsUpNext, showsChat) {
        for (target in listOf(room, preview)) target.view(viewer, chart = false, chat = started && showsChat, playlist = started && showsUpNext, roomId = stationId)
    }
    DisposableEffect(source, viewer) {
        onDispose { for (target in listOf(room, preview)) target.view(viewer, chart = false, chat = false) }
    }
    LaunchedEffect(source, live) {
        snapshotFlow { lifecycle.isAtLeast(Lifecycle.State.STARTED) && source.playedHere }.collectLatest { onScreen -> if (onScreen) live.holdOnScreen() }
    }
    LaunchedEffect(source, ymix) {
        snapshotFlow { lifecycle.isAtLeast(Lifecycle.State.STARTED) && source.previewWanted }.collectLatest { wanted -> if (wanted) ymix.holdPreview(stationId) }
    }

    val copies = remember(ymix, scope, log) { ymix.stationsUi.copies(scope, log) { say(it) } }
    val menu = StationMenuItems(copies, stationId, LocalYtPlaylistActions.current, onDownload)
    ReplaceAppBar(enabled = true) { StationBar(ui, onBack, hosting, menu) }
    val density = LocalDensity.current
    Column(Modifier.fillMaxSize().background(DesignColors.Surface).onSizeChanged { size = with(density) { it.toSize().toDpSize() } }) {
        ReconnectingBar(reconnecting = ui.reconnecting)
        Box(Modifier.weight(1f).fillMaxWidth()) {
            StationContent(ui, layout, chatTab, hosting)
        }
    }
    if (hosting != null) HostDialogs(hosting, ui)
}

private suspend fun like(ymix: YmixServices, stationId: String, extras: StationExtras, live: YmixStation?, log: Logger?, say: (String) -> Unit) {
    val was = extras.liked
    val atVer = (live?.takeIf { it.id == stationId } ?: extras.detail)?.ver ?: 0L
    extras.liking = true
    extras.liked = !was
    try {
        val answer = if (was) ymix.stations.unlike(stationId) else ymix.stations.like(stationId)
        extras.liked = answer.liked
        extras.answeredLikes = atVer to answer.likes
    } catch (cancelled: CancellationException) {
        extras.liked = was
        throw cancelled
    } catch (error: Exception) {
        extras.liked = was
        log?.captureUnlessEnvironmental(error, "ymix: station like failed")
        say(ymixErrorText(error).load())
    } finally {
        extras.liking = false
    }
}

/** What the station screen keeps beside the room's state: the account's like, and the service's word on the station. */
@Stable
internal class StationExtras {
    var liked by mutableStateOf(false)

    /** The count a like or unlike answered, and the station's ver it answered on: shown until a newer ver comes. */
    var answeredLikes by mutableStateOf<Pair<Long, Int>?>(null)
    var liking by mutableStateOf(false)
    var detail by mutableStateOf<YmixStation?>(null)

    /** The service doesn't know the station. */
    var missing by mutableStateOf(false)

    fun likes(station: YmixStation): Int = answeredLikes?.takeIf { station.ver <= it.first }?.second ?: station.likes
}

/**
 * Which room a station screen shows: [room], the played one, once it holds the station's state (or is on the station
 * and the preview hasn't loaded it); else [preview], held on the station while [previewWanted]. Pressing play moves
 * [room] to the station while the preview's state stays on screen, until [room]'s own `state` hands over.
 */
@Stable
internal class StationSource(
    val stationId: String,
    private val room: YmixRoom,
    private val preview: YmixRoom,
    private val roomState: State<YmixRoomState>,
    private val previewState: State<YmixRoomState>,
) {
    /** The played room is on the station. */
    val playedHere: Boolean by stationField { roomState.value.roomId == stationId }
    val showsPlayed: Boolean by stationField { showsPlayedRoom(stationId, roomState.value, previewState.value) }

    /** The preview is needed: the played room is elsewhere, or is joining the station the preview already has. */
    val previewWanted: Boolean by stationField {
        !playedHere || (!roomState.value.loaded && previewState.value.roomId == stationId)
    }
    val shown: YmixRoom get() = if (showsPlayed) room else preview
    val state: State<YmixRoomState> = stationField { if (showsPlayed) roomState.value else previewState.value }

    /** What this install reported through either room: still hidden after the hand-over. */
    val reported: Set<Long> by stationField { roomState.value.reported + previewState.value.reported }
}

/** The played room once it has [stationId]'s state, or while it is joining it and the preview has none; else the preview. */
internal fun showsPlayedRoom(stationId: String, played: YmixRoomState, preview: YmixRoomState): Boolean =
    played.roomId == stationId && (played.loaded || !(preview.roomId == stationId && preview.loaded))

/**
 * The station screen's state, one derived value per field so a change recomposes only what reads it: the shown room's
 * ([StationSource]) while it watches [stationId], else what the opener knew ([seed]) or the service said
 * ([StationExtras.detail]).
 */
@Stable
internal class StationUi(
    val stationId: String,
    private val source: StationSource,
    val player: Player,
    /** The account's own `me` ([YmixRoom.me]): purchases and station calls answer it on the played room. */
    private val accountMe: State<YmixMe?>,
    private val seed: YmixStation?,
    val extras: StationExtras,
    val clock: YmixClock,
    private val failure: State<LiveFailure?>,
    private val following: State<Boolean>,
    /** The player follows a station on its own way: this one's "ymix sync" shows while [followingHere]. */
    val outOfSync: State<Boolean>,
    private val playing: State<String?>,
    val accountId: State<Long?>,
    private val playedActions: YmixActions,
    val onSignIn: () -> Unit,
    val onStore: (() -> Unit)?,
    val onStart: () -> Unit,
    val onSync: () -> Unit,
    /** A song of this station plays for this listener alone, out of sync; the live one in sync. */
    val onPick: (YmixTrack) -> Unit,
    val onLike: () -> Unit,
    /** The plays this screen saw start, oldest first: the chat shows each where it began. */
    val plays: List<YmixPlay>,
    /** The folded runs of plays the reader opened, by their first play's seq. */
    val openedPlays: MutableSet<Long>,
) {
    private val shown: State<YmixRoomState> get() = source.state

    /** The player plays this station: no play button, "ymix sync" while out of sync. */
    val followingHere: Boolean by stationField { following.value && source.playedHere }

    /** Chat, reports and blocks go to the room on screen. */
    val actions: YmixActions by stationField {
        val target = source.shown
        if (target === playedActions.room) {
            playedActions
        } else {
            YmixActions(target, playedActions.accounts, playedActions.log, playedActions.solveCaptcha, playedActions.say)
        }
    }
    val onRetry: () -> Unit = { source.shown.retryNow() }
    val liveHere: Boolean by stationField { shown.value.roomId == stationId }
    val station: YmixStation? by stationField { shown.value.station?.takeIf { liveHere && it.id == stationId } ?: extras.detail ?: seed }
    val loaded: Boolean by stationField { liveHere && shown.value.loaded }
    val connection: YmixConnection by stationField { if (liveHere) shown.value.connection else YmixConnection.CONNECTING }
    val reconnecting: Boolean by stationField { loaded && shown.value.connection == YmixConnection.RECONNECTING }
    val retryAt: Long? by stationField { shown.value.retryAt }
    val failureCode: String? by stationField { shown.value.failure }
    val now: YmixPlay? by stationField { shown.value.playingAt(clock.now)?.takeIf { liveHere } }
    val listeners: Int? by stationField { if (loaded) shown.value.listeners else null }

    /** The player's failure on the play on now, while it is on. */
    val cantPlay: LiveFailure? by stationField { failure.value?.takeIf { failed -> failed.roomId == stationId && failed.seq == now?.seq } }
    val offAir: Boolean by stationField { loaded && now == null && station?.onAir == false }
    val missing: Boolean by stationField { (liveHere && shown.value.error == "unknown_room") || extras.missing }
    val likes: Int? by stationField { station?.let(extras::likes) }
    val playlist: YmixPlaylist? by stationField { shown.value.playlist?.takeIf { liveHere } }

    /** The song on for everyone, and the one the player is on when it plays this station. */
    val liveVideoId: String? by stationField { now?.videoId }
    val nextVideoId: String? by stationField { shown.value.next?.videoId?.takeIf { liveHere } }
    val playingVideoId: String? by stationField { playing.value }
    val chat by stationField { if (liveHere) shown.value.chat else emptyList() }
    val reported: Set<Long> by stationField { source.reported }
    val me: YmixMe? by stationField { newerMe(shown.value.me, accountMe.value) }
    val chatEntries: State<List<ChatEntry>> = derivedStateOf { foldPlays(chatEntries(chat, now?.seq, plays), openedPlays) }
}

private fun <T> stationField(calculation: () -> T): State<T> = derivedStateOf(structuralEqualityPolicy(), calculation)

private fun newerMe(held: YmixMe?, other: YmixMe?): YmixMe? = if (held == null || (other != null && other.ver > held.ver)) other else held

/**
 * Save as YouTube playlist (where the app has YouTube playlists) and Download (where it downloads) for [stationId], the
 * station's ⋮ for anyone.
 */
internal class StationMenuItems(val copies: StationCopies, val stationId: String, val playlists: YtPlaylistActions?, val onDownload: ((String, Pager) -> Unit)?) {
    val any: Boolean get() = playlists != null || onDownload != null
}

@Composable
internal fun StationMenuEntries(menu: StationMenuItems, close: () -> Unit) {
    menu.playlists?.let { actions ->
        DropdownMenuItem(
            text = { Text(stringResource(Res.string.ymix_save_as_yt_playlist)) },
            onClick = {
                close()
                menu.copies.saveAsPlaylist(menu.stationId, actions)
            },
        )
    }
    menu.onDownload?.let { open ->
        DropdownMenuItem(
            text = { Text(stringResource(Res.string.download_action)) },
            onClick = {
                close()
                menu.copies.download(menu.stationId, open)
            },
        )
    }
}

/** The ⋮, a spinner while the station's videos are read for [menu]. */
@Composable
internal fun StationMenuButton(menu: StationMenuItems?, onOpen: () -> Unit) {
    if (menu?.copies?.reading == true) {
        Box(Modifier.size(StationMetrics.MenuHit), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(Modifier.size(StationMetrics.MenuSpinner), color = DesignColors.InkMuted, strokeWidth = 2.dp)
        }
    } else {
        ActionIcon(Icons.Default.MoreVert, stringResource(Res.string.cd_more), hitSize = StationMetrics.MenuHit, onClick = onOpen)
    }
}

@Composable
private fun StationMenu(menu: StationMenuItems) {
    Box {
        var open by remember { mutableStateOf(false) }
        StationMenuButton(menu) { open = true }
        DropdownMenu(open, onDismissRequest = { open = false }) { StationMenuEntries(menu) { open = false } }
    }
}

/** The station's title and creator, its like, and back; to its [host], that it is theirs and its menu. */
@Composable
internal fun StationBar(ui: StationUi, onBack: () -> Unit, host: StationHost? = null, menu: StationMenuItems? = null) {
    AppBarRow {
        ActionIcon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(Res.string.cd_back), onClick = onBack)
        val station = ui.station
        Column(Modifier.weight(1f)) {
            Text(
                station?.title.orEmpty(),
                style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.Bold, color = DesignColors.Ink),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.semantics { heading() },
            )
            when {
                host != null -> HostBarLine(onAir = station?.onAir == true)
                station != null -> CreatorLine(station)
            }
        }
        if (host != null) {
            HostMenu(host, station, menu)
        } else {
            ui.likes?.let { LikeButton(ui.extras.liked, it, ui.onLike) }
            if (menu != null && menu.any) StationMenu(menu) else Spacer(Modifier.size(DesignSpacing.Space4))
        }
    }
}

@Composable
private fun LikeButton(liked: Boolean, likes: Int, onClick: () -> Unit) {
    val label = stringResource(if (liked) Res.string.ymix_unlike else Res.string.ymix_like)
    Row(
        Modifier.height(StationMetrics.LikeHeight).focusClip(RoundedCornerShape(50)).background(DesignColors.FieldPill)
            .clickable(role = Role.Button, onClick = onClick).a11yActionLabel(label)
            .padding(start = DesignSpacing.Space8 + DesignSpacing.Space4, end = DesignSpacing.Space16),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2),
    ) {
        Icon(
            if (liked) Icons.Default.Favorite else Icons.Outlined.FavoriteBorder,
            null,
            Modifier.size(StationMetrics.ChipIcon + DesignSpacing.Space4),
            tint = if (liked) YmixAccentInk else DesignColors.InkStrong,
        )
        Text(
            compactCount(likes),
            style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong, fontFeatureSettings = "tnum"),
            maxLines = 1,
        )
    }
}

/** The screen under the bar in its [layout]; the station gone or off air instead when it is. */
@Composable
internal fun StationContent(ui: StationUi, layout: StationLayout, chatTab: MutableState<Boolean>, host: StationHost? = null) {
    when {
        ui.missing -> ListMessage(stringResource(Res.string.ymix_error_unknown_station), onRetry = null)
        ui.offAir -> OffAirStation(ui, host)
        else -> when (layout) {
            StationLayout.Portrait -> PortraitStation(ui, chatTab, host)
            StationLayout.Landscape -> LandscapeStation(ui, chatTab, host)
            StationLayout.PlayerTabs -> ColumnsStation(ui, chatTab, host, three = false)
            StationLayout.ThreeColumns -> ColumnsStation(ui, chatTab, host, three = true)
        }
    }
}

/**
 * Phone portrait (F-phone-portrait*.dc.html): the radio card, the creator's strip under it, over the pinned Up next |
 * Chat tabs and the tab's list. The card is a collapsing header: every scroll a finger or fling makes, in either
 * direction, moves it first, and the list takes the rest; the app's own scrolls (the chat opening on its newest line)
 * leave it alone. The keyboard over the chat hides the card. Each tab keeps its own scroll position.
 */
@Composable
private fun PortraitStation(ui: StationUi, chatTab: MutableState<Boolean>, host: StationHost?) {
    val chat = chatTab.value
    val upNextList = rememberUpNextListState()
    val chatLines = rememberLazyListState()
    var cardPx by remember { mutableIntStateOf(0) }
    val collapse = rememberSaveable { mutableFloatStateOf(0f) }
    val typing = chat && keyboardOpen()
    val typed by animateFloatAsState(if (typing) 1f else 0f)
    val currentTyping by rememberUpdatedState(typing)
    val collapseBy: (Float) -> Float = remember {
        { delta ->
            if (currentTyping) {
                0f
            } else {
                val max = cardPx.toFloat()
                val held = collapse.floatValue.coerceAtMost(max)
                val next = (held - delta).coerceIn(0f, max)
                collapse.floatValue = next
                held - next
            }
        }
    }
    val header = remember(collapseBy) {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset = Offset(0f, collapseBy(available.y))
        }
    }
    val headerDrag = rememberScrollableState(collapseBy)
    val pinned by remember { derivedStateOf { cardPx > 0 && (typed == 1f || collapse.floatValue >= cardPx) } }
    val density = LocalDensity.current
    // Too little chat under the card: the card collapses, after the tab's first frame measured the chat.
    LaunchedEffect(chat) {
        if (!chat) return@LaunchedEffect
        withFrameNanos { }
        if (chatLines.layoutInfo.viewportSize.height < with(density) { StationMetrics.PortraitChatMinShown.roundToPx() }) {
            animate(collapse.floatValue, cardPx.toFloat()) { value, _ -> collapse.floatValue = value }
        }
    }
    Column(Modifier.fillMaxSize().nestedScroll(header)) {
        Column(Modifier.fillMaxWidth().scrollable(headerDrag, Orientation.Vertical)) {
            Box(
                Modifier.fillMaxWidth().clipToBounds().layout { measurable, constraints ->
                    val placeable = measurable.measure(constraints.copy(minHeight = 0, maxHeight = Constraints.Infinity))
                    val shown = ((placeable.height - collapse.floatValue).coerceAtLeast(0f) * (1f - typed)).roundToInt()
                    layout(placeable.width, shown) { placeable.place(0, shown - placeable.height) }
                },
            ) {
                Column(
                    Modifier.onSizeChanged { cardPx = it.height }
                        .padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space8, bottom = StationMetrics.CardGap),
                    verticalArrangement = Arrangement.spacedBy(StationMetrics.CardGap),
                ) {
                    RadioCard(ui, Modifier)
                    if (host != null) HostStrip(ui, host, Modifier, card = false)
                }
            }
            PinnedHeader(pinned) {
                StationTabs(chatTab, Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space4))
            }
        }
        TabPanel(ui, chat, upNextList, chatLines, StationMetrics.RowThumbWidth, host)
        Spacer(Modifier.height(LocalMiniPlayerInset.current))
    }
}

/** The sticky tabs: the screen's ground, and a divider with a soft shadow once they pin under the app bar. */
@Composable
private fun PinnedHeader(pinned: Boolean, content: @Composable ColumnScope.() -> Unit) {
    val divider = DesignColors.Divider
    Column(
        Modifier.fillMaxWidth()
            .drawWithContent {
                drawContent()
                if (pinned) {
                    drawRect(divider, topLeft = Offset(0f, size.height - 1.dp.toPx()), size = Size(size.width, 1.dp.toPx()))
                    drawRect(
                        brush = Brush.verticalGradient(*elevationShadowStops(1f), startY = size.height, endY = size.height + StationMetrics.PinnedShadow.toPx()),
                        topLeft = Offset(0f, size.height),
                        size = Size(size.width, StationMetrics.PinnedShadow.toPx()),
                    )
                }
            }
            .background(DesignColors.Surface)
            .padding(bottom = DesignSpacing.Space4),
        content = content,
    )
}

/**
 * A short wide window, a phone in landscape at any width (F-phone-landscape.dc.html): the player on the left
 * ([StationMetrics.LandscapePlayerShare] of the width), the player column from [StationMetrics.LandscapeColumnFrom] of
 * height, else the phone's radio card with its art scaled to fit; Up next | Chat and the tab's list on the right. It
 * ends above the mini player, and takes the whole page when there is none.
 */
@Composable
private fun LandscapeStation(ui: StationUi, chatTab: MutableState<Boolean>, host: StationHost?) {
    val upNextList = rememberUpNextListState()
    val chatLines = rememberLazyListState()
    BoxWithConstraints(Modifier.fillMaxSize().padding(bottom = LocalMiniPlayerInset.current)) {
        val playerWidth = maxWidth * StationMetrics.LandscapePlayerShare
        val art = ((playerWidth - DesignSpacing.Space16 * 4) * 0.4f).coerceIn(StationMetrics.RadioArtLandscapeMin, StationMetrics.RadioArtPhone)
        val column = maxHeight >= StationMetrics.LandscapeColumnFrom
        Row(Modifier.fillMaxSize()) {
            PlayerSide(ui, host, Modifier.width(playerWidth).padding(start = DesignSpacing.Space16, top = DesignSpacing.Space4, bottom = DesignSpacing.Space8)) {
                if (column) {
                    RadioColumn(ui, StationMetrics.RadioArt, Modifier.fillMaxSize())
                } else {
                    BoxWithConstraints(Modifier.fillMaxSize()) {
                        val side = maxHeight
                        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                            RadioCard(ui, Modifier.heightIn(min = side), art = art, narrow = playerWidth < StationMetrics.LandscapeArtFrom)
                        }
                    }
                }
            }
            Column(Modifier.weight(1f).fillMaxHeight().padding(start = DesignSpacing.Space16, end = DesignSpacing.Space8)) {
                StationTabs(chatTab, Modifier.padding(top = DesignSpacing.Space4, bottom = DesignSpacing.Space4), compact = true)
                TabPanel(ui, chatTab.value, upNextList, chatLines, StationMetrics.RowThumbWidth, host)
            }
        }
    }
}

/**
 * From [StationMetrics.PlayerTabsFrom] (F-tablet-landscape*.dc.html, F-desktop.dc.html): the player column (the radio
 * art centred over its title) beside Up next | Chat tabs, or from [StationMetrics.ThreeColumnsFrom] beside Up
 * next and Chat, weighted 1 : 1.3 : 1.4.
 */
@Composable
private fun ColumnsStation(ui: StationUi, chatTab: MutableState<Boolean>, host: StationHost?, three: Boolean) {
    val upNextList = rememberUpNextListState()
    val chatLines = rememberLazyListState()
    BoxWithConstraints(Modifier.fillMaxSize().background(DesignColors.SurfaceDim)) {
        val window = LocalWindowInfo.current.containerSize.width.let { with(LocalDensity.current) { it.toDp() } }
        val art = if (window >= StationMetrics.RadioArtLargeFrom) StationMetrics.RadioArtLarge else StationMetrics.RadioArt
        val available = maxWidth
        Row(
            Modifier.fillMaxSize()
                .padding(start = DesignSpacing.MarginExpanded, end = DesignSpacing.MarginExpanded, top = DesignSpacing.MarginExpanded)
                .padding(bottom = DesignSpacing.MarginExpanded + LocalMiniPlayerInset.current),
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.MarginExpanded),
        ) {
            if (three) {
                PlayerSide(ui, host, Modifier.weight(1f)) { RadioColumn(ui, art, Modifier.fillMaxSize()) }
                Panel(stringResource(Res.string.ymix_tab_up_next), Modifier.weight(1.3f)) {
                    UpNextPanel(ui, upNextList, StationMetrics.WideRowThumbWidth, host)
                }
                Panel(stringResource(Res.string.ymix_tab_chat), Modifier.weight(1.4f)) { ChatPanel(ui, chatLines) }
            } else {
                val playerWidth = minOf(StationMetrics.PlayerColumnWidth, (available - DesignSpacing.MarginExpanded * 3) * StationMetrics.PlayerColumnShare)
                PlayerSide(ui, host, Modifier.width(playerWidth)) { RadioColumn(ui, art, Modifier.fillMaxSize()) }
                Panel(null, Modifier.weight(1f)) {
                    StationTabs(
                        chatTab,
                        Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space16, bottom = DesignSpacing.Space4)
                            .widthIn(max = StationMetrics.PanelTabsWidth),
                    )
                    TabPanel(ui, chatTab.value, upNextList, chatLines, StationMetrics.WideRowThumbWidth, host)
                }
            }
        }
    }
}

@Composable
private fun Panel(title: String?, modifier: Modifier, content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(StationMetrics.PanelCorner)
    Column(modifier.fillMaxHeight().clip(shape).background(DesignColors.Surface).border(1.dp, DesignColors.Divider, shape)) {
        title?.let {
            Text(
                it,
                style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong),
                modifier = Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space16, bottom = DesignSpacing.Space4)
                    .semantics { heading() },
            )
        }
        content()
    }
}

/** The player's place: [content] over the creator's strip. */
@Composable
private fun PlayerSide(ui: StationUi, host: StationHost?, modifier: Modifier, content: @Composable () -> Unit) {
    Column(modifier.fillMaxHeight(), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16)) {
        Box(Modifier.weight(1f).fillMaxWidth()) { content() }
        if (host != null) HostStrip(ui, host, Modifier, card = true)
    }
}

@Composable
private fun StationTabs(chatTab: MutableState<Boolean>, modifier: Modifier, compact: Boolean = false) {
    Tabs(chatTab.value, { chatTab.value = it }, modifier, compact = compact, labels = Res.string.ymix_tab_up_next to Res.string.ymix_tab_chat)
}

@Composable
private fun ColumnScope.TabPanel(ui: StationUi, chat: Boolean, upNextList: UpNextListState, chatLines: LazyListState, thumbWidth: Dp, host: StationHost?) {
    if (chat) ChatPanel(ui, chatLines) else UpNextPanel(ui, upNextList, thumbWidth, host)
}

@Composable
private fun ColumnScope.UpNextPanel(ui: StationUi, list: UpNextListState, thumbWidth: Dp, host: StationHost?) {
    UpNextList(ui, list, thumbWidth, Modifier.weight(1f).fillMaxWidth(), host)
}

@Composable
private fun ColumnScope.ChatPanel(ui: StationUi, list: LazyListState) {
    StationChatList(ui, list, Modifier.weight(1f).fillMaxWidth())
    if (ui.loaded) StationChatFooter(ui)
}

/**
 * The phone's radio card: the art beside the title, the artist and the station's likes, the progress and the listener
 * count. [narrow] (a narrow landscape player side) drops the art and the ambience.
 */
@Composable
private fun RadioCard(ui: StationUi, modifier: Modifier, art: Dp = StationMetrics.RadioArtPhone, narrow: Boolean = false) {
    val now = ui.now
    val shape = RoundedCornerShape(StationMetrics.RadioCorner)
    Box(modifier.fillMaxWidth().clip(shape).background(VideoGround), contentAlignment = Alignment.CenterStart) {
        if (now == null || !ui.loaded) {
            Box(Modifier.fillMaxWidth().heightIn(min = art), contentAlignment = Alignment.Center) { RadioStatus(ui) }
            return@Box
        }
        val anchor = remember { AmbienceAnchor(StationMetrics.RadioCorner) }
        val space = DesignSpacing.Space16
        RadioBackdrop(ui, now.videoId, anchor, AMBIENCE_PHONE_STRENGTH, ambience = !narrow)
        Row(Modifier.padding(space), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(space)) {
            if (!narrow) RadioArt(now.videoId, art, anchor)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
                RadioTitle(now, ui.likes, titleSize = 20.sp, artistSize = 14.sp, likesSize = 12.sp, center = false)
                RadioProgress(now, ui.clock, Modifier.padding(top = DesignSpacing.Space8))
                ui.listeners?.let { ListeningLine(it) }
            }
        }
        CardOverlay(ui, shape, art.takeIf { !narrow })
    }
}

/** The player column: the listener count in its corner, the radio art centred and the title under it. */
@Composable
private fun RadioColumn(ui: StationUi, art: Dp, modifier: Modifier) {
    val now = ui.now
    val shape = RoundedCornerShape(StationMetrics.PanelCorner)
    Box(modifier.clip(shape).background(VideoGround)) {
        if (now == null || !ui.loaded) {
            Box(Modifier.matchParentSize(), contentAlignment = Alignment.Center) { RadioStatus(ui) }
            return@Box
        }
        val anchor = remember { AmbienceAnchor(StationMetrics.RadioCorner) }
        RadioBackdrop(ui, now.videoId, anchor)
        BoxWithConstraints(Modifier.matchParentSize().padding(DesignSpacing.Space16), contentAlignment = Alignment.Center) {
            val side = minOf(art, maxWidth, maxHeight * 0.5f)
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16)) {
                RadioArt(now.videoId, side, anchor)
                RadioTitle(now, ui.likes, titleSize = if (art == StationMetrics.RadioArtLarge) 26.sp else 24.sp, artistSize = 15.sp, likesSize = 13.sp, center = true)
                RadioProgress(now, ui.clock, Modifier.width(side))
            }
        }
        ui.listeners?.let { ListeningBadge(it, Modifier.align(Alignment.TopStart).padding(DesignSpacing.Space16)) }
        CardOverlay(ui, shape)
    }
}

/** The station's picture before it plays: joining it, offline with Try again, failed, or waiting for its next play. */
@Composable
private fun RadioStatus(ui: StationUi) {
    val failureCode = ui.failureCode
    when {
        !ui.loaded && ui.connection == YmixConnection.FAILED && failureCode != null -> FailedStatus(failureCode, ui.onRetry)
        !ui.loaded && ui.connection == YmixConnection.OFFLINE -> OfflineStatus(ui.retryAt, ui.clock, ui.onRetry)
        !ui.loaded -> JoiningStatus(ui.station?.title.orEmpty())
        else -> ListSpinner()
    }
}

/**
 * Over the whole card, clipped to [shape], while the station doesn't play here as it plays for everyone: why the player
 * can't play it, the play button while the player doesn't follow it, or "ymix sync" while out of sync. The button stands
 * in the card's middle, or over its art where that is beside the text: [artBeside] wide at the card's start.
 */
@Composable
private fun BoxScope.CardOverlay(ui: StationUi, shape: Shape, artBeside: Dp? = null) {
    val cantPlay = ui.cantPlay
    val alignment = if (artBeside == null) Alignment.Center else Alignment.CenterStart
    val place = if (artBeside == null) Modifier else Modifier.padding(start = DesignSpacing.Space4).width(artBeside + (DesignSpacing.Space16 - DesignSpacing.Space4) * 2)
    when {
        cantPlay != null -> CantPlayOverlay(cantPlay.error)
        !ui.followingHere -> JoinOverlay(ui.onStart, shape, alignment, place)
        // A tap anywhere syncs; the button inside is the one focus stop and the one the screen reader names.
        ui.outOfSync.value -> Box(
            Modifier.matchParentSize().background(Color.Black.copy(alpha = StationMetrics.Scrim)).pointerInput(ui) { detectTapGestures { ui.onSync() } },
            contentAlignment = alignment,
        ) {
            Box(place, contentAlignment = Alignment.Center) { YmixSyncButton(ui.onSync, stacked = artBeside != null) }
        }
    }
}

/** Over the picture of a play the player can't play here: that, and why; the next one's `now` brings the station back. */
@Composable
internal fun BoxScope.CantPlayOverlay(error: PlayerError) {
    Box(Modifier.matchParentSize().background(Color.Black.copy(alpha = StationMetrics.CantPlayDim)), contentAlignment = Alignment.Center) {
        Column(
            Modifier.padding(DesignSpacing.Space16),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
        ) {
            Icon(Icons.Outlined.Block, null, Modifier.size(StationMetrics.StateIcon - DesignSpacing.Space4), tint = CantPlayOnPicture)
            Text(
                stringResource(Res.string.ymix_cant_play_title),
                style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Color.White, textAlign = TextAlign.Center),
                modifier = Modifier.padding(top = DesignSpacing.Space4),
            )
            Text(
                playerErrorText(error).resolve(),
                style = TextStyle(fontSize = 13.sp, color = Color.White.copy(alpha = 0.72f), textAlign = TextAlign.Center),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** Behind the art: the thumbnail blurred and dimmed, with [YmixAmbience] over it while the station plays here. */
@Composable
private fun BoxScope.RadioBackdrop(ui: StationUi, videoId: String, anchor: AmbienceAnchor, strength: Float = 1f, ambience: Boolean = true) {
    Box(Modifier.matchParentSize().blur(StationMetrics.BackdropBlur)) { ArtImage(ymixThumbnailUrl(videoId), RectangleShape) }
    Box(Modifier.matchParentSize().background(Color.Black.copy(alpha = StationMetrics.BackdropDim)))
    if (ambience && ui.followingHere && !ui.outOfSync.value) YmixAmbience(ui.player, ymixThumbnailUrl(videoId), anchor, Modifier.matchParentSize(), strength)
}

@Composable
private fun RadioArt(videoId: String, side: Dp, anchor: AmbienceAnchor) {
    val shape = RoundedCornerShape(StationMetrics.RadioCorner)
    Box(
        Modifier.size(side).ambienceArt(anchor).shadow(StationMetrics.ArtShadow, shape).clip(shape).background(VideoGround),
        contentAlignment = Alignment.Center,
    ) {
        ArtImage(ymixThumbnailUrl(videoId), shape)
    }
}

@Composable
private fun RadioTitle(now: YmixPlay, likes: Int?, titleSize: TextUnit, artistSize: TextUnit, likesSize: TextUnit, center: Boolean) {
    val align = if (center) TextAlign.Center else TextAlign.Start
    Column(horizontalAlignment = if (center) Alignment.CenterHorizontally else Alignment.Start) {
        Text(
            now.title,
            style = TextStyle(fontSize = titleSize, fontWeight = FontWeight.ExtraBold, color = Color.White, textAlign = align),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        val liked = likes?.let { stringResource(Res.string.ymix_station_likes, compactCount(it)) }
        if (now.channel.isNotEmpty() || liked != null) {
            // The likes stay whole; the channel gives way with an ellipsis.
            Row(
                Modifier.padding(top = DesignSpacing.Space4),
                horizontalArrangement = if (center) Arrangement.Center else Arrangement.Start,
            ) {
                if (now.channel.isNotEmpty()) {
                    Text(
                        now.channel,
                        style = TextStyle(fontSize = artistSize, color = Color.White.copy(alpha = 0.78f)),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false).alignByBaseline(),
                    )
                }
                if (liked != null) {
                    Text(
                        if (now.channel.isNotEmpty()) " · $liked" else liked,
                        style = TextStyle(fontSize = likesSize, color = Color.White.copy(alpha = 0.6f)),
                        maxLines = 1,
                        modifier = Modifier.alignByBaseline(),
                    )
                }
            }
        }
    }
}

@Composable
private fun RadioProgress(now: YmixPlay, clock: YmixClock, modifier: Modifier) {
    val serverNow = clock.now
    MediaLtr {
        Column(modifier) {
            Box(Modifier.fillMaxWidth().height(StationMetrics.RadioProgressHeight).clip(CircleShape).background(Color.White.copy(alpha = 0.15f))) {
                Box(Modifier.fillMaxWidth(playedFraction(now, serverNow)).fillMaxHeight().clip(CircleShape).background(YmixAccent))
            }
            Row(Modifier.fillMaxWidth().padding(top = DesignSpacing.Space4)) {
                val time = TextStyle(fontSize = 12.sp, color = Color.White.copy(alpha = 0.6f), fontFeatureSettings = "tnum")
                Text(clockLabel((serverNow - now.startsAt).coerceIn(0, now.playableMs)), style = time, modifier = Modifier.weight(1f))
                Text(clockLabel(now.playableMs), style = time)
            }
        }
    }
}

/** "• 1,204 listening" as a line of the phone's radio card, under the progress. */
@Composable
private fun ListeningLine(listeners: Int) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        YmixLiveDot(YmixAccentOnPicture)
        ChipText(
            stringResource(Res.string.ymix_listening, formatCount(listeners)),
            TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Medium, color = Color.White.copy(alpha = 0.78f)),
        )
    }
}

/** Up next's scroll position. It opens on the song playing; from then on it is the reader's. */
@Stable
internal class UpNextListState {
    val rows = LazyListState()
    private var opened = false
    private var head: String? = null

    /** Before the list's first layout: [index] near its top, the song before it over it. */
    fun openAt(index: Int) {
        if (opened || index < 0) return
        opened = true
        rows.requestScrollToItem(maxOf(index - 1, 0))
    }

    /** Row [index] is song [videoId] from now. A list at its top stays there: by its keys it would go with the song that left. */
    fun headIs(videoId: String?, index: Int) {
        val turned = head != null && videoId != head
        head = videoId
        if (turned && rows.firstVisibleItemIndex <= index) rows.requestScrollToItem(rows.firstVisibleItemIndex, rows.firstVisibleItemScrollOffset)
    }
}

@Composable
internal fun rememberUpNextListState(): UpNextListState = remember { UpNextListState() }

/**
 * [list] opens on row [playing], the song [playingVideoId], and keeps it in view as the song changes; its songs start
 * at row [first] with [head].
 */
@Composable
internal fun FollowPlayingRow(list: UpNextListState, playing: Int, playingVideoId: String?, head: String?, first: Int = 0) {
    SideEffect {
        list.openAt(playing)
        list.headIs(head, first)
    }
    FollowCurrentQueueItem(list.rows, playing, song = playingVideoId)
}

/** Up next: the station's playlist from the song on for everyone on ([liveFirst]), without start times; to the station's [host], [HostUpNextList]. */
@Composable
private fun UpNextList(ui: StationUi, list: UpNextListState, thumbWidth: Dp, modifier: Modifier, host: StationHost?) {
    if (host != null) {
        HostUpNextList(ui, host, list, thumbWidth, modifier)
        return
    }
    val playlist = ui.playlist?.items
    if (!ui.loaded || playlist == null) {
        Box(modifier, contentAlignment = Alignment.Center) { RoomStatusMark(ui.connection) }
        return
    }
    val live = ui.liveVideoId
    val next = ui.nextVideoId
    val tracks = remember(playlist, live, next) { playlist.liveFirst(live, next) { it.videoId } }
    val playing = ui.playingVideoId ?: live
    FollowPlayingRow(list, remember(tracks, playing) { tracks.indexOfFirst { it.videoId == playing } }, playing, tracks.firstOrNull()?.videoId)
    LazyColumn(modifier, state = list.rows, contentPadding = PaddingValues(vertical = DesignSpacing.Space4)) {
        itemsIndexed(tracks, key = { _, track -> track.videoId }) { index, track ->
            Column {
                StationRowHeading(index, startsLive = tracks.first().videoId == live)
                UpNextItem(ui, track, thumbWidth, onClick = { ui.onPick(track) })
            }
        }
    }
}

/**
 * [track] of the station's playlist, looking as a row of the player's queue does: its length before its channel, the
 * song the player is on in accent. The one on for everyone is amber when it can't play here, and takes no tap. [below]
 * goes under its lines, [trailing] at the end of every other row; [onClick] null takes no tap.
 */
@Composable
internal fun UpNextItem(
    ui: StationUi,
    track: YmixTrack,
    thumbWidth: Dp,
    onClick: (() -> Unit)?,
    thumbAlpha: Float = 1f,
    below: @Composable () -> Unit = {},
    trailing: @Composable () -> Unit = {},
) {
    val subtitle = lengthAndChannel(track.channel, track.durationMs)
    val current = track.videoId == ui.playingVideoId
    val live = track.videoId == ui.liveVideoId
    val cantPlay = live && ui.cantPlay != null
    val playLabel = stringResource(Res.string.cd_play)
    Row(
        Modifier.fillMaxWidth()
            .then(if (cantPlay) Modifier.background(CantPlaySoft) else if (current) Modifier.background(DesignColors.Accent.copy(alpha = 0.1f)) else Modifier)
            .then(if (onClick != null && !cantPlay) Modifier.clickable(role = Role.Button, onClickLabel = playLabel, onClick = onClick) else Modifier)
            .padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space8 - DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(StationMetrics.CardGap),
    ) {
        Box(Modifier.alpha(thumbAlpha)) { WideVideoThumb(track.videoId, thumbWidth) }
        Column(Modifier.weight(1f)) {
            Text(
                track.title,
                style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = if (current) DesignColors.Accent else DesignColors.InkStrong),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (cantPlay || subtitle.isNotEmpty()) {
                val line = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft)
                Text(
                    if (cantPlay) stringResource(Res.string.ymix_cant_play_here) else subtitle,
                    style = if (cantPlay) line.copy(fontWeight = FontWeight.Bold, color = CantPlayInk) else line,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            below()
        }
        if (!live) trailing()
    }
}

/** The station's chat, the room chat's lines kept at the newest. */
@Composable
private fun StationChatList(ui: StationUi, list: LazyListState, modifier: Modifier) {
    FollowChat(list, { ui.chat.size + ui.plays.size }, entered = true)
    if (!ui.loaded) {
        Box(modifier, contentAlignment = Alignment.Center) { RoomStatusMark(ui.connection) }
        return
    }
    LazyColumn(modifier, state = list, reverseLayout = true) {
        chatItems(ui.chatEntries, ui.chat.isEmpty(), ui.reported, ui.accountId.value, ui.clock, ui.actions, ui.openedPlays)
    }
}

@Composable
private fun StationChatFooter(ui: StationUi) {
    ChatFooter(ui.me, ui.accountId.value != null, ui.actions, ui.onSignIn, ui.onStore, Res.string.ymix_chat_input_station)
}

/** Off air with nothing left playing: the station and that it is off air; its [host]'s Go live and Edit. */
@Composable
private fun OffAirStation(ui: StationUi, host: StationHost?) {
    Column(
        Modifier.fillMaxSize().padding(DesignSpacing.Space24).padding(bottom = LocalMiniPlayerInset.current),
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(Icons.Outlined.SensorsOff, null, Modifier.size(StationMetrics.StateIcon), tint = DesignColors.InkFaint)
        ui.station?.let { station ->
            Text(
                station.title,
                style = TextStyle(fontSize = 20.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong, textAlign = TextAlign.Center),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Text(stringResource(Res.string.ymix_off_air), style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkMuted))
        Text(
            stringResource(Res.string.ymix_off_air_body),
            style = TextStyle(fontSize = 14.sp, color = DesignColors.InkSoft, textAlign = TextAlign.Center),
        )
        if (host != null) HostOffAirActions(host, ui.station)
    }
}
