package io.ymusic.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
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
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.automirrored.outlined.Chat
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.outlined.CloudOff
import androidx.compose.material.icons.outlined.ConfirmationNumber
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.ErrorOutline
import androidx.compose.material.icons.outlined.Flag
import androidx.compose.material.icons.outlined.Headphones
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material.icons.outlined.Public
import androidx.compose.material.icons.outlined.Schedule
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.SpeakerNotesOff
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.runtime.structuralEqualityPolicy
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.window.PopupProperties
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.currentStateAsState
import io.ymusic.dynamicengine.yt.YtFeedItem
import io.ymusic.dynamicengine.yt.extractVideoMeta
import io.ymusic.dynamicengine.yt.search
import io.ymusic.player.Player
import io.ymusic.settings.AppSettings
import io.ymusic.settings.flow
import io.ymusic.settings.put
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_menu
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.voice_search_listening
import io.ymusic.ui.resources.voice_search_missed
import io.ymusic.ui.resources.voice_search_press_ok
import io.ymusic.ui.resources.ymix_back_to_live
import io.ymusic.ui.resources.ymix_blocked
import io.ymusic.ui.resources.ymix_cannot_vote_in_room
import io.ymusic.ui.resources.ymix_cd_cooldown
import io.ymusic.ui.resources.ymix_cd_vote
import io.ymusic.ui.resources.ymix_cd_voted
import io.ymusic.ui.resources.ymix_chat_block
import io.ymusic.ui.resources.ymix_chat_days_ago
import io.ymusic.ui.resources.ymix_chat_delete
import io.ymusic.ui.resources.ymix_chat_empty
import io.ymusic.ui.resources.ymix_chat_hours_ago
import io.ymusic.ui.resources.ymix_chat_input
import io.ymusic.ui.resources.ymix_chat_join_body
import io.ymusic.ui.resources.ymix_chat_join_title
import io.ymusic.ui.resources.ymix_chat_links
import io.ymusic.ui.resources.ymix_chat_minutes_ago
import io.ymusic.ui.resources.ymix_chat_muted
import io.ymusic.ui.resources.ymix_chat_now
import io.ymusic.ui.resources.ymix_chat_options
import io.ymusic.ui.resources.ymix_chat_played_songs
import io.ymusic.ui.resources.ymix_chat_report
import io.ymusic.ui.resources.ymix_chat_reported
import io.ymusic.ui.resources.ymix_chat_send
import io.ymusic.ui.resources.ymix_connecting
import io.ymusic.ui.resources.ymix_cooldown_box
import io.ymusic.ui.resources.ymix_current_room
import io.ymusic.ui.resources.ymix_error_age
import io.ymusic.ui.resources.ymix_error_blocked
import io.ymusic.ui.resources.ymix_error_chat_empty
import io.ymusic.ui.resources.ymix_error_chat_too_long
import io.ymusic.ui.resources.ymix_error_cooldown
import io.ymusic.ui.resources.ymix_error_cooldown_generic
import io.ymusic.ui.resources.ymix_error_live
import io.ymusic.ui.resources.ymix_error_locked
import io.ymusic.ui.resources.ymix_error_muted
import io.ymusic.ui.resources.ymix_error_no_ticket
import io.ymusic.ui.resources.ymix_error_not_found
import io.ymusic.ui.resources.ymix_error_not_music
import io.ymusic.ui.resources.ymix_error_refund_blocked
import io.ymusic.ui.resources.ymix_error_region
import io.ymusic.ui.resources.ymix_error_room_not_allowed
import io.ymusic.ui.resources.ymix_error_signed_out
import io.ymusic.ui.resources.ymix_error_too_fast
import io.ymusic.ui.resources.ymix_error_too_long
import io.ymusic.ui.resources.ymix_error_too_many
import io.ymusic.ui.resources.ymix_error_too_short
import io.ymusic.ui.resources.ymix_error_unavailable
import io.ymusic.ui.resources.ymix_error_unknown_message
import io.ymusic.ui.resources.ymix_error_unknown_room
import io.ymusic.ui.resources.ymix_error_vote_banned
import io.ymusic.ui.resources.ymix_free_ticket_ready
import io.ymusic.ui.resources.ymix_free_ticket_refill
import io.ymusic.ui.resources.ymix_global
import io.ymusic.ui.resources.ymix_in_time
import io.ymusic.ui.resources.ymix_joining
import io.ymusic.ui.resources.ymix_leading_locks_in
import io.ymusic.ui.resources.ymix_listen_live
import io.ymusic.ui.resources.ymix_listen_only
import io.ymusic.ui.resources.ymix_listen_only_hint
import io.ymusic.ui.resources.ymix_listening
import io.ymusic.ui.resources.ymix_locked_in
import io.ymusic.ui.resources.ymix_next_free_ticket
import io.ymusic.ui.resources.ymix_next_in
import io.ymusic.ui.resources.ymix_no_ticket_body
import io.ymusic.ui.resources.ymix_no_ticket_support
import io.ymusic.ui.resources.ymix_no_ticket_title
import io.ymusic.ui.resources.ymix_no_ticket_wait
import io.ymusic.ui.resources.ymix_nominate
import io.ymusic.ui.resources.ymix_nominate_only_fit
import io.ymusic.ui.resources.ymix_nominate_search
import io.ymusic.ui.resources.ymix_nominate_song
import io.ymusic.ui.resources.ymix_nominate_ticket_in
import io.ymusic.ui.resources.ymix_nominate_ticket_ready
import io.ymusic.ui.resources.ymix_nominate_tickets
import io.ymusic.ui.resources.ymix_nominate_voting_in
import io.ymusic.ui.resources.ymix_nothing_found
import io.ymusic.ui.resources.ymix_nothing_playing
import io.ymusic.ui.resources.ymix_offline_body
import io.ymusic.ui.resources.ymix_offline_title
import io.ymusic.ui.resources.ymix_playing_now
import io.ymusic.ui.resources.ymix_rank_empty
import io.ymusic.ui.resources.ymix_rank_in
import io.ymusic.ui.resources.ymix_ranking
import io.ymusic.ui.resources.ymix_reconnecting
import io.ymusic.ui.resources.ymix_reported
import io.ymusic.ui.resources.ymix_retrying_in
import io.ymusic.ui.resources.ymix_rooms_hint
import io.ymusic.ui.resources.ymix_rooms_other
import io.ymusic.ui.resources.ymix_rooms_title
import io.ymusic.ui.resources.ymix_shop_you_have
import io.ymusic.ui.resources.ymix_sign_in
import io.ymusic.ui.resources.ymix_sign_in_hint
import io.ymusic.ui.resources.ymix_sign_in_to_vote
import io.ymusic.ui.resources.ymix_store_get_more
import io.ymusic.ui.resources.ymix_store_get_tickets
import io.ymusic.ui.resources.ymix_tab_chat
import io.ymusic.ui.resources.ymix_tab_ranking
import io.ymusic.ui.resources.ymix_ticket_count
import io.ymusic.ui.resources.ymix_try_again
import io.ymusic.ui.resources.ymix_up_next
import io.ymusic.ui.resources.ymix_up_next_locked_in
import io.ymusic.ui.resources.ymix_vote
import io.ymusic.ui.resources.ymix_vote_count
import io.ymusic.ui.resources.ymix_vote_hint_many
import io.ymusic.ui.resources.ymix_vote_hint_many_pointer
import io.ymusic.ui.resources.ymix_vote_more
import io.ymusic.ui.resources.ymix_vote_yours
import io.ymusic.ui.resources.ymix_voted
import io.ymusic.ui.resources.ymix_won_with
import io.ymusic.ui.resources.ymix_your_account
import io.ymusic.ui.resources.ymix_your_country
import io.ymusic.ymix.GLOBAL_ROOM
import io.ymusic.ymix.YmixCandidate
import io.ymusic.ymix.YmixChatMessage
import io.ymusic.ymix.YmixConnection
import io.ymusic.ymix.YmixFilter
import io.ymusic.ymix.YmixMe
import io.ymusic.ymix.YmixMyVotes
import io.ymusic.ymix.YmixPlay
import io.ymusic.ymix.YmixRefusal
import io.ymusic.ymix.YmixRoom
import io.ymusic.ymix.YmixRoomInfo
import io.ymusic.ymix.YmixRoomState
import io.ymusic.ymix.YmixRules
import io.ymusic.ymix.YmixVideoMeta
import io.ymusic.ymix.YmixWatched
import io.ymusic.ymusicaccount.CaptchaRequired
import io.ymusic.ymusicaccount.YmusicAccount
import io.ymusic.ymusicaccount.YmusicAccountState
import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.firstCodePoint
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.StringResource
import org.jetbrains.compose.resources.getString
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource
import projectcommon.error.errorCode
import projectcommon.log.captureUnlessEnvironmental
import kotlin.math.roundToInt
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.TimeSource

/** The ymix screen follows the app's accent; only the ymix mark keeps the brand green ([YmixBrandGreen]). */
internal val YmixAccent: Color @Composable get() = DesignColors.Accent
internal val OnYmixAccent: Color @Composable get() = DesignColors.OnAccent
internal val YmixAccentSoft: Color @Composable get() = lerp(DesignColors.Surface, DesignColors.Accent, if (DesignColors.isDark) 0.22f else 0.08f)
private val RefusalInk: Color @Composable get() = if (DesignColors.isDark) Color(0xFFF97066) else Color(0xFFB42318)
/** The accent as text on the screen's surface: lifted on dark, where the accent is kept dark enough for white text on it. */
private val YmixAccentInk: Color @Composable get() = if (DesignColors.isDark) lerp(DesignColors.Accent, Color.White, 0.35f) else DesignColors.Accent
internal val WarnInk: Color @Composable get() = if (DesignColors.isDark) Color(0xFFF6C9A6) else Color(0xFF6B2F0A)
internal val WarnSoft: Color @Composable get() = if (DesignColors.isDark) Color(0xFF3D261A) else Color(0xFFFCEBDD)
/** The accent on a picture, whatever the theme: lifted to read on the dimmed artwork. */
private val YmixAccentOnPicture: Color @Composable get() = lerp(DesignColors.Accent, Color.White, 0.35f)
private val TabSelected: Color @Composable get() = if (DesignColors.isDark) DesignColors.OutlineSoft else DesignColors.Surface
private val VideoGround = Color(0xFF151515)

/** Sizes of the screen's own parts; spacing comes from [DesignSpacing]. */
private object YmixMetrics {
    val LeaderCorner = 14.dp
    val LeaderEdge = 1.5.dp

    /** How far the #1 card reaches past a row's content padding on each side. */
    val LeaderOutset = 6.dp

    /** A line of Now Playing's playing card: with its padding, the ranking's row pitch. */
    val PlayingLineHeight = 44.dp

    /** Off the spacing scale: Now Playing's queue header inset, kept for the ranking label under it. */
    val QueueInset = 20.dp
    val RankingLabelTop = 18.dp

    /** The connection states: the joining bar, the offline marks, the list spinner, Try again and the reconnecting bar. */
    val JoiningBarWidth = 160.dp
    val JoiningBarHeight = 3.dp
    val OfflineIcon = 36.dp
    val OfflineListIcon = 32.dp
    val ListSpinner = 28.dp
    val RetryButtonHeight = 40.dp
    val ReconnectingBarHeight = 36.dp

    /** The tickets strip over the ranking. */
    val TicketsStripHeight = 48.dp

    /** The least chat a phone shows under the radio card on opening the chat tab; with less, the card collapses. */
    val PortraitChatMinShown = 240.dp
    val StripDivider = 20.dp
    val TicketIcon = 18.dp
    val GetMoreHeight = 34.dp
    val RingStroke = 2.5.dp

    /** The lock before "UP NEXT", the caption's height. */
    val CaptionIcon = 12.dp
    val RowThumbWidth = 56.dp
    val RowThumbHeight = 32.dp
    val CompactThumbWidth = 48.dp
    val CompactThumbHeight = 28.dp

    /** The join button over the thumbnail before the room plays here. */
    val JoinButton = 64.dp
    val JoinIcon = 36.dp
    const val JoinScrim = 0.35f

    val ArtShadow = 12.dp

    /** Now Playing's audio-only backdrop: the same blur and dim. */
    val BackdropBlur = 28.dp
    const val BackdropDim = 0.36f
    val SearchThumbWidth = 96.dp
    val SearchThumbHeight = 54.dp
    val RankWidth = 20.dp
    val VoteBoxWidth = 48.dp
    val VoteBoxHeight = 52.dp
    val CompactVoteBox = 44.dp
    val ButtonHeight = 44.dp
    val NominateHeight = 48.dp
    val Avatar = 32.dp
    val CompactAvatar = 30.dp
    val ChatAvatar = 32.dp

    /** Under the chat (CI-*): the composer's pill with the send button in it, and the bar inviting who can't write. */
    val ComposerHeight = 44.dp
    val ComposerCorner = ComposerHeight / 2
    val ChatBarInset = 12.dp
    val SendButton = 36.dp
    val SendIcon = 18.dp

    /** The paper plane's weight sits left of its middle. */
    val SendIconShift = 2.dp
    val InviteCorner = 18.dp
    val InvitePlate = 36.dp
    val InviteIcon = 19.dp
    val InviteButtonMaxWidth = 132.dp
    val TabHeight = 36.dp
    val CompactTabHeight = 30.dp
    val NextThumb = 44.dp
    val CompactNextThumb = 36.dp
    val PillThumb = 32.dp
    val PillIcon = 18.dp

    /** Off the spacing scale: the mockups' gap between the blocks under the picture. */
    val BlockGap = 12.dp
    val PinnedShadow = 12.dp
    val PanelCorner = 18.dp

    /** Landscape: the player side's share of the width (the rest is Ranking | Chat), and its art's smallest size. */
    const val LandscapePlayerShare = 0.4f
    val RadioArtLandscapeMin = 88.dp

    /** Landscape's player side narrower than this drops the radio card's art and what's next's caption. */
    val LandscapeArtFrom = 345.dp

    /** Landscape's player side from this height shows the player column (art over title) instead of the radio card. */
    val LandscapeColumnFrom = 360.dp

    /** The radio art: the phone's card, the player column's, and from [RadioArtLargeFrom] the large one. */
    val RadioArtPhone = 136.dp
    val RadioArt = 240.dp
    val RadioArtLarge = 280.dp
    val RadioArtLargeFrom = 1400.dp
    val RadioCorner = 22.dp
    val RadioProgressHeight = 5.dp
    val PlayerColumnWidth = 440.dp

    /** Window widths: the player column beside the tabs (below it, the phone's one column), then three columns. */
    val PlayerTabsFrom = 890.dp

    /** A window wider than tall takes the player column beside the tabs from this narrower width. */
    val PlayerTabsLandscapeFrom = 710.dp
    val ThreeColumnsFrom = 1500.dp

    /** A window wider than tall and lower than this lays out as a phone in landscape: the player column needs more. */
    val LandscapeBelowHeight = 600.dp
}

/** How the room lays out, by the window's size (F-*.dc.html). */
private enum class YmixLayout { Portrait, Landscape, PlayerTabs, ThreeColumns }

@Composable
private fun ymixLayout(fallback: DpSize): YmixLayout {
    val container = LocalWindowInfo.current.containerSize
    val window = if (container.width > 0) with(LocalDensity.current) { container.toSize().toDpSize() } else fallback
    return when {
        window.width > window.height && window.height < YmixMetrics.LandscapeBelowHeight -> YmixLayout.Landscape
        window.width >= YmixMetrics.ThreeColumnsFrom -> YmixLayout.ThreeColumns
        window.width >= YmixMetrics.PlayerTabsFrom -> YmixLayout.PlayerTabs
        window.width > window.height && window.width >= YmixMetrics.PlayerTabsLandscapeFrom -> YmixLayout.PlayerTabs
        else -> YmixLayout.Portrait
    }
}

/** The users of a vote / chat call: the room, the account, how to ask for a captcha, where to say what happened. */
internal class YmixActions(
    val room: YmixRoom,
    val accounts: YmusicAccounts?,
    val log: Logger?,
    val solveCaptcha: suspend (ticket: String) -> CaptchaOutcome,
    val say: (String) -> Unit,
)

/**
 * The ymix section: the watched room's live track, what plays next, the ranking with votes and the
 * room's chat, laid out by [ymixLayout]. Listening needs nothing; voting and chat need the ymusic
 * account, whose dialogs open from here.
 */
@Composable
internal fun YmixScreen(graph: AppGraph, ymix: YmixServices) {
    val room = ymix.room
    val live = ymix.live
    val accounts = ymix.accounts
    val scope = rememberCoroutineScope()
    val log = remember(graph) { graph.logger?.fork("ymix-screen") }
    val say = LocalSnackbar.current

    val lifecycle by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    LaunchedEffect(room, live) {
        snapshotFlow { lifecycle.isAtLeast(Lifecycle.State.STARTED) }.collectLatest { started ->
            if (!started) return@collectLatest
            val saved = graph.settings.flow(AppSettings.ymixRoom).value.ifEmpty { GLOBAL_ROOM }
            room.join(room.state.value.roomId ?: saved)
            live.holdOnScreen()
        }
    }
    val views = remember { YmixViews() }
    DisposableEffect(room, views) {
        onDispose { room.view(views, chart = false, chat = false) }
    }
    LaunchedEffect(room, views) {
        snapshotFlow {
            val started = lifecycle.isAtLeast(Lifecycle.State.STARTED)
            (started && views.ranking > 0) to (started && views.chat > 0)
        }.collect { (chart, chat) -> room.view(views, chart, chat) }
    }

    val roomState = room.state.collectAsStateWithLifecycle()
    val following = live.following.collectAsStateWithLifecycle()
    val behind = live.behind.collectAsStateWithLifecycle()
    val accountState = accounts.state.collectAsStateWithLifecycle().value
    val clock = remember(room) { YmixClock(room::serverNow) }
    LaunchedEffect(clock) {
        snapshotFlow { lifecycle.isAtLeast(Lifecycle.State.STARTED) }.collectLatest { started -> if (started) clock.run() }
    }
    val voting = rememberYmixVoting(graph, ymix, log)
    val roomView = remember(roomState, clock, voting) { YmixRoomView(roomState, clock, voting::displayed) }
    val actions = voting.actions
    var showRooms by remember { mutableStateOf(false) }
    var nominating by remember { mutableStateOf(false) }
    var nominateQuery by remember { mutableStateOf("") }
    var nominateSubmitted by remember { mutableStateOf<String?>(null) }
    val nominateRefusals = remember { mutableStateMapOf<String, UiText>() }
    val account = (accountState as? YmusicAccountState.SignedIn)?.account
    val signedIn = account != null
    val onStore = voting.onStore
    LaunchedEffect(ymix) {
        ymix.purchases?.outcomes?.collect { outcome ->
            if (!voting.showStore) say(loadStoreOutcomeText(outcome))
        }
    }
    val votes = voting.votes
    // Reads the room's state when called, not the composed one: it stays one instance for rows to skip on.
    val nominate: (String) -> SendVote = remember(graph, voting) {
        { videoId ->
            SendVote(holdsOrder = false) send@{ amount ->
                if (room.state.value.roomId == null) return@send false
                nominateRefusals.remove(videoId)
                vote(actions, graph, videoId, amount, onNoTicket = { voting.openNoTicket(videoId) }) { refusal ->
                    nominateRefusals[videoId] = ymixErrorText(refusal, serverNow = room.serverNow())
                }
            }
        }
    }

    var screenSize by remember { mutableStateOf(DpSize.Zero) }
    val layout = ymixLayout(screenSize)
    val accountShown = voting.showAccount
    val ownBar = !nominating && !accountShown && layout == YmixLayout.Landscape
    // One claim per bar: claimed content follows the State it reads, not values captured here (like `layout`).
    ReplaceAppBar(enabled = ownBar) {}
    ReplaceAppBar(enabled = nominating && !accountShown) {
        NominateBar(
            graph,
            nominateQuery,
            onQuery = { nominateQuery = it },
            onSubmit = { nominateSubmitted = nominateQuery.trim().ifEmpty { null } },
            onBack = { nominating = false },
        )
    }
    ReplaceAppBar(enabled = !nominating && !ownBar && !accountShown) {
        YmixAppBar(
            roomId = roomView.roomId,
            account = account?.nickname,
            onRooms = { showRooms = true },
            onAccount = { voting.showAccount = true },
        )
    }
    if (accountShown) {
        YmusicAccountInScreen(
            accounts,
            graph.logger,
            startOnEmail = voting.accountOnEmail,
            ymix = accountYmix(voting, roomView.me, clock),
            purchases = voting.ymix.purchases,
            closeOnSignIn = true,
        ) {
            voting.showAccount = false
            voting.accountOnEmail = false
        }
    } else if (nominating) {
        PlatformBackHandler(enabled = true) { nominating = false }
        // The search results show their chart rank and count.
        RankingOnScreen(views)
        val nominateVotes = remember(nominate, voting) {
            VoteActions(
                one = { voting.tap(it, nominate(it)) },
                more = { videoId, title -> voting.openVoteSheet(videoId, title, nominate(videoId)) },
                run = voting::runOn,
            )
        }
        NominatePage(graph, roomView, clock, nominateSubmitted, nominateRefusals, votes = nominateVotes, actions = actions)
    } else {
        val roomId = roomView.roomId
        val now = roomView.now
        val plays = remember(roomId) { mutableStateListOf<YmixPlay>() }
        val openedPlays = remember(roomId) { mutableStateSetOf<Long>() }
        LaunchedEffect(roomId, now?.seq) {
            now ?: return@LaunchedEffect
            if (plays.none { it.seq == now.seq }) {
                plays += now
                if (plays.size > MAX_CHAT_PLAYS) plays.removeAt(0)
            }
        }
        val chatEntries = remember(plays, openedPlays, roomView) { derivedStateOf { foldPlays(chatEntries(roomView.chat, roomView.now?.seq, plays), openedPlays) } }
        val ui = remember(graph, live, clock, roomView, following, behind, actions, votes, onStore, plays, openedPlays, views) {
            YmixRoomUi(
                clock,
                roomView,
                graph.player,
                following,
                behind,
                actions,
                votes,
                onSignIn = { voting.showAccount = true },
                onNominate = {
                    nominateQuery = ""
                    nominateSubmitted = null
                    nominateRefusals.clear()
                    nominating = true
                },
                onStore = onStore,
                onRooms = { showRooms = true },
                onStart = live::start,
                onBackToLive = live::backToLive,
                onRetry = room::retryNow,
                plays = plays,
                openedPlays = openedPlays,
                views = views,
            )
        }
        val density = LocalDensity.current
        Column(Modifier.fillMaxSize().background(DesignColors.Surface).onSizeChanged { screenSize = with(density) { it.toSize().toDpSize() } }) {
            ReconnectingBar(reconnecting = roomView.reconnecting)
            Box(Modifier.weight(1f).fillMaxWidth()) {
                when (layout) {
                    YmixLayout.Portrait -> PortraitRoom(ui, account, chatEntries)
                    YmixLayout.Landscape -> LandscapeRoom(ui, account, chatEntries)
                    YmixLayout.PlayerTabs -> ColumnsRoom(ui, account, chatEntries, three = false)
                    YmixLayout.ThreeColumns -> ColumnsRoom(ui, account, chatEntries, three = true)
                }
            }
        }
    }

    if (showRooms) {
        RoomsDialog(
            room,
            current = roomView.roomId,
            log = log,
            onPick = { roomId ->
                showRooms = false
                room.join(roomId)
                scope.launch { graph.settings.put(AppSettings.ymixRoom, roomId) }
            },
            onDismiss = { showRooms = false },
        )
    }
    YmixVotingDialogs(voting, roomView.me, clock, roomView.rules.freeTicketMs, accountInScreen = true)
}

/**
 * The votes cast on [room] from every place that shows its ranking (the ymix screen, Now Playing): each song's run of
 * votes and the order the rankings hold while the "+N" of a vote cast from a ranking shows, so a vote shows the same
 * "+N" and freezes every ranking together. One per ymix service ([YmixServices.votes]); its timers and the votes themselves run in [scope], a main one that
 * outlives screens: leaving a screen must not drop a vote already cast.
 */
@Stable
internal class YmixVotes(val room: YmixRoom, private val scope: CoroutineScope) {
    private val runs = mutableStateMapOf<String, VoteRun>()

    /** The run of votes on [videoId], while one lasts. */
    fun runOn(videoId: String): VoteRun? = runs[videoId]

    /** Tickets whose vote is on its way, on every song. */
    val onFlyCount: Int get() = runs.values.sumOf { it.onFlyCount }

    /** The video ids in the order the ranking showed when the hold on it began; null while nothing holds it. */
    private var heldOrder by mutableStateOf<List<String>?>(null)
    private var holdEnd: Job? = null

    /**
     * [top] in the order the ranking shows: while a ranking vote's "+N" is up and through the count's slide back in, the
     * order shown when the first went up, so no row moves under the pointer; a song new to the chart meanwhile takes its
     * live place.
     */
    fun displayed(top: List<YmixCandidate>): List<YmixCandidate> = heldOrder?.let { heldTop(it, top) } ?: top

    /** Once no ranking vote's "+N" is up, the ranking takes its live order as the count finishes sliding back in. */
    private fun endHold() {
        if (heldOrder == null || holdEnd != null || runs.values.any { it.holdsOrder && it.runCount > 0 }) return
        holdEnd = scope.launch {
            delay(VOTE_SLIDE_MS.milliseconds)
            holdEnd = null
            heldOrder = null
        }
    }

    /**
     * [amount] tickets on [videoId] as one vote through [send], starting the song's run or adding to it; returns the run.
     * Its "+N" grows while it shows and goes [VOTE_HOLD_MS] after its last slide in, whatever is still on its way; the run
     * itself (and its floor under the count) lasts until none of its votes is on its way either. A vote whose
     * [SendVote.holdsOrder] is set holds the rankings' order.
     */
    fun cast(videoId: String, amount: Int, send: SendVote): VoteRun {
        val current = room.state.value
        val run = runs.getOrPut(videoId) { VoteRun(current.countOf(videoId), current.myVotes.ticketsOn(videoId)) }
        if (send.holdsOrder) {
            holdEnd?.cancel()
            holdEnd = null
            if (heldOrder == null) heldOrder = current.top.map { it.videoId }
        }
        run.holdsOrder = send.holdsOrder || run.holdsOrder && run.runCount > 0
        Snapshot.withMutableSnapshot {
            run.onFlyCount += amount
            run.runCount += amount
        }
        run.labelEnd?.cancel()
        run.labelEnd = scope.launch {
            delay((VOTE_SLIDE_MS + VOTE_HOLD_MS).milliseconds)
            run.runCount = 0
            settle(videoId, run)
            endHold()
        }
        scope.launch {
            val went = send.send(amount)
            Snapshot.withMutableSnapshot {
                run.onFlyCount -= amount
                if (went) {
                    run.acceptedCount += amount
                    run.acceptedMine += amount
                } else {
                    run.runCount = (run.runCount - amount).coerceAtLeast(0)
                }
            }
            settle(videoId, run)
            if (!went) endHold()
        }
        return run
    }

    /** Drops [videoId]'s [run] once its "+N" is gone and none of its votes is on its way. */
    private fun settle(videoId: String, run: VoteRun) {
        if (run.onFlyCount > 0 || run.runCount > 0 || runs[videoId] !== run) return
        run.labelEnd?.cancel()
        runs.remove(videoId)
    }
}

/**
 * Voting in [ymix]'s room from one place: the vote and what it may open (signing in, a captcha, no ticket, the
 * store), which that place draws with [YmixVotingDialogs]. The votes themselves go through [YmixServices.votes], which
 * every place shares. Its handlers read the account and the room when called, so they stay one instance for rows to skip on.
 */
@Stable
internal class YmixVoting(
    val graph: AppGraph,
    val ymix: YmixServices,
    log: Logger?,
    private val scope: CoroutineScope,
    private val say: (String) -> Unit,
) {
    private val roomVotes: YmixVotes = ymix.votes
    val room: YmixRoom = roomVotes.room

    var showAccount by mutableStateOf(false)
    var accountOnEmail by mutableStateOf(false)

    /** The song a vote ran out of tickets on, while the out-of-tickets dialog is open. */
    var noTicket by mutableStateOf<NoTicketTarget?>(null)
    var showStore by mutableStateOf(false)
    var captcha by mutableStateOf<CaptchaRequest?>(null)
        private set

    /** The song the vote sheet is open for, and how its chosen amount is cast. */
    var voteSheet by mutableStateOf<VoteSheetTarget?>(null)

    val actions = YmixActions(
        room,
        ymix.accounts,
        log,
        solveCaptcha = { ticket ->
            val request = CaptchaRequest(ticket)
            captcha = request
            try {
                request.answer.await()
            } finally {
                captcha = null
            }
        },
        say = say,
    )

    val signedIn: Boolean get() = ymix.accounts.state.value is YmusicAccountState.SignedIn

    val onStore: (() -> Unit)? =
        if (!graph.offersYmixShop) null else ({ if (signedIn) showStore = true else showAccount = true })

    /** How this place cast its last tickets on each song, with the run they went into. */
    private val sends = mutableMapOf<String, Pair<VoteRun, SendVote>>()

    fun runOn(videoId: String): VoteRun? = roomVotes.runOn(videoId)

    fun displayed(top: List<YmixCandidate>): List<YmixCandidate> = roomVotes.displayed(top)

    /**
     * A tap: one more ticket on [videoId], cast through [send] at once as its own vote. With no ticket held beyond those
     * on their way, the out-of-tickets dialog instead.
     */
    fun tap(videoId: String, send: SendVote) {
        val current = room.state.value
        val me = current.me
        when {
            !signedIn -> showAccount = true
            me?.canVote == false -> sayCannotVote(current)
            me?.purchaseBlocked == true -> sayRefundBlocked()
            else -> {
                val held = me?.tickets(room.serverNow())
                if (held != null && held - roomVotes.onFlyCount <= 0) openNoTicket(videoId, send) else cast(videoId, 1, send)
            }
        }
    }

    /** [amount] tickets on [videoId] as one vote through [send], in the room's shared runs ([YmixVotes.cast]). */
    fun cast(videoId: String, amount: Int, send: SendVote) {
        sends.entries.removeAll { (id, sent) -> roomVotes.runOn(id) !== sent.first }
        sends[videoId] = roomVotes.cast(videoId, amount, send) to send
        scope.launch { hintOnce() }
    }

    /** How this place cast its last tickets on [videoId], while the run they went into lasts. */
    private fun lastSend(videoId: String): SendVote? =
        sends[videoId]?.takeIf { (run, _) -> roomVotes.runOn(videoId) === run }?.second

    /** How a ranking's vote on [videoId] goes out; a refusal is said in the snackbar. */
    private fun sendVote(videoId: String): SendVote = SendVote(holdsOrder = true) { amount ->
        vote(actions, graph, videoId, amount, onNoTicket = { openNoTicket(videoId) }) { refusal ->
            graph.processScope.launch { say(ymixErrorText(refusal, serverNow = room.serverNow()).load()) }
        }
    }

    /**
     * The out-of-tickets dialog for [videoId]; once the account holds a ticket, its Vote taps one on through [send] (by
     * default how this place's last tickets of the song's run went).
     */
    fun openNoTicket(videoId: String, send: SendVote = lastSend(videoId) ?: sendVote(videoId)) {
        noTicket = NoTicketTarget(videoId, send)
    }

    /**
     * The sheet choosing how many tickets go on [videoId], cast through [send]; signed out, unable to vote here or
     * without a ticket, what stands in the way instead.
     */
    fun openVoteSheet(videoId: String, title: String, send: SendVote = sendVote(videoId)) {
        val current = room.state.value
        val me = current.me
        when {
            !signedIn -> showAccount = true
            me?.canVote == false -> sayCannotVote(current)
            me?.purchaseBlocked == true -> sayRefundBlocked()
            me != null && me.tickets(room.serverNow()) <= 0 -> openNoTicket(videoId, send)
            else -> voteSheet = VoteSheetTarget(videoId, title) { amount -> cast(videoId, amount, send) }
        }
    }

    /** A tap puts one ticket on a song of the chart; a long press, right click or the menu key opens the sheet. */
    val votes = VoteActions(one = { tap(it, sendVote(it)) }, more = { videoId, title -> openVoteSheet(videoId, title) }, run = ::runOn)

    /** The service refuses every vote of an account a refund left owing tickets. */
    private fun sayRefundBlocked() {
        scope.launch { say(getString(Res.string.ymix_error_refund_blocked)) }
    }

    /** Why the account can't vote in [current]: a country room takes votes from its country only, Global from any unbanned account. */
    fun sayCannotVote(current: YmixRoomState) {
        val roomId = current.roomId
        scope.launch {
            say(
                if (roomId == null || roomId == GLOBAL_ROOM) {
                    getString(Res.string.ymix_error_vote_banned)
                } else {
                    getString(Res.string.ymix_cannot_vote_in_room, countryDisplayName(roomId))
                },
            )
        }
    }

    /** The screen is gone: a captcha a vote waits on can no longer be drawn, so that vote ends unsent. */
    fun close() {
        captcha?.answer?.complete(CaptchaOutcome.Cancelled)
    }

    suspend fun hintOnce() {
        if (graph.settings.flow(AppSettings.ymixVoteHintShown).value) return
        graph.settings.put(AppSettings.ymixVoteHintShown, true)
        say(getString(if (platformUsesTouch) Res.string.ymix_vote_hint_many else Res.string.ymix_vote_hint_many_pointer))
    }
}

/** What a vote box does: [one] puts one ticket on the song, [more] opens the sheet choosing how many; [run] is its run of votes. */
@Stable
internal class VoteActions(
    val one: (videoId: String) -> Unit,
    val more: (videoId: String, title: String) -> Unit,
    val run: (videoId: String) -> VoteRun?,
)

/**
 * How a vote goes out: [send] puts the tickets on the song, true when they went through; [holdsOrder]: casting it holds
 * the rankings' order, as a vote from a ranking does (a search result's has no ranking under the pointer).
 */
internal class SendVote(val holdsOrder: Boolean, val send: suspend (amount: Int) -> Boolean)

/**
 * A song's run of votes, from its first tap until its "+N" is gone and none of its votes is on its way: [onFlyCount]
 * tickets whose vote is on its way, [runCount] the "+N" showing (put while it shows and not failed; 0 once it went),
 * [holdsOrder] that "+N" holds the rankings' order (a vote in it [SendVote.holdsOrder]).
 * [acceptedCount] and [acceptedMine] are the song's count and the account's tickets on it when the run started, plus the
 * votes that went through; while the run lasts, neither shows lower than that plus [onFlyCount], whatever the live
 * channel says.
 */
@Stable
internal class VoteRun(acceptedCount: Int, acceptedMine: Int) {
    var acceptedCount by mutableIntStateOf(acceptedCount)
    var acceptedMine by mutableIntStateOf(acceptedMine)
    var onFlyCount by mutableIntStateOf(0)
    var runCount by mutableIntStateOf(0)
    var holdsOrder = false
    var labelEnd: Job? = null

    fun count(live: Int?): Int = maxOf(live ?: 0, acceptedCount + onFlyCount)

    fun mine(live: Int): Int = maxOf(live, acceptedMine + onFlyCount)
}

/** [top] in [held]'s order: a song gone from the chart is left out, a song new to it goes at its live position. */
private fun heldTop(held: List<String>, top: List<YmixCandidate>): List<YmixCandidate> {
    val heldAt = held.withIndex().associate { (index, videoId) -> videoId to index }
    val shown = top.filter { it.videoId in heldAt }.sortedBy { heldAt.getValue(it.videoId) }.toMutableList()
    top.forEachIndexed { index, candidate -> if (candidate.videoId !in heldAt) shown.add(index.coerceAtMost(shown.size), candidate) }
    return shown
}

/** The song's count in the room: its ranking score, else what the room was told of it, else 0. */
private fun YmixRoomState.countOf(videoId: String): Int = top.firstOrNull { it.videoId == videoId }?.score ?: watched[videoId]?.score ?: 0

/** The song a vote ran out of tickets on, and how a tap casts it. */
internal class NoTicketTarget(val videoId: String, val send: SendVote)

/** The vote sheet's song, and how its amount is cast. */
internal class VoteSheetTarget(val videoId: String, val title: String, val submit: (Int) -> Unit)

@Composable
internal fun rememberYmixVoting(graph: AppGraph, ymix: YmixServices, log: Logger?): YmixVoting {
    val scope = rememberCoroutineScope()
    val say = LocalSnackbar.current
    val voting = remember(graph, ymix, log, scope, say) { YmixVoting(graph, ymix, log, scope, say) }
    DisposableEffect(voting) { onDispose { voting.close() } }
    return voting
}

/** What the account pages show of the room: [me]'s tickets and badge, the store and the history. */
@Composable
internal fun accountYmix(voting: YmixVoting, me: YmixMe?, clock: YmixClock): AccountYmix {
    val claim = voting.ymix.supporterClaim
    val claimPutOff = claim?.putOff?.collectAsStateWithLifecycle()?.value == true
    return AccountYmix(
        me,
        clock,
        voting.onStore,
        voting.ymix.store,
        if (claimPutOff) claim::prompt else null,
    )
}

/**
 * The dialogs [voting] opens; [me] and [clock] for the ticket, account and store ones, [freeTicketMs] for the ticket one;
 * [accountInScreen]: the account pages are the screen's own, not a dialog.
 */
@Composable
internal fun YmixVotingDialogs(voting: YmixVoting, me: YmixMe?, clock: YmixClock, freeTicketMs: Long, accountInScreen: Boolean = false) {
    val accounts = voting.actions.accounts
    if (voting.showAccount && accounts != null && !accountInScreen) {
        YmusicAccountDialog(
            accounts,
            voting.graph.logger,
            closeOnSignIn = true,
            startOnEmail = voting.accountOnEmail,
            ymix = accountYmix(voting, me, clock),
            purchases = voting.ymix.purchases,
        ) {
            voting.showAccount = false
            voting.accountOnEmail = false
        }
    }
    voting.noTicket?.let { target ->
        NoTicketDialog(
            me,
            freeTicketMs,
            clock,
            onGetTickets = voting.onStore?.let { open ->
                {
                    voting.noTicket = null
                    open()
                }
            },
            onVote = {
                voting.noTicket = null
                voting.tap(target.videoId, target.send)
            },
            onDismiss = { voting.noTicket = null },
        )
    }
    if (voting.showStore) {
        StoreDialog(
            voting.graph,
            voting.ymix,
            me,
            clock,
            onAddEmail = {
                voting.showStore = false
                voting.accountOnEmail = true
                voting.showAccount = true
            },
            onDismiss = { voting.showStore = false },
        )
    }
    voting.voteSheet?.let { target ->
        VoteSheet(voting.room, target, me, clock, onDismiss = { voting.voteSheet = null })
    }
    voting.captcha?.let { request -> accounts?.let { YmusicCaptchaDialog(it, voting.graph.logger, request) } }
}

/** The server clock for what shows time: [now] steps every [CLOCK_TICK_MS] while [run] runs. Read only where time is drawn. */
@Stable
internal class YmixClock(private val serverNow: () -> Long) {
    var now by mutableLongStateOf(serverNow())
        private set

    suspend fun run(): Nothing {
        while (true) {
            now = serverNow()
            delay(CLOCK_TICK_MS)
        }
    }
}

/** The m:ss left until [at]: the part of a line that ticks. [format] takes it as its one argument. */
@Composable
private fun Countdown(
    clock: YmixClock,
    at: Long,
    style: TextStyle,
    format: StringResource? = null,
    modifier: Modifier = Modifier,
    maxLines: Int = Int.MAX_VALUE,
    overflow: TextOverflow = TextOverflow.Clip,
) {
    val left = clockLabel((at - clock.now).coerceAtLeast(0))
    Text(format?.let { stringResource(it, left) } ?: left, style = style, maxLines = maxLines, overflow = overflow, modifier = modifier)
}

@Composable
private fun StoreDialog(graph: AppGraph, ymix: YmixServices, me: YmixMe?, clock: YmixClock, onAddEmail: () -> Unit, onDismiss: () -> Unit) {
    YmixStoreDialog(graph, ymix, me, clock.now, onAddEmail, onDismiss)
}

@Composable
private fun YmixAppBar(roomId: String?, account: String?, onRooms: () -> Unit, onAccount: () -> Unit) {
    AppBarRow {
        YmixBarLeading(roomId, onRooms, 20.sp)
        Spacer(Modifier.weight(1f))
        AccountButton(account, onAccount, YmixMetrics.Avatar)
    }
}

/** The bar's start: the drawer button, the mark and the room chip. */
@Composable
private fun YmixBarLeading(roomId: String?, onRooms: () -> Unit, markSize: TextUnit) {
    val openDrawer = LocalOpenNavDrawer.current
    if (openDrawer != null) {
        ActionIcon(Icons.Default.Menu, stringResource(Res.string.cd_menu), onClick = openDrawer)
    } else {
        Spacer(Modifier.width(DesignSpacing.Space8))
    }
    YmixMark(markSize)
    RoomChip(roomId, onRooms)
}

/** Sign in, or the account's avatar. */
@Composable
private fun AccountButton(account: String?, onAccount: () -> Unit, avatar: Dp) {
    if (account == null) {
        Text(
            stringResource(Res.string.ymix_sign_in),
            style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = YmixAccent),
            modifier = Modifier.clip(RoundedCornerShape(50)).clickable(role = Role.Button, onClick = onAccount)
                .padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space8),
        )
        return
    }
    Box(
        Modifier.size(avatar + DesignSpacing.Space8 + DesignSpacing.Space4).clip(CircleShape).clickable(role = Role.Button, onClick = onAccount)
            .a11yActionLabel(stringResource(Res.string.ymix_your_account)),
        contentAlignment = Alignment.Center,
    ) {
        Avatar(account, avatar, avatarColor(account))
    }
}

@Composable
private fun RoomChip(roomId: String?, onClick: () -> Unit) {
    Row(
        Modifier.clip(RoundedCornerShape(50)).background(DesignColors.FieldPill).clickable(role = Role.Button, onClick = onClick)
            .padding(start = DesignSpacing.Space16, end = DesignSpacing.Space8, top = DesignSpacing.Space4, bottom = DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(roomName(roomId), style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium, color = DesignColors.InkStrong))
        Icon(Icons.Default.ExpandMore, null, Modifier.size(18.dp), tint = DesignColors.InkMuted)
    }
}

@Composable
internal fun roomName(roomId: String?): String = when (roomId) {
    null, GLOBAL_ROOM -> stringResource(Res.string.ymix_global)
    else -> countryDisplayName(roomId)
}

/**
 * What the room layouts share that stays put while the screen shows a room: the clock, the room's state ([room], each
 * field read where drawn), the player and its live mode ([following] and [behind] likewise), and the handlers. The
 * account goes to each layout beside it.
 */
@Stable
private class YmixRoomUi(
    val clock: YmixClock,
    val room: YmixRoomView,
    val player: Player,
    val following: State<Boolean>,
    val behind: State<Boolean>,
    val actions: YmixActions,
    val votes: VoteActions,
    val onSignIn: () -> Unit,
    val onNominate: () -> Unit,
    val onStore: (() -> Unit)?,
    val onRooms: () -> Unit,
    val onStart: () -> Unit,
    val onBackToLive: () -> Unit,
    val onRetry: () -> Unit,
    /** The plays this screen saw start, oldest first: the chat shows each where it began. */
    val plays: List<YmixPlay>,
    /** The folded runs of plays the reader opened, by their first play's seq. */
    val openedPlays: MutableSet<Long>,
    val views: YmixViews,
)

/**
 * The watched room's state as the ymix screen reads it: one derived value per field, so a change recomposes only what
 * reads that field (a rank batch the ranking, a listener count its line). [top] is in the order the ranking shows
 * ([YmixVoting.displayed]).
 */
@Stable
private class YmixRoomView(state: State<YmixRoomState>, clock: YmixClock, displayed: (List<YmixCandidate>) -> List<YmixCandidate>) {
    val roomId: String? by derivedField { state.value.roomId }
    val connection: YmixConnection by derivedField { state.value.connection }
    val loaded: Boolean by derivedField { state.value.loaded }
    val isLive: Boolean by derivedField { state.value.let { it.loaded && it.connection == YmixConnection.LIVE } }
    val reconnecting: Boolean by derivedField { state.value.let { it.loaded && it.connection == YmixConnection.RECONNECTING } }
    val retryAt: Long? by derivedField { state.value.retryAt }
    val failure: String? by derivedField { state.value.failure }
    val listeners: Int by derivedField { state.value.listeners }
    val now: YmixPlay? by derivedField { state.value.now }
    val next: YmixPlay? by derivedField { state.value.next }
    val top: List<YmixCandidate> by derivedField { displayed(state.value.top) }
    /** The chart in its own order, whatever the ranking holds: a search result's rank. */
    val chartTop: List<YmixCandidate> by derivedField { state.value.top }
    val watched: Map<String, YmixWatched> by derivedField { state.value.watched }
    val chat: List<YmixChatMessage> by derivedField { state.value.chat }
    val reported: Set<Long> by derivedField { state.value.reported }
    val me: YmixMe? by derivedField { state.value.me }
    val myVotes: YmixMyVotes by derivedField { state.value.myVotes }
    val rules: YmixRules by derivedField { state.value.rules }
    val leader: String? by derivedField { leaderKey(state.value, top) }
    val lead: LeadRound? by derivedField { leadRound(state.value, clock) }
}

/** A derived value that stays one state while equal, so what reads it (a lazy list's items too) sees no change. */
private fun <T> derivedField(calculation: () -> T): State<T> = derivedStateOf(structuralEqualityPolicy(), calculation)

/**
 * How many ranking and chat lists are on screen: the room sends the chart only while there is a ranking, and the chat
 * only while there is a chat ([YmixRoom.view]).
 */
private class YmixViews {
    var ranking by mutableIntStateOf(0)
    var chat by mutableIntStateOf(0)
}

/** Counts a ranking in [views] while in composition. */
@Composable
private fun RankingOnScreen(views: YmixViews) {
    DisposableEffect(views) {
        views.ranking++
        onDispose { views.ranking-- }
    }
}

/** Counts a chat list in [views] while in composition. */
@Composable
private fun ChatOnScreen(views: YmixViews) {
    DisposableEffect(views) {
        views.chat++
        onDispose { views.chat-- }
    }
}

/** How many of the plays seen the chat keeps among its messages. */
private const val MAX_CHAT_PLAYS = 20

/** The shortest run of plays, with no message between them, that the chat folds into one line. */
private const val MIN_FOLDED_PLAYS = 3

/** The vote ticker: each slide, and the whole run (slide, hold, slide). */
private const val VOTE_SLIDE_MS = 220
private const val VOTE_TICKER_MS = 1100

/** How long a run's "+N" holds once its votes are in, before the count slides in. */
private const val VOTE_HOLD_MS = VOTE_TICKER_MS - 2 * VOTE_SLIDE_MS

/** The vote box's slide curve: ease-out-quint, as the Rust app's (`ease_out_quint`). */
private val VoteSlideEasing = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)

/** How long a ranking row takes to glide to its new place (the Rust app's `GLIDE`). */
private const val RANK_GLIDE_MS = 180

/** How long a ranking row ignores taps after its rank changed: its glide, plus a moment for the pointer to settle. */
private const val VOTE_MOVE_GUARD_MS = RANK_GLIDE_MS + 500

/**
 * Phone portrait (F-phone-portrait*.dc.html): the radio card over the tabs (with the ticket line) and the tab's list.
 * The card is a collapsing header: every scroll a finger or fling makes, in either direction, moves it first, and the
 * list takes the rest; the app's own scrolls (the chat opening on its newest line) leave it alone. The keyboard over the
 * chat hides the card. Each tab keeps its own scroll position; Nominate or the chat field stays at the bottom, over the
 * mini player.
 */
@Composable
private fun PortraitRoom(ui: YmixRoomUi, account: YmusicAccount?, chatEntries: State<List<ChatEntry>>) {
    val room = ui.room
    var chatTab by rememberSaveable { mutableStateOf(false) }
    val rankingList = rememberLazyListState()
    val rankingFocus = rememberFocusReleasedOffScreen(rankingList)
    val chatLines = rememberLazyListState()
    FollowChat(chatLines, { room.chat.size + ui.plays.size }, entered = chatTab)
    if (chatTab) ChatOnScreen(ui.views) else RankingOnScreen(ui.views)
    var radioPx by remember { mutableIntStateOf(0) }
    val collapse = rememberSaveable { mutableFloatStateOf(0f) }
    val typing = chatTab && keyboardOpen()
    val typed by animateFloatAsState(if (typing) 1f else 0f)
    val currentTyping by rememberUpdatedState(typing)
    val collapseBy: (Float) -> Float = remember {
        { delta ->
            if (currentTyping) {
                0f
            } else {
                val max = radioPx.toFloat()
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
    val pinned by remember { derivedStateOf { radioPx > 0 && (typed == 1f || collapse.floatValue >= radioPx) } }
    val density = LocalDensity.current
    // Too little chat under the card: the card collapses, after the tab's first frame measured the chat.
    LaunchedEffect(chatTab) {
        if (!chatTab) return@LaunchedEffect
        withFrameNanos { }
        if (chatLines.layoutInfo.viewportSize.height < with(density) { YmixMetrics.PortraitChatMinShown.roundToPx() }) {
            animate(collapse.floatValue, radioPx.toFloat()) { value, _ -> collapse.floatValue = value }
        }
    }
    val lead = if (chatTab) null else room.lead
    Column(Modifier.fillMaxSize().nestedScroll(header)) {
        Column(Modifier.fillMaxWidth().scrollable(headerDrag, Orientation.Vertical)) {
            Box(
                Modifier.fillMaxWidth().clipToBounds().layout { measurable, constraints ->
                    val placeable = measurable.measure(constraints.copy(minHeight = 0, maxHeight = Constraints.Infinity))
                    val shown = ((placeable.height - collapse.floatValue).coerceAtLeast(0f) * (1f - typed)).roundToInt()
                    layout(placeable.width, shown) { placeable.place(0, shown - placeable.height) }
                },
            ) {
                RadioBlock(
                    ui,
                    Modifier.onSizeChanged { radioPx = it.height }
                        .padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space8, bottom = YmixMetrics.BlockGap),
                )
            }
            PinnedHeader(pinned) {
                Tabs(chatTab, { chatTab = it }, Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space4))
                if (!chatTab) RoomTicketsLine(ui)
            }
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            when {
                !room.loaded -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { RoomStatusMark(room.connection) }
                chatTab -> LazyColumn(Modifier.fillMaxSize(), state = chatLines, reverseLayout = true) {
                    chatItems(chatEntries, room.chat.isEmpty(), room.reported, account?.id, ui.clock, ui.actions, ui.openedPlays)
                }
                else -> LazyColumn(
                    Modifier.fillMaxSize().leaderCard(rankingList, room.leader, lead, DesignSpacing.Space16 - YmixMetrics.LeaderOutset),
                    state = rankingList,
                ) {
                    rankingItems(
                        room.top, room.me, room.myVotes, room.loaded, compact = false, lead = lead, focused = rankingFocus, votes = ui.votes,
                        paused = room.connection != YmixConnection.LIVE,
                    )
                }
            }
        }
        if (chatTab) {
            if (room.loaded) ChatFooter(room.me, account != null, ui)
        } else RankingFooter(account != null, room.rules.freeTicketMs, ui.onNominate, ui.onSignIn, enabled = room.isLive)
        Spacer(Modifier.height(LocalMiniPlayerInset.current))
    }
}

/** The sticky tabs: the screen's ground, and a divider with a soft shadow once they pin under the app bar. */
@Composable
private fun PinnedHeader(pinned: Boolean, modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val divider = DesignColors.Divider
    Column(
        modifier.fillMaxWidth()
            .drawWithContent {
                drawContent()
                if (pinned) {
                    drawRect(divider, topLeft = Offset(0f, size.height - 1.dp.toPx()), size = Size(size.width, 1.dp.toPx()))
                    drawRect(
                        brush = Brush.verticalGradient(*elevationShadowStops(1f), startY = size.height, endY = size.height + YmixMetrics.PinnedShadow.toPx()),
                        topLeft = Offset(0f, size.height),
                        size = Size(size.width, YmixMetrics.PinnedShadow.toPx()),
                    )
                }
            }
            .background(DesignColors.Surface)
            .padding(bottom = DesignSpacing.Space4),
        content = content,
    )
}

/**
 * A short wide window, a phone in landscape at any width (F-phone-landscape.dc.html): one bar with the room, the
 * Ranking | Chat tabs and the account; under it the player on the left ([YmixMetrics.LandscapePlayerShare] of the
 * width): the player column from [YmixMetrics.LandscapeColumnFrom] of height, else the phone's radio card with its art
 * scaled to fit, and tickets and the list on the right with a floating Nominate. It ends above
 * the mini player, and takes the whole page when there is none.
 */
@Composable
private fun LandscapeRoom(ui: YmixRoomUi, account: YmusicAccount?, chatEntries: State<List<ChatEntry>>) {
    val room = ui.room
    val signedIn = account != null
    var chatTab by rememberSaveable { mutableStateOf(false) }
    BoxWithConstraints(Modifier.fillMaxSize().padding(bottom = LocalMiniPlayerInset.current)) {
        val playerWidth = maxWidth * YmixMetrics.LandscapePlayerShare
        val art = ((playerWidth - DesignSpacing.Space16 * 4) * 0.4f).coerceIn(YmixMetrics.RadioArtLandscapeMin, YmixMetrics.RadioArtPhone)
        val column = maxHeight - YmixMetrics.ButtonHeight >= YmixMetrics.LandscapeColumnFrom
        Column(Modifier.fillMaxSize()) {
            Row(
                Modifier.fillMaxWidth().heightIn(min = YmixMetrics.ButtonHeight).padding(start = DesignSpacing.Space8, end = DesignSpacing.Space8),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
            ) {
                Row(
                    Modifier.width(playerWidth - DesignSpacing.Space8),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
                ) { YmixBarLeading(room.roomId, ui.onRooms, 18.sp) }
                Tabs(chatTab, { chatTab = it }, Modifier.weight(1f), compact = true)
                AccountButton(account?.nickname, ui.onSignIn, YmixMetrics.CompactAvatar)
            }
            Row(Modifier.weight(1f).fillMaxWidth()) {
                if (column) {
                    RadioColumn(
                        ui,
                        YmixMetrics.RadioArt,
                        Modifier.width(playerWidth).padding(start = DesignSpacing.Space16, top = DesignSpacing.Space4, bottom = DesignSpacing.Space8),
                    )
                } else {
                    BoxWithConstraints(
                        Modifier.width(playerWidth).fillMaxHeight()
                            .padding(start = DesignSpacing.Space16, top = DesignSpacing.Space4, bottom = DesignSpacing.Space8),
                    ) {
                        val side = maxHeight
                        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                            RadioBlock(ui, Modifier.heightIn(min = side), art = art, narrow = playerWidth < YmixMetrics.LandscapeArtFrom)
                        }
                    }
                }
                Box(Modifier.weight(1f).fillMaxHeight()) {
                    Column(Modifier.fillMaxSize().padding(start = DesignSpacing.Space16, end = DesignSpacing.Space8)) {
                        if (chatTab) {
                            ChatPanel(ui, account, chatEntries)
                        } else {
                            RankingOnScreen(ui.views)
                            RoomTicketsLine(ui, horizontal = 0.dp)
                            val rankingList = rememberLazyListState()
                            val rankingFocus = rememberFocusReleasedOffScreen(rankingList)
                            val lead = room.lead
                            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                                if (!room.loaded) {
                                    RoomStatusMark(room.connection)
                                    return@Box
                                }
                                LazyColumn(
                                    Modifier.fillMaxSize().leaderCard(rankingList, room.leader, lead, -YmixMetrics.LeaderOutset),
                                    state = rankingList,
                                    contentPadding = PaddingValues(bottom = YmixMetrics.ButtonHeight + DesignSpacing.Space16),
                                ) {
                                    rankingItems(
                                        room.top, room.me, room.myVotes, room.loaded, compact = true, lead = lead, focused = rankingFocus, votes = ui.votes,
                                        paused = room.connection != YmixConnection.LIVE,
                                    )
                                }
                            }
                        }
                    }
                    if (!chatTab) {
                        FloatingAction(
                            if (signedIn) stringResource(Res.string.ymix_nominate) else stringResource(Res.string.ymix_sign_in_to_vote),
                            icon = if (signedIn) Icons.Outlined.Search else null,
                            onClick = if (signedIn) ui.onNominate else ui.onSignIn,
                            enabled = !signedIn || room.isLive,
                            modifier = Modifier.align(Alignment.BottomEnd).padding(end = DesignSpacing.Space16, bottom = DesignSpacing.Space8),
                        )
                    }
                }
            }
        }
    }
}

/** The green pill floating over the landscape list. */
@Composable
private fun FloatingAction(text: String, icon: ImageVector?, onClick: () -> Unit, modifier: Modifier, enabled: Boolean = true) {
    val ink = if (enabled) OnYmixAccent else DesignColors.InkFaint
    Row(
        modifier.height(YmixMetrics.ButtonHeight).shadow(DesignSpacing.Space8, RoundedCornerShape(50)).clip(RoundedCornerShape(50))
            .background(if (enabled) YmixAccent else DesignColors.SurfaceElevated)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(horizontal = DesignSpacing.Space16),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        icon?.let { Icon(it, null, Modifier.size(18.dp), tint = ink) }
        Text(text, style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = ink))
    }
}

/**
 * From [YmixMetrics.PlayerTabsFrom] (F-tablet-landscape*.dc.html, F-desktop.dc.html): the player column (the radio
 * art centred, title, what plays next) beside Ranking | Chat tabs, or from [YmixMetrics.ThreeColumnsFrom] beside
 * Ranking and Chat, weighted 1 : 1.3 : 1.4.
 */
@Composable
private fun ColumnsRoom(ui: YmixRoomUi, account: YmusicAccount?, chatEntries: State<List<ChatEntry>>, three: Boolean) {
    var chatTab by rememberSaveable { mutableStateOf(false) }
    BoxWithConstraints(Modifier.fillMaxSize().background(DesignColors.SurfaceDim)) {
        val window = LocalWindowInfo.current.containerSize.width.let { with(LocalDensity.current) { it.toDp() } }
        val art = if (window >= YmixMetrics.RadioArtLargeFrom) YmixMetrics.RadioArtLarge else YmixMetrics.RadioArt
        val available = maxWidth
        Row(
            Modifier.fillMaxSize().padding(start = DesignSpacing.MarginExpanded, end = DesignSpacing.MarginExpanded, top = DesignSpacing.MarginExpanded)
                .padding(bottom = DesignSpacing.MarginExpanded + LocalMiniPlayerInset.current),
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.MarginExpanded),
        ) {
            if (three) {
                RadioColumn(ui, art, Modifier.weight(1f))
                Panel(stringResource(Res.string.ymix_ranking), roomName(ui.room.roomId), Modifier.weight(1.3f)) { RankingPanel(ui, signedIn = account != null) }
                Panel(stringResource(Res.string.ymix_tab_chat), null, Modifier.weight(1.4f)) { ChatPanel(ui, account, chatEntries) }
            } else {
                val playerWidth = minOf(YmixMetrics.PlayerColumnWidth, (available - DesignSpacing.MarginExpanded * 3) * 0.45f)
                RadioColumn(ui, art, Modifier.width(playerWidth))
                Panel(null, null, Modifier.weight(1f)) {
                    Tabs(
                        chatTab,
                        { chatTab = it },
                        Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space16, bottom = DesignSpacing.Space4)
                            .widthIn(max = 300.dp),
                    )
                    if (chatTab) ChatPanel(ui, account, chatEntries) else RankingPanel(ui, signedIn = account != null)
                }
            }
        }
    }
}

@Composable
private fun Panel(title: String?, subtitle: String?, modifier: Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier.fillMaxHeight().clip(RoundedCornerShape(YmixMetrics.PanelCorner)).background(DesignColors.Surface)
            .border(1.dp, DesignColors.Divider, RoundedCornerShape(YmixMetrics.PanelCorner)),
    ) {
        title?.let {
            Row(
                Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space16, bottom = DesignSpacing.Space4),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(it, style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong), modifier = Modifier.semantics { heading() })
                subtitle?.let { sub -> Text(" · $sub", style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.Medium, color = DesignColors.InkSoft)) }
            }
        }
        content()
    }
}

/** The room's picture before it plays: joining it, offline with Try again, or nothing playing yet. */
@Composable
private fun RoomPictureStatus(ui: YmixRoomUi) {
    val room = ui.room
    val failure = room.failure
    when {
        room.connection == YmixConnection.FAILED && failure != null -> FailedStatus(failure, ui.onRetry)
        room.connection == YmixConnection.OFFLINE -> OfflineStatus(room.retryAt, ui.clock, ui.onRetry)
        !room.loaded -> JoiningStatus(room.roomId)
        else -> Text(
            stringResource(Res.string.ymix_nothing_playing),
            style = TextStyle(fontSize = 13.sp, color = Color.White.copy(alpha = 0.7f), textAlign = TextAlign.Center),
            modifier = Modifier.padding(DesignSpacing.Space16),
        )
    }
}

/** "Joining Indonesia" under the pulsing ymix mark, with a running bar under it. */
@Composable
private fun JoiningStatus(roomId: String?) {
    val pulse by rememberInfiniteTransition().animateFloat(
        initialValue = JOINING_PULSE_LOW,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(JOINING_PULSE_MS / 2), RepeatMode.Reverse),
    )
    val joining = stringResource(Res.string.ymix_joining, roomName(roomId))
    Column(
        Modifier.padding(DesignSpacing.Space16).semantics(mergeDescendants = true) { contentDescription = joining },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        YmixMark(34.sp, Modifier.graphicsLayer { alpha = pulse }, ink = Color.White)
        Text(joining, style = TextStyle(fontSize = 13.sp, color = Color.White.copy(alpha = 0.7f), textAlign = TextAlign.Center))
        LinearProgressIndicator(
            Modifier.padding(top = DesignSpacing.Space4).width(YmixMetrics.JoiningBarWidth).height(YmixMetrics.JoiningBarHeight),
            color = YmixAccentOnPicture,
            trackColor = Color.White.copy(alpha = 0.08f),
            strokeCap = StrokeCap.Round,
            gapSize = 0.dp,
        )
    }
}

/** Never connected: why ymix needs a connection, Try again, and when it tries on its own ([retryAt], server clock). */
@Composable
private fun OfflineStatus(retryAt: Long?, clock: YmixClock, onRetry: () -> Unit) {
    Column(
        Modifier.padding(DesignSpacing.Space24),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
    ) {
        Icon(Icons.Outlined.CloudOff, null, Modifier.size(YmixMetrics.OfflineIcon), tint = Color.White.copy(alpha = 0.55f))
        Text(
            stringResource(Res.string.ymix_offline_title),
            style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Color.White, textAlign = TextAlign.Center),
            modifier = Modifier.padding(top = DesignSpacing.Space4),
        )
        Text(
            stringResource(Res.string.ymix_offline_body),
            style = TextStyle(fontSize = 13.sp, color = Color.White.copy(alpha = 0.7f), textAlign = TextAlign.Center),
        )
        RetryButton(onRetry)
        val note = TextStyle(fontSize = 12.sp, color = Color.White.copy(alpha = 0.5f), fontFeatureSettings = "tnum")
        if (retryAt != null) Countdown(clock, retryAt, note, Res.string.ymix_retrying_in) else Text(stringResource(Res.string.ymix_connecting), style = note)
    }
}

/** The live channel stopped on a fault: "Something went wrong ([code])" and Try again, which starts it afresh. */
@Composable
private fun FailedStatus(code: String, onRetry: () -> Unit) {
    Column(
        Modifier.padding(DesignSpacing.Space24),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Icon(Icons.Outlined.ErrorOutline, null, Modifier.size(YmixMetrics.OfflineIcon), tint = Color.White.copy(alpha = 0.55f))
        Text(
            errorText(code).resolve(),
            style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = Color.White, textAlign = TextAlign.Center),
        )
        RetryButton(onRetry)
    }
}

@Composable
private fun RetryButton(onRetry: () -> Unit) {
    val green = YmixAccentOnPicture
    Box(
        Modifier.padding(top = DesignSpacing.Space4).height(YmixMetrics.RetryButtonHeight).clip(RoundedCornerShape(50))
            .background(green.copy(alpha = 0.12f)).border(1.dp, green.copy(alpha = 0.35f), RoundedCornerShape(50))
            .clickable(role = Role.Button, onClick = onRetry).padding(horizontal = DesignSpacing.Space24),
        contentAlignment = Alignment.Center,
    ) {
        Text(stringResource(Res.string.ymix_try_again), style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = green))
    }
}

/** [RoomStatusMark] as an item of a list it shares with more, taking [fill] of the list's height. */
private fun LazyListScope.roomStatusItem(connection: YmixConnection, fill: Float) {
    item(key = ROOM_STATUS_KEY) {
        Box(Modifier.fillParentMaxWidth().fillParentMaxHeight(fill), contentAlignment = Alignment.Center) { RoomStatusMark(connection) }
    }
}

/** A list's place before the room's first `state`: a spinner while it connects, the offline mark once it can't. */
@Composable
private fun RoomStatusMark(connection: YmixConnection) {
    if (connection == YmixConnection.OFFLINE) {
        Icon(Icons.Outlined.CloudOff, stringResource(Res.string.ymix_offline_title), Modifier.size(YmixMetrics.OfflineListIcon), tint = DesignColors.InkFaint)
    } else if (connection == YmixConnection.FAILED) {
        Icon(Icons.Outlined.ErrorOutline, null, Modifier.size(YmixMetrics.OfflineListIcon), tint = DesignColors.InkFaint)
    } else {
        CircularProgressIndicator(Modifier.size(YmixMetrics.ListSpinner), color = YmixAccent, strokeWidth = YmixMetrics.RingStroke)
    }
}

private const val ROOM_STATUS_KEY = "room-status"

private const val JOINING_PULSE_LOW = 0.45f
private const val JOINING_PULSE_MS = 1600

/** The live channel dropped after the room loaded: a bar under the app bar once it has been away a moment. */
@Composable
private fun ReconnectingBar(reconnecting: Boolean) {
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(reconnecting) {
        if (reconnecting) delay(RECONNECTING_BAR_DELAY_MS)
        shown = reconnecting
    }
    if (!shown) return
    Row(
        Modifier.fillMaxWidth().height(YmixMetrics.ReconnectingBarHeight).background(WarnSoft).semantics { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8, Alignment.CenterHorizontally),
    ) {
        CircularProgressIndicator(Modifier.size(DesignSpacing.Space16), color = WarnInk, strokeWidth = 2.dp)
        Text(stringResource(Res.string.ymix_reconnecting), style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Medium, color = WarnInk), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A drop shorter than this (a network hand-over) shows no bar. */
private const val RECONNECTING_BAR_DELAY_MS = 2_000L

/** A scrim over the whole player card before the room plays here (play) or while paused off live ("Back to live"). */
@Composable
private fun BoxScope.CardOverlay(ui: YmixRoomUi) {
    when {
        !ui.following.value -> JoinOverlay(ui.onStart)
        ui.behind.value -> Box(
            Modifier.matchParentSize().background(Color.Black.copy(alpha = YmixMetrics.JoinScrim)).clickable(onClick = ui.onBackToLive),
            contentAlignment = Alignment.Center,
        ) { LiveButton(stringResource(Res.string.ymix_back_to_live), Icons.Default.PlayArrow, ui.onBackToLive) }
    }
}

/** Before the room plays here: the play button in the middle of the scrim; a tap anywhere tunes in. */
@Composable
private fun BoxScope.JoinOverlay(onStart: () -> Unit) {
    Box(
        Modifier.matchParentSize().background(Color.Black.copy(alpha = YmixMetrics.JoinScrim))
            .clickable(role = Role.Button, onClick = onStart)
            .a11yActionLabel(stringResource(Res.string.ymix_listen_live)),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.size(YmixMetrics.JoinButton).clip(CircleShape).background(Color.Black.copy(alpha = 0.6f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Default.PlayArrow, null, Modifier.size(YmixMetrics.JoinIcon), tint = Color.White)
        }
    }
}

/** Behind the art: the thumbnail blurred and dimmed, with [YmixAmbience] over it while the room plays here. */
@Composable
private fun BoxScope.RadioBackdrop(ui: YmixRoomUi, videoId: String, anchor: AmbienceAnchor, strength: Float = 1f, ambience: Boolean = true) {
    Box(Modifier.matchParentSize().blur(YmixMetrics.BackdropBlur)) { ArtImage(ymixThumbnailUrl(videoId), RoundedCornerShape(0.dp)) }
    Box(Modifier.matchParentSize().background(Color.Black.copy(alpha = YmixMetrics.BackdropDim)))
    if (ambience && ui.following.value) YmixAmbience(ui.player, ymixThumbnailUrl(videoId), anchor, Modifier.matchParentSize(), strength)
}

private fun playedFraction(now: YmixPlay, serverNow: Long): Float =
    ((serverNow - now.startsAt).toFloat() / now.playableMs.coerceAtLeast(1)).coerceIn(0f, 1f)

/** The square art of the radio block and column. */
@Composable
private fun RadioArt(videoId: String, side: Dp, anchor: AmbienceAnchor) {
    val shape = RoundedCornerShape(YmixMetrics.RadioCorner)
    Box(
        Modifier.size(side).ambienceArt(anchor).shadow(YmixMetrics.ArtShadow * 2, shape).clip(shape).background(VideoGround),
        contentAlignment = Alignment.Center,
    ) {
        ArtImage(ymixThumbnailUrl(videoId), shape)
    }
}

/**
 * The phone's radio card: the art beside the title, the artist, the votes it won, its progress and the listener count,
 * then what's next once locked in. [narrow] (a narrow landscape player side) drops the art, the wave around it and
 * what's next's caption.
 */
@Composable
private fun RadioBlock(
    ui: YmixRoomUi,
    modifier: Modifier,
    art: Dp = YmixMetrics.RadioArtPhone,
    narrow: Boolean = false,
) {
    val now = ui.room.now
    Box(modifier.fillMaxWidth().clip(RoundedCornerShape(YmixMetrics.RadioCorner)).background(VideoGround), contentAlignment = Alignment.CenterStart) {
        if (now == null) {
            Box(Modifier.fillMaxWidth().heightIn(min = art), contentAlignment = Alignment.Center) { RoomPictureStatus(ui) }
            return@Box
        }
        val anchor = remember { AmbienceAnchor(YmixMetrics.RadioCorner) }
        val space = DesignSpacing.Space16
        RadioBackdrop(ui, now.videoId, anchor, AMBIENCE_PHONE_STRENGTH, ambience = !narrow)
        Column(Modifier.padding(space), verticalArrangement = Arrangement.spacedBy(space)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(space)) {
                if (!narrow) {
                    RadioArt(now.videoId, art, anchor)
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
                    RadioTitle(now, titleSize = 20.sp, artistSize = 14.sp, wonSize = 12.sp, center = false)
                    RadioProgress(now, ui.clock, Modifier.padding(top = DesignSpacing.Space8))
                    RoomListeningLine(ui.room)
                }
            }
            NextPill(ui.room, ui.clock, Modifier.fillMaxWidth(), lead = !narrow)
        }
        CardOverlay(ui)
    }
}

/** The player column: the listener count in its corner, the radio art centred, the title under it and what plays next at the bottom. */
@Composable
private fun RadioColumn(ui: YmixRoomUi, art: Dp, modifier: Modifier) {
    val now = ui.room.now
    Box(modifier.fillMaxHeight().clip(RoundedCornerShape(YmixMetrics.PanelCorner)).background(VideoGround)) {
        if (now == null) {
            Box(Modifier.matchParentSize(), contentAlignment = Alignment.Center) { RoomPictureStatus(ui) }
            return@Box
        }
        val anchor = remember { AmbienceAnchor(YmixMetrics.RadioCorner) }
        RadioBackdrop(ui, now.videoId, anchor)
        Column(Modifier.matchParentSize().padding(DesignSpacing.Space16)) {
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                val side = minOf(art, maxWidth, maxHeight * 0.5f)
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16)) {
                    RadioArt(now.videoId, side, anchor)
                    RadioTitle(now, titleSize = if (art == YmixMetrics.RadioArtLarge) 26.sp else 24.sp, artistSize = 15.sp, wonSize = 13.sp, center = true)
                    RadioProgress(now, ui.clock, Modifier.width(side))
                }
            }
            NextCard(ui.room, ui.clock, Modifier, onPicture = true)
        }
        RoomListeningBadge(ui.room, Modifier.align(Alignment.TopStart).padding(DesignSpacing.Space16))
        CardOverlay(ui)
    }
}

/** Title, artist and "Won with N votes" over the room's picture. */
@Composable
private fun RadioTitle(now: YmixPlay, titleSize: TextUnit, artistSize: TextUnit, wonSize: TextUnit, center: Boolean) {
    val align = if (center) TextAlign.Center else TextAlign.Start
    Column(horizontalAlignment = if (center) Alignment.CenterHorizontally else Alignment.Start) {
        Text(
            now.title,
            style = TextStyle(fontSize = titleSize, fontWeight = FontWeight.ExtraBold, color = Color.White, textAlign = align),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        val won = now.score?.let { pluralStringResource(Res.plurals.ymix_won_with, it, formatCount(it)) }
        if (now.channel.isNotEmpty() || won != null) {
            // The votes stay whole; the channel gives way with an ellipsis.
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
                if (won != null) {
                    Text(
                        if (now.channel.isNotEmpty()) " · $won" else won,
                        style = TextStyle(fontSize = wonSize, color = Color.White.copy(alpha = 0.6f)),
                        maxLines = 1,
                        modifier = Modifier.alignByBaseline(),
                    )
                }
            }
        }
    }
}

/** The track's progress over the room's picture, elapsed and duration under it. */
@Composable
private fun RadioProgress(now: YmixPlay, clock: YmixClock, modifier: Modifier) {
    val serverNow = clock.now
    MediaLtr {
        Column(modifier) {
            Box(Modifier.fillMaxWidth().height(YmixMetrics.RadioProgressHeight).clip(CircleShape).background(Color.White.copy(alpha = 0.15f))) {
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

/** "• 1,204 listening" over the room's picture. */
@Composable
internal fun ListeningBadge(listeners: Int, modifier: Modifier) {
    Row(
        modifier.background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(4.dp))
            .padding(horizontal = DesignSpacing.Space8, vertical = DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
    ) {
        YmixLiveDot(YmixAccentOnPicture)
        ChipText(
            stringResource(Res.string.ymix_listening, formatCount(listeners)),
            TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Medium, color = Color.White),
        )
    }
}

/** [room]'s [ListeningBadge] once loaded: a listener count recomposes only this. */
@Composable
private fun RoomListeningBadge(room: YmixRoomView, modifier: Modifier) {
    if (room.loaded) ListeningBadge(room.listeners, modifier)
}

/** [room]'s [ListeningLine] once loaded: a listener count recomposes only this. */
@Composable
private fun RoomListeningLine(room: YmixRoomView) {
    if (room.loaded) ListeningLine(room.listeners)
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

@Composable
private fun LiveButton(text: String, icon: ImageVector, onClick: () -> Unit) {
    Row(
        Modifier.clip(RoundedCornerShape(50)).background(Color.Black.copy(alpha = 0.7f)).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Icon(icon, null, Modifier.size(20.dp), tint = Color.White)
        Text(text, style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = Color.White))
    }
}

/** The locked-in next play and when it starts, captioned with a lock and "UP NEXT". Nothing before lock-in. */
@Composable
private fun NextCard(room: YmixRoomView, clock: YmixClock, modifier: Modifier, compact: Boolean = false, onPicture: Boolean = false) {
    val now = room.now ?: return
    val next = room.next ?: return
    val green = if (onPicture) YmixAccentOnPicture else YmixAccent
    val ink = if (onPicture) Color.White else DesignColors.InkStrong
    val soft = if (onPicture) Color.White.copy(alpha = 0.72f) else DesignColors.InkMuted
    val thumb = if (compact) YmixMetrics.CompactNextThumb else YmixMetrics.NextThumb
    val thumbShape = if (onPicture) CircleShape else RoundedCornerShape(8.dp)
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(if (onPicture) 14.dp else 12.dp))
            .background(if (onPicture) YmixAccentOnPicture.copy(alpha = 0.12f) else YmixAccentSoft)
            .padding(horizontal = YmixMetrics.BlockGap, vertical = if (compact) DesignSpacing.Space8 else DesignSpacing.Space8 + DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(YmixMetrics.BlockGap),
    ) {
        Box(Modifier.size(thumb).clip(thumbShape).background(DesignColors.Placeholder)) { ArtImage(ymixThumbnailUrl(next.videoId), thumbShape) }
        Column(Modifier.weight(1f)) {
            val caption = TextStyle(fontSize = if (compact) 10.sp else 11.sp, fontWeight = FontWeight.Bold, color = green, letterSpacing = 0.6.sp)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
                Icon(Icons.Outlined.Lock, stringResource(Res.string.ymix_up_next_locked_in), Modifier.size(YmixMetrics.CaptionIcon), tint = green)
                Text(stringResource(Res.string.ymix_up_next), style = caption, maxLines = 1)
            }
            Text(
                listOf(next.title, next.channel).filter { it.isNotEmpty() }.joinToString(" — "),
                style = TextStyle(fontSize = if (compact) 13.sp else if (onPicture) 15.sp else 14.sp, fontWeight = FontWeight.SemiBold, color = ink),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        MediaLtr {
            Countdown(clock, now.endsAt, TextStyle(fontSize = if (compact) 12.sp else 13.sp, color = soft, fontFeatureSettings = "tnum"), Res.string.ymix_in_time)
        }
    }
}

/** The radio card's pill under the art, once the next play is locked in: "Next in 0:14 · Levitating — Dua Lipa". */
@Composable
private fun NextPill(room: YmixRoomView, clock: YmixClock, modifier: Modifier, lead: Boolean = true) {
    val now = room.now ?: return
    val next = room.next ?: return
    Row(
        modifier.clip(RoundedCornerShape(50)).background(YmixAccentOnPicture.copy(alpha = 0.12f))
            .padding(start = DesignSpacing.Space8, end = DesignSpacing.Space16, top = DesignSpacing.Space8, bottom = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Box(Modifier.size(YmixMetrics.PillThumb).clip(CircleShape).background(DesignColors.Placeholder)) { ArtImage(ymixThumbnailUrl(next.videoId), CircleShape) }
        NextPillLine(clock, now.endsAt, listOf(next.title, next.channel).filter { it.isNotEmpty() }.joinToString(" — "), lead)
    }
}

/** The pill's ticking part, the timer before [title]: led by its caption, or when short by an icon labelled with it. */
@Composable
private fun NextPillLine(clock: YmixClock, at: Long, title: String, lead: Boolean) {
    val timer = clockLabel((at - clock.now).coerceAtLeast(0))
    val caption = stringResource(Res.string.ymix_next_in, timer)
    if (!lead) Icon(Icons.Outlined.Schedule, caption, Modifier.size(YmixMetrics.PillIcon), tint = YmixAccentOnPicture)
    Text(
        buildAnnotatedString {
            withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = YmixAccentOnPicture)) { append(if (lead) caption else timer) }
            append(" · ")
            append(title)
        },
        style = TextStyle(fontSize = 14.sp, color = Color.White),
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

/** Ranking | Chat, a segmented control. */
@Composable
private fun Tabs(chat: Boolean, onSelect: (Boolean) -> Unit, modifier: Modifier, compact: Boolean = false) {
    val track = if (compact) 10.dp else 12.dp
    val gap = if (compact) DesignSpacing.Space2 + 1.dp else DesignSpacing.Space4
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(track)).background(DesignColors.FieldPill).padding(gap),
        horizontalArrangement = Arrangement.spacedBy(gap),
    ) {
        listOf(false to Res.string.ymix_tab_ranking, true to Res.string.ymix_tab_chat).forEach { (isChat, label) ->
            val selected = chat == isChat
            Box(
                Modifier.weight(1f).height(if (compact) YmixMetrics.CompactTabHeight else YmixMetrics.TabHeight)
                    .clip(RoundedCornerShape(track - gap + 1.dp))
                    .background(if (selected) TabSelected else Color.Transparent)
                    .selectable(selected = selected, role = Role.Tab) { onSelect(isChat) },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    stringResource(label),
                    style = TextStyle(
                        fontSize = if (compact) 13.sp else 14.sp,
                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                        color = if (selected) DesignColors.InkStrong else DesignColors.InkMuted,
                    ),
                )
            }
        }
    }
}

/** A panel's ranking: tickets, the list, then Nominate (or signing in). */
@Composable
private fun ColumnScope.RankingPanel(ui: YmixRoomUi, signedIn: Boolean) {
    val room = ui.room
    RankingOnScreen(ui.views)
    RoomTicketsLine(ui)
    val list = rememberLazyListState()
    val focused = rememberFocusReleasedOffScreen(list)
    val lead = room.lead
    Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
        if (!room.loaded) {
            RoomStatusMark(room.connection)
            return@Box
        }
        LazyColumn(
            Modifier.fillMaxSize().leaderCard(list, room.leader, lead, DesignSpacing.Space16 - YmixMetrics.LeaderOutset),
            state = list,
        ) {
            rankingItems(
                room.top, room.me, room.myVotes, room.loaded, compact = false, lead = lead, focused = focused, votes = ui.votes,
                paused = room.connection != YmixConnection.LIVE,
            )
        }
    }
    RankingFooter(signedIn, room.rules.freeTicketMs, ui.onNominate, ui.onSignIn, enabled = room.isLive)
}

/** The listen-only hint, the empty state and the chart [top] with their vote boxes; a row's rank is its position, and [lead] heads #1's card with its countdown. */
private fun LazyListScope.rankingItems(
    top: List<YmixCandidate>,
    me: YmixMe?,
    myVotes: YmixMyVotes,
    loaded: Boolean,
    compact: Boolean,
    lead: LeadRound?,
    focused: FocusedRow,
    votes: VoteActions,
    paused: Boolean = false,
) {
    if (me != null && !me.canVote) {
        item(key = "listen-only") {
            Text(
                stringResource(Res.string.ymix_listen_only_hint),
                style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted),
                modifier = Modifier.padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space4),
            )
        }
    }
    if (loaded && top.isEmpty()) {
        item(key = "rank-empty") {
            Text(
                stringResource(Res.string.ymix_rank_empty),
                style = TextStyle(fontSize = 14.sp, color = DesignColors.InkSoft, textAlign = TextAlign.Center),
                modifier = Modifier.fillMaxWidth().padding(DesignSpacing.Space24),
            )
        }
    }
    if (top.isNotEmpty()) {
        if (lead != null) {
            item(key = LEADER_GAP_KEY) { LeadHeader(lead, Modifier.animateItem().padding(start = if (compact) 0.dp else DesignSpacing.Space16, top = DesignSpacing.Space8, bottom = DesignSpacing.Space4)) }
        } else {
            item(key = LEADER_GAP_KEY) { Spacer(Modifier.height(DesignSpacing.Space8)) }
        }
    }
    itemsIndexed(top, key = { _, candidate -> rankKey(candidate.videoId) }) { index, candidate ->
        val run = votes.run(candidate.videoId)
        val liveMine = myVotes.ticketsOn(candidate.videoId)
        val mine = run?.mine(liveMine) ?: liveMine
        val count = run?.count(candidate.score) ?: candidate.score
        val box = when {
            paused -> VoteBoxState.Paused(count)
            mine > 0 -> VoteBoxState.Voted(count, mine, run?.runCount ?: 0)
            me?.canVote == false -> VoteBoxState.Closed(count)
            else -> VoteBoxState.Votable(count)
        }
        // Keyed by video: a row the votes move glides to its new place.
        Box(Modifier.animateItem(placementSpec = tween(RANK_GLIDE_MS, easing = FastOutSlowInEasing)).focusedRow(focused, candidate.videoId)) {
            RankRow(index + 1, candidate, box, compact, leader = lead != null && index == 0, votes)
        }
    }
}

private fun rankKey(videoId: String): String = "rank:$videoId"

/** The room the player follows, as Now Playing shows it: its listeners over the picture, its ranking for the queue. */
@Stable
internal class LiveRoomView(private val state: State<YmixRoomState>, val clock: YmixClock, val voting: YmixVoting) {
    val listeners: Int? by derivedField { state.value.let { if (it.loaded) it.listeners else null } }
    val top: List<YmixCandidate> by derivedField { voting.displayed(state.value.top) }
    val me: YmixMe? by derivedField { state.value.me }
    val myVotes: YmixMyVotes by derivedField { state.value.myVotes }
    val rules: YmixRules by derivedField { state.value.rules }
    val roomId: String? by derivedField { state.value.roomId }
    val now: YmixPlay? by derivedField { state.value.now }
    val next: YmixPlay? by derivedField { state.value.next }
    val loaded: Boolean by derivedField { state.value.loaded }
    val leader: String? by derivedField { leaderKey(state.value, top) }
    val lead: LeadRound? by derivedField { leadRound(state.value, clock) }
}

/** The followed room while the player follows one, else null; it keeps the room's chart coming while started. */
@Composable
internal fun rememberLiveRoomView(graph: AppGraph): LiveRoomView? {
    val ymix = graph.ymix.collectAsStateWithLifecycle().value
    if (ymix == null || !LocalLiveLocked.current) return null
    val room = ymix.room
    val state = room.state.collectAsStateWithLifecycle()
    val clock = remember(room) { YmixClock(room::serverNow) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val viewer = remember { Any() }
    LaunchedEffect(room, lifecycle) {
        lifecycle.currentStateFlow.map { it.isAtLeast(Lifecycle.State.STARTED) }.distinctUntilChanged().collectLatest { started ->
            room.view(viewer, chart = started, chat = false)
            if (started) clock.run()
        }
    }
    DisposableEffect(room) { onDispose { room.view(viewer, chart = false, chat = false) } }
    val log = remember(graph) { graph.logger?.fork("now-playing-ymix") }
    val voting = rememberYmixVoting(graph, ymix, log)
    return remember(state, clock, voting) { LiveRoomView(state, clock, voting) }
}

/** [room]'s queue as Now Playing lists it: the playing card (the play, then the locked-in song), then the ranking to vote on. */
internal fun LazyListScope.liveRankingItems(room: LiveRoomView, focused: FocusedRow) {
    room.now?.let { now -> item(key = PLAYING_KEY) { Box(Modifier.animateItem()) { PlayingCard(now, room.next, room.clock) } } }
    item(key = RANKING_LABEL_KEY) {
        Text(
            stringResource(Res.string.ymix_ranking).uppercase(),
            style = TextStyle(fontSize = 11.sp, fontWeight = FontWeight.Bold, letterSpacing = 0.6.sp, color = DesignColors.InkMuted),
            modifier = Modifier.animateItem().padding(start = YmixMetrics.QueueInset, end = YmixMetrics.QueueInset, top = YmixMetrics.RankingLabelTop)
                .semantics { heading() },
        )
    }
    rankingItems(room.top, room.me, room.myVotes, room.loaded, compact = false, lead = room.lead, focused = focused, votes = room.voting.votes)
}

private const val PLAYING_KEY = "playing"
private const val RANKING_LABEL_KEY = "ranking-label"

/** What the room plays: [now] with its time left, then [next] once it is locked in, with when it starts. */
@Composable
private fun PlayingCard(now: YmixPlay, next: YmixPlay?, clock: YmixClock) {
    val shape = RoundedCornerShape(YmixMetrics.LeaderCorner)
    val inset = DesignSpacing.Space16 - YmixMetrics.LeaderOutset
    Column(
        Modifier.padding(start = inset, end = inset, top = DesignSpacing.Space8).fillMaxWidth()
            .clip(shape).background(DesignColors.SurfaceElevated).border(1.dp, DesignColors.Divider, shape),
    ) {
        val left by remember(now, clock) { derivedStateOf { clockLabel((now.endsAt - clock.now).coerceAtLeast(0)) } }
        PlayingLine(Icons.Default.GraphicEq, stringResource(Res.string.ymix_playing_now), stringResource(Res.string.ymix_playing_now).uppercase(), now, "−$left")
        if (next != null) {
            Box(
                Modifier.padding(start = YmixMetrics.LeaderOutset + YmixMetrics.RankWidth + YmixMetrics.BlockGap).fillMaxWidth().height(1.dp)
                    .background(DesignColors.Divider),
            )
            PlayingLine(Icons.Outlined.Lock, stringResource(Res.string.ymix_up_next_locked_in), stringResource(Res.string.ymix_up_next), next, stringResource(Res.string.ymix_in_time, left))
        }
    }
}

@Composable
private fun PlayingLine(icon: ImageVector, iconLabel: String, caption: String, play: YmixPlay, time: String) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = YmixMetrics.LeaderOutset, vertical = DesignSpacing.Space8).heightIn(min = YmixMetrics.PlayingLineHeight),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(YmixMetrics.BlockGap),
    ) {
        Box(Modifier.width(YmixMetrics.RankWidth), contentAlignment = Alignment.Center) {
            Icon(icon, iconLabel, Modifier.size(DesignSpacing.Space16), tint = YmixAccent)
        }
        RowThumb(play.videoId)
        Column(Modifier.weight(1f)) {
            Text(caption, style = TextStyle(fontSize = 10.sp, fontWeight = FontWeight.ExtraBold, letterSpacing = 0.6.sp, color = YmixAccent), maxLines = 1)
            Text(
                listOf(play.title, play.channel).filter { it.isNotEmpty() }.joinToString(" — "),
                style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.InkStrong),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        MediaLtr {
            Text(
                time,
                style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted, fontFeatureSettings = "tnum", textAlign = TextAlign.Center),
                maxLines = 1,
                modifier = Modifier.widthIn(min = YmixMetrics.VoteBoxWidth),
            )
        }
    }
}

/** The followed room's name after the ymix mark, where Now Playing's queue header names the queue. */
@Composable
internal fun LiveRoomTitle(room: LiveRoomView) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        YmixMark(15.sp)
        Text("· ${roomName(room.roomId)}", style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = DesignColors.Ink), maxLines = 1)
    }
}

/** The dialogs a vote from Now Playing opens. */
@Composable
internal fun LiveRoomDialogs(room: LiveRoomView) {
    YmixVotingDialogs(room.voting, room.me, room.clock, room.rules.freeTicketMs)
}

/** [room]'s #1 card behind the rows of [list]. */
@Composable
internal fun Modifier.liveLeaderCard(list: LazyListState, room: LiveRoomView): Modifier =
    leaderCard(list, room.leader, room.lead, DesignSpacing.Space16 - YmixMetrics.LeaderOutset)

private const val LEADER_GAP_KEY = "leader-gap"

/**
 * The head of the shown chart [top]'s lazy key, the #1 card's slot: only while it leads toward a lock-in, else #1 is a row
 * like the rest.
 */
private fun leaderKey(state: YmixRoomState, top: List<YmixCandidate>): String? = if (lockInAt(state) == null) null else top.firstOrNull()?.let { rankKey(it.videoId) }

/** When the head of the chart locks in, while nothing is locked yet. */
private fun lockInAt(state: YmixRoomState): Long? = if (state.next == null) state.now?.let { it.endsAt - state.rules.lockInMs } else null

/** The head of the chart's countdown to [lockAt], when it locks in. */
@Stable
internal data class LeadRound(val lockAt: Long, val clock: YmixClock) {
    /** The last stretch before the lock-in; reads the clock. */
    fun urgent(): Boolean = lockAt - clock.now <= LEAD_URGENT_MS
}

private const val LEAD_URGENT_MS = 30_000L

private fun leadRound(state: YmixRoomState, clock: YmixClock): LeadRound? = lockInAt(state)?.let { LeadRound(it, clock) }

/**
 * The ranking's #1 card, drawn behind the rows at the first row's laid-out slot rather than as part of that row: a song
 * that takes #1 glides into the card, which stays put. [inset]: the card's sides from the list's.
 */
@Composable
private fun Modifier.leaderCard(list: LazyListState, leaderKey: String?, lead: LeadRound?, inset: Dp): Modifier {
    if (leaderKey == null || lead == null) return this
    val fill = YmixAccentSoft
    val edge = YmixAccent.copy(alpha = LEADER_EDGE_ALPHA)
    return drawBehind {
        val layout = list.layoutInfo
        val slot = layout.visibleItemsInfo.firstOrNull { it.key == leaderKey } ?: return@drawBehind
        val stroke = YmixMetrics.LeaderEdge.toPx()
        val left = inset.toPx() + stroke / 2
        val topLeft = Offset(left, (slot.offset - layout.viewportStartOffset) + stroke / 2)
        val cardSize = Size(size.width - 2 * left, slot.size - stroke)
        val corner = CornerRadius(YmixMetrics.LeaderCorner.toPx())
        // Kept inside the list: the slot it follows scrolls out above the list's top.
        clipRect {
            drawRoundRect(fill, topLeft, cardSize, corner)
            drawRoundRect(edge, topLeft, cardSize, corner, style = Stroke(stroke))
        }
    }
}

private const val LEADER_EDGE_ALPHA = 0.45f

/** The leader's countdown in its last stretch: amber in both themes. */
private val LeaderUrgent = Color(0xFFF5A524)

/** "LEADING · LOCKS IN m:ss" over the #1 card, amber for the last stretch. */
@Composable
private fun LeadHeader(lead: LeadRound, modifier: Modifier) {
    Countdown(
        lead.clock,
        lead.lockAt,
        TextStyle(
            fontSize = 11.sp,
            fontWeight = FontWeight.ExtraBold,
            letterSpacing = 0.6.sp,
            color = if (lead.urgent()) LeaderUrgent else YmixAccent,
            fontFeatureSettings = "tnum",
        ),
        Res.string.ymix_leading_locks_in,
        maxLines = 1,
        modifier = modifier,
    )
}

/** Under the ranking: Nominate a song, or why and how to sign in. */
@Composable
private fun RankingFooter(signedIn: Boolean, freeTicketMs: Long, onNominate: () -> Unit, onSignIn: () -> Unit, enabled: Boolean) {
    if (signedIn) {
        Box(
            Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space8, bottom = YmixMetrics.BlockGap)
                .fillMaxWidth().height(YmixMetrics.NominateHeight).clip(RoundedCornerShape(50))
                .background(if (enabled) YmixAccent else DesignColors.SurfaceElevated)
                .clickable(enabled = enabled, role = Role.Button, onClick = onNominate),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                stringResource(Res.string.ymix_nominate_song),
                style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = if (enabled) OnYmixAccent else DesignColors.InkFaint),
            )
        }
    } else {
        HorizontalDivider(color = DesignColors.Divider)
        Row(
            Modifier.fillMaxWidth().padding(DesignSpacing.Space16),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
        ) {
            Icon(Icons.Outlined.ConfirmationNumber, null, tint = YmixAccent)
            Text(
                stringResource(Res.string.ymix_sign_in_hint, minutesLabel(freeTicketMs)),
                style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted),
                modifier = Modifier.weight(1f),
            )
            GreenButton(stringResource(Res.string.ymix_sign_in_to_vote), onSignIn)
        }
    }
}

@Composable
private fun GreenButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    Box(
        modifier.height(YmixMetrics.ButtonHeight).clip(RoundedCornerShape(50)).background(YmixAccent).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = DesignSpacing.Space16),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = OnYmixAccent, textAlign = TextAlign.Center))
    }
}

/** The room's [TicketsLine] while signed in: the account's changes recompose only this. */
@Composable
private fun RoomTicketsLine(ui: YmixRoomUi, horizontal: Dp = DesignSpacing.Space16) {
    val me = ui.room.me ?: return
    TicketsLine(me, ui.room.rules.freeTicketMs, ui.clock, ui.onStore, horizontal)
}

/**
 * The account's tickets over the ranking: the votes it can cast now (bought ones plus the free one once ready), the
 * refill toward the next free ticket ([freeTicketMs] apart), and Get more. Out of tickets, the strip turns to a warning.
 */
@Composable
private fun TicketsLine(me: YmixMe, freeTicketMs: Long, clock: YmixClock, onGetMore: (() -> Unit)?, horizontal: Dp = DesignSpacing.Space16) {
    val freeReady by remember(me, clock) { derivedStateOf { me.freeTicketReady(clock.now) } }
    val total = me.paidTickets + if (freeReady) 1 else 0
    val out = total <= 0
    val shape = RoundedCornerShape(50)
    Row(
        Modifier.padding(start = horizontal, end = horizontal, top = DesignSpacing.Space8, bottom = DesignSpacing.Space4).fillMaxWidth()
            .height(YmixMetrics.TicketsStripHeight).clip(shape).background(DesignColors.SettingsCard)
            .padding(start = DesignSpacing.Space16, end = (YmixMetrics.TicketsStripHeight - YmixMetrics.GetMoreHeight) / 2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Icon(Icons.Outlined.ConfirmationNumber, null, Modifier.size(YmixMetrics.TicketIcon), tint = if (out) WarnInk else YmixAccent)
        TicketCount(total, if (out) WarnInk else DesignColors.InkStrong)
        Box(Modifier.size(1.dp, YmixMetrics.StripDivider).background(DesignColors.Divider))
        val progress by remember(me, clock, freeTicketMs) {
            derivedStateOf { if (freeReady) 1f else (1f - (me.freeTicketAt - clock.now).toFloat() / freeTicketMs).coerceIn(0f, 1f) }
        }
        RefillRing(progress)
        val refill = if (freeReady) {
            stringResource(Res.string.ymix_free_ticket_ready)
        } else {
            stringResource(Res.string.ymix_free_ticket_refill, clockLabel((me.freeTicketAt - clock.now).coerceAtLeast(0)))
        }
        Text(
            refill,
            style = TextStyle(
                fontSize = 13.sp,
                fontWeight = if (freeReady || out) FontWeight.SemiBold else FontWeight.Normal,
                color = when {
                    freeReady -> YmixAccent
                    out -> DesignColors.InkStrong
                    else -> DesignColors.InkMuted
                },
                fontFeatureSettings = "tnum",
            ),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        onGetMore?.let { open -> GetMoreButton(loud = out, onClick = open) }
    }
}

/** "64 tickets" with the number set large. */
@Composable
private fun TicketCount(total: Int, ink: Color) {
    val number = formatCount(total)
    val line = pluralStringResource(Res.plurals.ymix_ticket_count, total, number)
    val at = line.indexOf(number)
    val text = buildAnnotatedString {
        append(line)
        if (at >= 0) addStyle(SpanStyle(fontSize = 16.sp, fontWeight = FontWeight.ExtraBold, color = ink), at, at + number.length)
    }
    Text(text, style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted, fontFeatureSettings = "tnum"), maxLines = 1, softWrap = false)
}

/** How far the next free ticket has come back, [progress] 0..1. */
@Composable
private fun RefillRing(progress: Float) {
    val track = DesignColors.Divider
    val arc = YmixAccent
    Canvas(Modifier.size(DesignSpacing.Space16)) {
        val stroke = YmixMetrics.RingStroke.toPx()
        val inset = stroke / 2
        val topLeft = Offset(inset, inset)
        val ring = Size(size.width - stroke, size.height - stroke)
        drawArc(track, 0f, 360f, useCenter = false, topLeft = topLeft, size = ring, style = Stroke(stroke))
        if (progress > 0f) drawArc(arc, -90f, 360f * progress, useCenter = false, topLeft = topLeft, size = ring, style = Stroke(stroke, cap = StrokeCap.Round))
    }
}

@Composable
private fun GetMoreButton(loud: Boolean, onClick: () -> Unit) {
    val shape = RoundedCornerShape(50)
    Box(
        Modifier.height(YmixMetrics.GetMoreHeight).clip(shape)
            .background(if (loud) YmixAccent else YmixAccentSoft)
            .border(1.dp, if (loud) YmixAccent else YmixAccent.copy(alpha = 0.35f), shape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = DesignSpacing.Space16),
        contentAlignment = Alignment.Center,
    ) {
        ChipText(
            stringResource(Res.string.ymix_store_get_more),
            TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Bold, color = if (loud) OnYmixAccent else YmixAccent),
        )
    }
}

/** A ranking row's last rank and when it took it: a vote box that just moved under the pointer ignores taps. */
private class RankMove(var rank: Int) {
    var at: TimeSource.Monotonic.ValueTimeMark? = null

    fun settled(): Boolean = at.let { it == null || it.elapsedNow() >= VOTE_MOVE_GUARD_MS.milliseconds }
}

@Composable
private fun RankRow(rank: Int, candidate: YmixCandidate, box: VoteBoxState, compact: Boolean, leader: Boolean, votes: VoteActions) {
    val move = remember { RankMove(rank) }
    if (move.rank != rank) {
        move.rank = rank
        move.at = TimeSource.Monotonic.markNow()
    }
    val rankColor = if (leader) YmixAccent else DesignColors.InkMuted
    Row(
        Modifier.fillMaxWidth().padding(horizontal = if (compact) 0.dp else DesignSpacing.Space16, vertical = if (leader) DesignSpacing.Space8 else DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(if (compact) DesignSpacing.Space8 else YmixMetrics.BlockGap),
    ) {
        Text(
            rank.toString(),
            style = TextStyle(fontSize = 14.sp, fontWeight = if (leader) FontWeight.Black else FontWeight.Bold, color = rankColor, textAlign = TextAlign.Center),
            modifier = Modifier.width(YmixMetrics.RankWidth),
        )
        if (compact) {
            RowThumb(candidate.videoId, YmixMetrics.CompactThumbWidth, YmixMetrics.CompactThumbHeight)
        } else {
            RowThumb(candidate.videoId)
        }
        Column(Modifier.weight(1f)) {
            Text(
                candidate.title,
                style = TextStyle(fontSize = if (compact) 13.sp else 14.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.InkStrong),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val meta = listOfNotNull(candidate.channel.ifBlank { null }, candidate.durationMs.takeIf { it > 0 }?.let(::clockLabel)).joinToString(" · ")
            if (meta.isNotEmpty()) {
                Text(meta, style = TextStyle(fontSize = if (compact) 11.sp else 12.sp, color = DesignColors.InkSoft), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        VoteBox(
            box,
            { if (move.settled()) votes.one(candidate.videoId) },
            { if (move.settled()) votes.more(candidate.videoId, candidate.title) },
            compact,
        )
    }
}

/** What a row's vote box shows. */
@Immutable
private sealed interface VoteBoxState {
    /** Tap to vote; [count] is the song's votes, null for a song not in the ranking ("Vote"). */
    data class Votable(val count: Int?) : VoteBoxState

    /** The account's tickets are on it: [mine] of the song's [count], [pending] of them put in its run of votes. A tap adds one more. */
    data class Voted(val count: Int?, val mine: Int, val pending: Int = 0) : VoteBoxState

    /** Votes open again in [minutes], rounded up. */
    data class Cooling(val minutes: Int) : VoteBoxState

    /** The count only: this account can't vote here, and a tap says why. */
    data class Closed(val count: Int) : VoteBoxState

    /** The count only, greyed: the live channel is reconnecting, so votes wait. */
    data class Paused(val count: Int) : VoteBoxState
}

/**
 * The up-vote box: a chevron over the vote count (no down votes; a vote is final). A tap puts one ticket on the song,
 * [onMore] (a long press, a right click, or the menu key) opens the sheet choosing how many. While a run of votes shows
 * its "+N" the box shows that instead of the count; every change to or from a "+N" slides (the new text in from the
 * right as the old one leaves left), a plain change of the count doesn't.
 */
@Composable
private fun VoteBox(state: VoteBoxState, onClick: () -> Unit, onMore: (() -> Unit)?, compact: Boolean = false) {
    VoteBoxFace(state, onClick, onMore, compact)
}

private fun VoteBoxState.shownCount(): Int? = when (this) {
    is VoteBoxState.Votable -> count
    is VoteBoxState.Voted -> count
    is VoteBoxState.Closed -> count
    is VoteBoxState.Paused -> count
    else -> null
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun VoteBoxFace(state: VoteBoxState, onClick: () -> Unit, onMore: (() -> Unit)?, compact: Boolean) {
    val shape = RoundedCornerShape(if (compact) 10.dp else 12.dp)
    val green = YmixAccent
    val (fill, ink, edge) = when (state) {
        is VoteBoxState.Voted -> Triple(green, OnYmixAccent, green)
        is VoteBoxState.Cooling, is VoteBoxState.Closed -> Triple(Color.Transparent, DesignColors.InkSoft, DesignColors.Outline)
        is VoteBoxState.Paused -> Triple(Color.Transparent, DesignColors.InkFaint, DesignColors.Divider)
        else -> Triple(Color.Transparent, DesignColors.InkStrong, DesignColors.Outline)
    }
    val description = when (state) {
        is VoteBoxState.Votable -> state.count?.let { pluralStringResource(Res.plurals.ymix_cd_vote, it, formatCount(it)) } ?: stringResource(Res.string.ymix_vote)
        is VoteBoxState.Voted -> listOfNotNull(
            state.count?.let { pluralStringResource(Res.plurals.ymix_cd_voted, it, formatCount(it)) } ?: stringResource(Res.string.ymix_voted),
            state.mine.takeIf { it > 0 }?.let { pluralStringResource(Res.plurals.ymix_vote_yours, it, it) },
            state.pending.takeIf { it > 0 }?.let { "+" + pluralStringResource(Res.plurals.ymix_ticket_count, it, formatCount(it)) },
        ).joinToString(", ")
        is VoteBoxState.Cooling -> pluralStringResource(Res.plurals.ymix_cd_cooldown, state.minutes, state.minutes)
        is VoteBoxState.Closed -> pluralStringResource(Res.plurals.ymix_vote_count, state.count, formatCount(state.count))
        is VoteBoxState.Paused -> pluralStringResource(Res.plurals.ymix_vote_count, state.count, formatCount(state.count))
    }
    val tappable = state is VoteBoxState.Votable || state is VoteBoxState.Voted || state is VoteBoxState.Closed
    val more = onMore?.takeIf { state is VoteBoxState.Votable || state is VoteBoxState.Voted }
    val moreLabel = stringResource(Res.string.ymix_vote_more)
    val width = if (compact) YmixMetrics.CompactVoteBox else YmixMetrics.VoteBoxWidth
    Column(
        Modifier.size(width, if (compact) YmixMetrics.CompactVoteBox else YmixMetrics.VoteBoxHeight)
            .clip(shape).background(fill).border(1.5.dp, edge, shape)
            .then(
                when {
                    more != null -> Modifier.secondaryClick(more).menuKey(more)
                        .combinedClickable(role = Role.Button, onLongClickLabel = moreLabel, onLongClick = more, onClick = onClick)
                    tappable -> Modifier.clickable(role = Role.Button, onClick = onClick)
                    else -> Modifier
                },
            )
            .semantics(mergeDescendants = true) { contentDescription = description },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        val count = TextStyle(fontSize = if (compact) 12.sp else 13.sp, fontWeight = FontWeight.Bold, color = ink, fontFeatureSettings = "tnum")
        val label = count.copy(fontSize = 11.sp, fontWeight = FontWeight.Medium)
        when (state) {
            is VoteBoxState.Cooling -> {
                Icon(Icons.Outlined.Schedule, null, Modifier.size(18.dp), tint = ink)
                Text(stringResource(Res.string.ymix_cooldown_box, state.minutes), style = count.copy(fontSize = 12.sp), maxLines = 1)
            }
            else -> {
                Icon(Icons.Default.KeyboardArrowUp, null, Modifier.size(22.dp), tint = ink)
                val voteWord = stringResource(Res.string.ymix_vote)
                val votedWord = stringResource(Res.string.ymix_voted)
                val shown = state.shownCount()
                val pending = (state as? VoteBoxState.Voted)?.pending ?: 0
                val text = when {
                    pending > 0 -> "+$pending"
                    shown != null -> formatCount(shown)
                    state is VoteBoxState.Voted -> votedWord
                    else -> voteWord
                }
                val slide = with(LocalDensity.current) { width.roundToPx() }
                AnimatedContent(
                    targetState = text,
                    transitionSpec = {
                        if (initialState.startsWith("+") || targetState.startsWith("+")) {
                            (slideInHorizontally(tween(VOTE_SLIDE_MS, easing = VoteSlideEasing)) { slide } + fadeIn(tween(VOTE_SLIDE_MS, easing = VoteSlideEasing))) togetherWith
                                (slideOutHorizontally(tween(VOTE_SLIDE_MS, easing = VoteSlideEasing)) { -slide } + fadeOut(tween(VOTE_SLIDE_MS, easing = VoteSlideEasing)))
                        } else {
                            EnterTransition.None togetherWith ExitTransition.None
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                    contentAlignment = Alignment.Center,
                    label = "vote box",
                ) { shownText ->
                    val style = when {
                        shownText.startsWith("+") -> count.copy(fontWeight = FontWeight.ExtraBold)
                        shownText == voteWord || shownText == votedWord -> label
                        else -> count
                    }
                    Text(shownText, style = style, textAlign = TextAlign.Center, maxLines = 1, modifier = Modifier.fillMaxWidth())
                }
            }
        }
    }
}

@Composable
private fun RowThumb(videoId: String, width: Dp = YmixMetrics.RowThumbWidth, height: Dp = YmixMetrics.RowThumbHeight) {
    Box(Modifier.size(width, height).clip(RoundedCornerShape(6.dp)).background(DesignColors.Placeholder)) {
        ArtImage(ymixThumbnailUrl(videoId), RoundedCornerShape(6.dp))
    }
}

@Composable
private fun DurationTag(text: String, modifier: Modifier) {
    Text(
        text,
        style = TextStyle(fontSize = 10.sp, color = Color.White),
        modifier = modifier.padding(DesignSpacing.Space2).background(DesignColors.BadgeScrim, RoundedCornerShape(3.dp))
            .padding(horizontal = DesignSpacing.Space4),
    )
}

/** A panel's chat: the messages kept at the newest, then the composer or why one can't write. */
@Composable
private fun ColumnScope.ChatPanel(ui: YmixRoomUi, account: YmusicAccount?, chatEntries: State<List<ChatEntry>>) {
    val room = ui.room
    ChatOnScreen(ui.views)
    val listState = rememberLazyListState()
    FollowChat(listState, { room.chat.size + ui.plays.size }, entered = true)
    if (!room.loaded) {
        Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) { RoomStatusMark(room.connection) }
        return
    }
    LazyColumn(Modifier.weight(1f).fillMaxWidth(), state = listState, reverseLayout = true) {
        chatItems(chatEntries, room.chat.isEmpty(), room.reported, account?.id, ui.clock, ui.actions, ui.openedPlays)
    }
    ChatFooter(room.me, account != null, ui)
}

/**
 * The scroll of a chat's reversed list, its newest line item 0: on [entered] it opens there; while the reader sits at the
 * end a new line ([lines], read in an effect) keeps it there, and once they scroll back new lines leave their place alone.
 * The end is judged when a scroll settles, so a line arriving is never mistaken for the reader scrolling away.
 */
@Composable
private fun FollowChat(list: LazyListState, lines: () -> Int, entered: Boolean) {
    var atEnd by remember(list) { mutableStateOf(true) }
    val currentLines by rememberUpdatedState(lines)
    LaunchedEffect(list) {
        snapshotFlow { list.isScrollInProgress }.drop(1).collect { scrolling ->
            if (!scrolling) atEnd = !list.canScrollBackward
        }
    }
    LaunchedEffect(list, entered) {
        if (!entered) return@LaunchedEffect
        atEnd = true
        list.scrollToItem(0)
        snapshotFlow { currentLines() }.drop(1).collect { if (atEnd) list.scrollToItem(0) }
    }
}

/** One line of the chat: a message, or a play that began between messages. */
private sealed interface ChatEntry {
    val at: Long

    class Message(val message: YmixChatMessage) : ChatEntry {
        override val at: Long get() = message.at
    }

    class Played(val play: YmixPlay, val current: Boolean) : ChatEntry {
        override val at: Long get() = play.startsAt
    }

    /** Ended plays in a row, shown as one line until the reader opens it. */
    class FoldedPlays(val plays: List<YmixPlay>) : ChatEntry {
        override val at: Long get() = plays.first().startsAt
    }
}

/** The room's messages with the plays this screen saw start, in time order (a play before messages of its own time). */
private fun chatEntries(chat: List<YmixChatMessage>, nowSeq: Long?, seen: List<YmixPlay>): List<ChatEntry> {
    val oldest = chat.firstOrNull()?.at ?: Long.MIN_VALUE
    val plays = seen.filter { it.startsAt >= oldest || it.seq == nowSeq }.map { ChatEntry.Played(it, current = it.seq == nowSeq) }
    return (plays + chat.map { ChatEntry.Message(it) }).sortedWith(compareBy<ChatEntry> { it.at }.thenBy { if (it is ChatEntry.Played) 0 else 1 })
}

/**
 * [entries] with each run of [MIN_FOLDED_PLAYS] or more ended plays, no message between them, as one
 * [ChatEntry.FoldedPlays], unless [opened] holds the run's first seq. The current play never folds.
 */
private fun foldPlays(entries: List<ChatEntry>, opened: Set<Long>): List<ChatEntry> {
    val lines = ArrayList<ChatEntry>(entries.size)
    val run = ArrayList<ChatEntry.Played>()
    fun endRun() {
        if (run.size >= MIN_FOLDED_PLAYS && run.first().play.seq !in opened) lines += ChatEntry.FoldedPlays(run.map { it.play }) else lines += run
        run.clear()
    }
    for (entry in entries) {
        if (entry is ChatEntry.Played && !entry.current) {
            run += entry
        } else {
            endRun()
            lines += entry
        }
    }
    endRun()
    return lines
}

/**
 * The empty state and the chat's lines, newest first for a reversed list; a play shows as a line where it began.
 * [entries] is read only here, so the lines are built once a chat on screen needs them.
 */
private fun LazyListScope.chatItems(
    entries: State<List<ChatEntry>>,
    empty: Boolean,
    reported: Set<Long>,
    accountId: Long?,
    clock: YmixClock,
    actions: YmixActions,
    openedPlays: MutableSet<Long>,
) {
    if (empty) {
        item(key = "chat-empty") {
            Text(
                stringResource(Res.string.ymix_chat_empty),
                style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft, textAlign = TextAlign.Center),
                modifier = Modifier.fillMaxWidth().padding(DesignSpacing.Space24),
            )
        }
    }
    items(entries.value.asReversed(), key = ::chatKey) { entry ->
        when (entry) {
            is ChatEntry.Played -> PlayedLine(entry.play, entry.current)
            is ChatEntry.FoldedPlays -> FoldedPlaysLine(entry.plays.size) { openedPlays += entry.plays.first().seq }
            is ChatEntry.Message -> ChatRow(
                entry.message,
                clock,
                reported = entry.message.id in reported,
                mine = accountId != null && entry.message.userId == accountId,
                signedIn = accountId != null,
                actions = actions,
            )
        }
    }
}

private fun chatKey(entry: ChatEntry): String = when (entry) {
    is ChatEntry.Message -> "chat:" + entry.message.id
    is ChatEntry.Played -> "play:" + entry.play.seq
    is ChatEntry.FoldedPlays -> "plays:" + entry.plays.first().seq
}

/** A play in the chat: "Playing now · title · won with N votes" for the current one, the title and votes before. */
@Composable
private fun PlayedLine(play: YmixPlay, current: Boolean) {
    Text(
        listOfNotNull(
            stringResource(Res.string.ymix_playing_now).takeIf { current },
            play.title,
            play.score?.let { pluralStringResource(Res.plurals.ymix_won_with, it, formatCount(it)) },
        ).joinToString(" · "),
        style = TextStyle(fontSize = 12.sp, color = YmixAccent, textAlign = TextAlign.Center),
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space4)
            .clip(RoundedCornerShape(8.dp)).background(YmixAccentSoft).padding(DesignSpacing.Space8),
    )
}

/** A folded run of plays, in [PlayedLine]'s pill: "+ Played N songs", opened in place by a tap. */
@Composable
private fun FoldedPlaysLine(count: Int, onOpen: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space4)
            .clip(RoundedCornerShape(8.dp)).background(YmixAccentSoft).clickable(role = Role.Button, onClick = onOpen)
            .padding(DesignSpacing.Space8),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(Res.string.ymix_chat_played_songs, formatCount(count)), style = TextStyle(fontSize = 12.sp, color = YmixAccent))
        Icon(Icons.Default.ExpandMore, null, Modifier.size(16.dp), tint = YmixAccent)
    }
}

/** Under the chat: the composer, the muted line for a Premium account, or for the rest the bar inviting them in. */
@Composable
private fun ChatFooter(me: YmixMe?, signedIn: Boolean, ui: YmixRoomUi) {
    Box(
        Modifier.fillMaxWidth()
            .padding(start = YmixMetrics.ChatBarInset, end = YmixMetrics.ChatBarInset, top = DesignSpacing.Space8, bottom = DesignSpacing.Space8),
    ) {
        when {
            me?.canChat == true -> ChatComposer(ui.actions)
            signedIn && me != null && me.premium -> MutedLine()
            !signedIn -> ChatInvite(stringResource(Res.string.ymix_sign_in), ui.onSignIn)
            else -> ChatInvite(stringResource(Res.string.ymix_store_get_tickets), ui.onStore)
        }
    }
}

/** The composer's pill for an account that may not write now. */
@Composable
private fun MutedLine() {
    Row(
        Modifier.fillMaxWidth().heightIn(min = YmixMetrics.ComposerHeight).clip(RoundedCornerShape(YmixMetrics.ComposerCorner))
            .background(DesignColors.SettingsCard).padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Icon(Icons.Outlined.SpeakerNotesOff, null, Modifier.size(YmixMetrics.SendIcon), tint = DesignColors.InkSoft)
        Text(stringResource(Res.string.ymix_chat_muted), style = TextStyle(fontSize = 14.sp, color = DesignColors.InkSoft))
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ChatRow(message: YmixChatMessage, clock: YmixClock, reported: Boolean, mine: Boolean, signedIn: Boolean, actions: YmixActions) {
    val scope = rememberCoroutineScope()
    var menu by remember { mutableStateOf(false) }
    val canMenu = signedIn && !reported
    Row(
        Modifier.fillMaxWidth()
            .combinedClickable(enabled = canMenu, onLongClick = { menu = true }, onClick = {})
            .padding(start = DesignSpacing.Space16, end = DesignSpacing.Space8, top = DesignSpacing.Space4, bottom = DesignSpacing.Space4),
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        val badge = message.badge
        if (badge != null) {
            Avatar(message.nickname, YmixMetrics.ChatAvatar, badgeColors(badge).ink, DesignColors.Surface)
        } else {
            Avatar(message.nickname, YmixMetrics.ChatAvatar, avatarColor(message.nickname))
        }
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2)) {
                Text(
                    message.nickname,
                    style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                badge?.let { BadgeChip(it) }
                ChatAge(clock, message.at)
            }
            Text(
                if (reported) stringResource(Res.string.ymix_chat_reported) else message.text,
                style = TextStyle(
                    fontSize = 14.sp,
                    color = if (reported) DesignColors.InkSoft else DesignColors.InkStrong,
                    fontStyle = if (reported) FontStyle.Italic else FontStyle.Normal,
                ),
            )
        }
        if (canMenu) {
            Box {
                ActionIcon(Icons.Default.MoreVert, stringResource(Res.string.ymix_chat_options), iconSize = 18.dp, hitSize = 36.dp) { menu = true }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, properties = keyboardKeepingMenuProperties()) {
                    if (mine) {
                        DropdownMenuItem(
                            text = { Text(stringResource(Res.string.ymix_chat_delete)) },
                            leadingIcon = { Icon(Icons.Outlined.Delete, null) },
                            onClick = {
                                menu = false
                                scope.launch { attempt(actions, "delete message") { actions.room.deleteMessage(message) } }
                            },
                        )
                        return@DropdownMenu
                    }
                    DropdownMenuItem(
                        text = { Text(stringResource(Res.string.ymix_chat_report)) },
                        leadingIcon = { Icon(Icons.Outlined.Flag, null) },
                        onClick = {
                            menu = false
                            scope.launch { attempt(actions, "report message") { actions.room.reportMessage(message); actions.say(getString(Res.string.ymix_reported)) } }
                        },
                    )
                    if (message.userId != null) {
                        DropdownMenuItem(
                            text = { Text(stringResource(Res.string.ymix_chat_block, message.nickname)) },
                            leadingIcon = { Icon(Icons.Default.Close, null) },
                            onClick = {
                                menu = false
                                scope.launch { attempt(actions, "block") { actions.room.block(message); actions.say(getString(Res.string.ymix_blocked, message.nickname)) } }
                            },
                        )
                    }
                }
            }
        }
    }
}

/** For a menu opened while typing: on Android a plain focusable one closes the keyboard. */
internal expect fun keyboardKeepingMenuProperties(): PopupProperties

/** The chat's field, a pill that grows with the message and sends it (CI-chat); Enter sends too. */
@Composable
private fun ChatComposer(actions: YmixActions) {
    val scope = rememberCoroutineScope()
    var draft by remember { mutableStateOf("") }
    var sending by remember { mutableStateOf(false) }
    val interactions = remember { MutableInteractionSource() }
    val focused by interactions.collectIsFocusedAsState()
    val ready = draft.isNotBlank() && !sending
    val shape = RoundedCornerShape(YmixMetrics.ComposerCorner)
    fun send() {
        if (!ready) return
        sending = true
        scope.launch {
            val sent = sendChat(actions, draft.trim())
            if (sent) draft = ""
            sending = false
        }
    }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        if (ChatLink.containsMatchIn(draft)) {
            Text(
                stringResource(Res.string.ymix_chat_links),
                style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft),
                modifier = Modifier.padding(horizontal = DesignSpacing.Space16),
            )
        }
        Row(
            Modifier.fillMaxWidth().clip(shape).background(DesignColors.FieldPill)
                .border(1.dp, if (focused) YmixAccent else Color.Transparent, shape),
            verticalAlignment = Alignment.Bottom,
        ) {
            BasicTextField(
                value = draft,
                onValueChange = { text ->
                    val entered = text.length == draft.length + 1 && '\n' in text
                    if (entered) send() else draft = text.replace('\n', ' ').takeCodePoints(CHAT_MAX_CHARS)
                },
                modifier = Modifier.weight(1f).align(Alignment.CenterVertically).tvTextFieldDpad(singleLine = true),
                textStyle = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, color = DesignColors.Ink),
                maxLines = CHAT_MAX_LINES,
                cursorBrush = SolidColor(YmixAccent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                keyboardActions = KeyboardActions(onSend = { send() }),
                interactionSource = interactions,
                decorationBox = { field ->
                    Box(Modifier.padding(start = DesignSpacing.Space16, top = YmixMetrics.ChatBarInset, bottom = YmixMetrics.ChatBarInset)) {
                        if (draft.isEmpty()) {
                            Text(
                                stringResource(Res.string.ymix_chat_input),
                                style = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, color = DesignColors.InkSecondary),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        field()
                    }
                },
            )
            val left = CHAT_MAX_CHARS - draft.count { !it.isLowSurrogate() }
            if (left <= CHAT_CHARS_LEFT_SHOWN) {
                Box(Modifier.height(YmixMetrics.ComposerHeight).padding(start = DesignSpacing.Space8), contentAlignment = Alignment.Center) {
                    Text(left.toString(), style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Bold, color = YmixAccent))
                }
            }
            Box(
                Modifier.size(YmixMetrics.ComposerHeight).clip(CircleShape).clickable(enabled = ready, role = Role.Button) { send() }
                    .a11yActionLabel(stringResource(Res.string.ymix_chat_send)),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    Modifier.size(YmixMetrics.SendButton).clip(CircleShape).background(if (ready) YmixAccent else Color.Transparent),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        Icons.AutoMirrored.Filled.Send,
                        null,
                        Modifier.offset(x = YmixMetrics.SendIconShift).size(YmixMetrics.SendIcon),
                        tint = if (ready) OnYmixAccent else DesignColors.InkFaint,
                    )
                }
            }
        }
    }
}

/**
 * Under the chat for an account that isn't Premium (CI-locked): what opens the chat, and [onClick] the way there (the
 * ticket shop, which says to buy in the Android app where the shell can't sell; sign-in while signed out).
 */
@Composable
private fun ChatInvite(button: String, onClick: (() -> Unit)?) {
    val shape = RoundedCornerShape(YmixMetrics.InviteCorner)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(DesignColors.SettingsCard).border(1.dp, DesignColors.Divider, shape)
            .padding(horizontal = YmixMetrics.ChatBarInset, vertical = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(YmixMetrics.ChatBarInset),
    ) {
        Box(Modifier.size(YmixMetrics.InvitePlate).clip(CircleShape).background(YmixAccentSoft), contentAlignment = Alignment.Center) {
            Icon(Icons.AutoMirrored.Outlined.Chat, null, Modifier.size(YmixMetrics.InviteIcon), tint = YmixAccent)
        }
        Column(Modifier.weight(1f)) {
            Text(
                stringResource(Res.string.ymix_chat_join_title),
                style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong),
                modifier = Modifier.semantics { heading() },
            )
            Text(
                stringResource(Res.string.ymix_chat_join_body),
                style = TextStyle(fontSize = 12.sp, lineHeight = 16.sp, color = DesignColors.InkMuted),
            )
        }
        onClick?.let { GreenButton(button, it, Modifier.widthIn(max = YmixMetrics.InviteButtonMaxWidth)) }
    }
}

@Composable
private fun Avatar(name: String, size: Dp, color: Color, ink: Color = Color.White) {
    Box(Modifier.size(size).clip(CircleShape).background(color), contentAlignment = Alignment.Center) {
        Text(
            name.firstCodePoint()?.uppercase().orEmpty(),
            style = TextStyle(fontSize = (size.value * 0.44f).sp, fontWeight = FontWeight.Bold, color = ink),
        )
    }
}

private val AvatarColors = listOf(0xFF5B6CB8, 0xFFB8456B, 0xFF2F8A6B, 0xFF9A5B2F, 0xFF6B6B6B, 0xFF7A4FB0, 0xFF2F6F9A)

private fun avatarColor(name: String): Color = Color(AvatarColors[(name.hashCode() and Int.MAX_VALUE) % AvatarColors.size])

/** How long ago [at] was, by the minute. */
@Composable
private fun ChatAge(clock: YmixClock, at: Long) {
    val minutes by remember(clock, at) { derivedStateOf { (clock.now - at) / 60_000 } }
    Text(chatAge(minutes), style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft))
}

@Composable
private fun chatAge(minutes: Long): String {
    return when {
        minutes < 1 -> stringResource(Res.string.ymix_chat_now)
        minutes < 60 -> stringResource(Res.string.ymix_chat_minutes_ago, minutes.toInt())
        minutes < 24 * 60 -> stringResource(Res.string.ymix_chat_hours_ago, (minutes / 60).toInt())
        else -> stringResource(Res.string.ymix_chat_days_ago, (minutes / (24 * 60)).toInt())
    }
}

/** The search page: find a video and vote for it; a video the room's filter would refuse says why up front. */
@Composable
private fun NominateBar(graph: AppGraph, query: String, onQuery: (String) -> Unit, onSubmit: () -> Unit, onBack: () -> Unit) {
    var field by remember { mutableStateOf(TextFieldValue(query, TextRange(query.length))) }
    val voice = rememberVoiceQuery(graph, graph.logger?.fork("ymix-nominate"))
    fun set(text: String) {
        field = TextFieldValue(text, TextRange(text.length))
        onQuery(text)
    }
    SearchInputBar(
        field,
        onValue = {
            field = it
            onQuery(it.text)
        },
        onSubmit = {
            voice.stop()
            onSubmit()
        },
        onBack = onBack,
        placeholder = stringResource(Res.string.ymix_nominate_search),
        onVoice = graph.speechToText?.let { listen ->
            {
                voice.toggle(listen, onPartial = ::set) { text ->
                    set(text)
                    voice.stop()
                    onSubmit()
                }
            }
        },
        voiceFirst = platformIsTelevision,
        voiceListening = voice.status == VoiceStatus.Listening,
        voiceLevel = { voice.level.floatValue },
        voiceHint = stringResource(
            when (voice.status) {
                VoiceStatus.Idle -> Res.string.voice_search_press_ok
                VoiceStatus.Listening -> Res.string.voice_search_listening
                VoiceStatus.Missed -> Res.string.voice_search_missed
            },
        ),
    )
}

/**
 * The search results the room's length rule lets in. A song in the chart shows its rank and votes live, the others
 * their votes or cooldown from the room's watch on them; what a result can't tell (not music, region, …) shows on its
 * row once Vote checked it.
 */
@Composable
private fun NominatePage(
    graph: AppGraph,
    room: YmixRoomView,
    clock: YmixClock,
    submitted: String?,
    refusals: Map<String, UiText>,
    votes: VoteActions,
    actions: YmixActions,
) {
    var found by remember { mutableStateOf<List<YtFeedItem>?>(null) }
    val rules = room.rules
    val results = remember(found, rules) { found?.filter { rules.fits(it.durationMs) } }
    LaunchedEffect(results) { actions.room.watch(results.orEmpty().map { it.id }) }
    DisposableEffect(actions.room) { onDispose { actions.room.watch(emptyList()) } }
    var failure by remember { mutableStateOf<UiText?>(null) }
    LaunchedEffect(submitted) {
        val q = submitted ?: return@LaunchedEffect
        found = null
        failure = null
        try {
            val page = graph.engines.search(query = q, logger = actions.log)
            found = page.sections.flatMap { it.items }
                .filter { it.kind == YtFeedItem.KIND_VIDEO && !it.live }
                .distinctBy { it.id }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            actions.log?.captureUnlessEnvironmental(e, "ymix: search failed")
            failure = errorText(e.errorCode() ?: "network")
            found = emptyList()
        }
    }
    Column(Modifier.fillMaxSize().background(DesignColors.Surface)) {
        NominateHeader(room, clock)
        val list = results
        when {
            submitted != null && list == null -> Box(Modifier.fillMaxWidth().padding(DesignSpacing.Space24), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = YmixAccent) }
            failure != null -> Text(failure!!.resolve(), style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted), modifier = Modifier.padding(DesignSpacing.Space16))
            list != null && list.isEmpty() -> Text(stringResource(Res.string.ymix_nothing_found), style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted), modifier = Modifier.padding(DesignSpacing.Space16))
            list != null -> {
                val positions by remember(room) { derivedStateOf { room.chartTop.withIndex().associate { (index, candidate) -> candidate.videoId to index } } }
                val roomLabel = roomName(room.roomId)
                LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
                    items(list, key = { it.id }) { item ->
                        val position = positions[item.id]
                        val watched = if (position == null) room.watched[item.id] else null
                        val score = position?.let { room.chartTop[it].score } ?: watched?.score?.takeIf { it > 0 }
                        val cooldownUntil = watched?.cooldownUntil
                        val cooldownMinutes = remember(clock, cooldownUntil) {
                            derivedStateOf { cooldownUntil?.let { until -> (until - clock.now).takeIf { it > 0 }?.let(::minutesLabel) } }
                        }.value
                        val status = when {
                            room.now?.videoId == item.id -> stringResource(Res.string.ymix_playing_now)
                            room.next?.videoId == item.id -> stringResource(Res.string.ymix_locked_in)
                            else -> null
                        }
                        val run = votes.run(item.id)
                        val liveMine = room.myVotes.ticketsOn(item.id)
                        val mine = run?.mine(liveMine) ?: liveMine
                        val box = when {
                            cooldownMinutes != null -> VoteBoxState.Cooling(cooldownMinutes)
                            mine > 0 -> VoteBoxState.Voted(run?.count(score) ?: score, mine, run?.runCount ?: 0)
                            else -> VoteBoxState.Votable(score)
                        }
                        NominateRow(
                            item,
                            rankLine = position?.takeIf { status == null }?.let { stringResource(Res.string.ymix_rank_in, it + 1, roomLabel) },
                            refusal = refusals[item.id]?.resolve()
                                ?: cooldownMinutes?.takeIf { status == null }?.let { stringResource(Res.string.ymix_error_cooldown, it) },
                            status = status,
                            box = box,
                            onVote = { votes.one(item.id) },
                            onMore = { votes.more(item.id, item.title) },
                        )
                    }
                }
            }
        }
    }
}

/** "Voting in Global · free ticket ready · only songs of 2–10 min are shown". */
@Composable
private fun NominateHeader(room: YmixRoomView, clock: YmixClock) {
    val name = roomName(room.roomId)
    val votingIn = stringResource(Res.string.ymix_nominate_voting_in, name)
    val me = room.me
    val freeReady by remember(me, clock) { derivedStateOf { me?.freeTicketReady(clock.now) == true } }
    val ticket = when {
        me == null -> null
        freeReady -> stringResource(Res.string.ymix_nominate_ticket_ready)
        me.paidTickets > 0 -> pluralStringResource(Res.plurals.ymix_nominate_tickets, me.paidTickets, me.paidTickets)
        else -> stringResource(Res.string.ymix_nominate_ticket_in, clockLabel(me.freeTicketAt - clock.now))
    }
    val fit = stringResource(Res.string.ymix_nominate_only_fit)
    val text = buildAnnotatedString {
        val at = votingIn.indexOf(name)
        if (at < 0) {
            append(votingIn)
        } else {
            append(votingIn.substring(0, at))
            withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = DesignColors.InkStrong)) { append(name) }
            append(votingIn.substring(at + name.length))
        }
        listOfNotNull(ticket, fit).forEach {
            append(" · ")
            append(it)
        }
    }
    Text(
        text,
        style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted),
        modifier = Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space4, bottom = DesignSpacing.Space8),
    )
}

@Composable
private fun NominateRow(item: YtFeedItem, rankLine: String?, refusal: String?, status: String?, box: VoteBoxState, onVote: () -> Unit, onMore: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 72.dp).padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
    ) {
        Box(Modifier.size(YmixMetrics.SearchThumbWidth, YmixMetrics.SearchThumbHeight).clip(RoundedCornerShape(6.dp)).background(DesignColors.Placeholder)) {
            ThumbImage(item.thumbs, RoundedCornerShape(6.dp))
            item.duration?.let { DurationTag(it, Modifier.align(Alignment.BottomEnd)) }
        }
        Column(Modifier.weight(1f)) {
            Text(item.title, style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium, color = DesignColors.InkStrong), maxLines = 2, overflow = TextOverflow.Ellipsis)
            (item.channelTitle ?: item.subtitleLine1)?.let {
                Text(it, style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            rankLine?.let {
                Text(it, style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Medium, color = YmixAccentInk), modifier = Modifier.padding(top = DesignSpacing.Space2))
            }
            refusal?.let {
                Text(it, style = TextStyle(fontSize = 12.sp, color = RefusalInk), modifier = Modifier.padding(top = DesignSpacing.Space2))
            }
        }
        if (status != null) {
            Text(
                status,
                style = TextStyle(fontSize = 12.sp, color = DesignColors.InkMuted, textAlign = TextAlign.End),
                modifier = Modifier.widthIn(max = 96.dp),
            )
        } else {
            VoteBox(box, onVote, onMore)
        }
    }
}

/** The room list: everyone can listen anywhere; votes count in Global and the caller's own country. */
@Composable
private fun RoomsDialog(room: YmixRoom, current: String?, log: Logger?, onPick: (String) -> Unit, onDismiss: () -> Unit) {
    var rooms by remember { mutableStateOf<List<YmixRoomInfo>?>(null) }
    var failure by remember { mutableStateOf<UiText?>(null) }
    LaunchedEffect(room) {
        try {
            rooms = room.rooms()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            log?.captureUnlessEnvironmental(e, "ymix: room list failed")
            failure = ymixErrorText(e)
        }
    }
    ElevatedBarDialog(
        title = stringResource(Res.string.ymix_rooms_title),
        onDismiss = onDismiss,
        canScrollBackward = false,
        canScrollForward = false,
        buttons = { DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss) },
    ) {
        Column(Modifier.fillMaxWidth().padding(vertical = DesignSpacing.Space8)) {
            Text(
                stringResource(Res.string.ymix_rooms_hint),
                style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft),
                modifier = Modifier.padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space8),
            )
            val list = rooms
            when {
                failure != null -> Text(failure!!.resolve(), style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted), modifier = Modifier.padding(DesignSpacing.DialogRowHorizontal))
                list == null -> Box(Modifier.fillMaxWidth().padding(DesignSpacing.Space24), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = YmixAccent) }
                else -> LazyColumn(Modifier.heightIn(max = 420.dp)) {
                    val voting = list.filter { it.canVote }
                    val others = list.filterNot { it.canVote }
                    items(voting, key = { it.id }) { info -> RoomRow(info, current == info.id, ownCountry = info.id != GLOBAL_ROOM) { onPick(info.id) } }
                    if (others.isNotEmpty()) {
                        item {
                            Text(
                                stringResource(Res.string.ymix_rooms_other),
                                style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkMuted, letterSpacing = 0.6.sp),
                                modifier = Modifier.padding(start = DesignSpacing.DialogRowHorizontal, end = DesignSpacing.DialogRowHorizontal, top = DesignSpacing.Space16, bottom = DesignSpacing.Space4),
                            )
                        }
                        items(others, key = { it.id }) { info -> RoomRow(info, current == info.id, ownCountry = false) { onPick(info.id) } }
                    }
                }
            }
        }
    }
}

@Composable
private fun RoomRow(info: YmixRoomInfo, current: Boolean, ownCountry: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().background(if (current) YmixAccentSoft else Color.Transparent).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
    ) {
        val global = info.id == GLOBAL_ROOM
        Box(
            Modifier.size(40.dp).clip(CircleShape).background(if (global) YmixAccent else DesignColors.FieldPill),
            contentAlignment = Alignment.Center,
        ) {
            if (global) {
                Icon(Icons.Outlined.Public, null, tint = OnYmixAccent)
            } else {
                Text(info.id, style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong))
            }
        }
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
                Text(roomName(info.id), style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Medium, color = DesignColors.InkStrong))
                if (ownCountry) {
                    Text(
                        stringResource(Res.string.ymix_your_country),
                        style = TextStyle(fontSize = 10.sp, fontWeight = FontWeight.Bold, color = YmixAccent, letterSpacing = 0.4.sp),
                        modifier = Modifier.background(YmixAccentSoft, RoundedCornerShape(4.dp)).padding(horizontal = DesignSpacing.Space4, vertical = DesignSpacing.Space2),
                    )
                }
            }
            Text(
                listOfNotNull(stringResource(Res.string.ymix_listening, formatCount(info.listeners)), info.now?.title).joinToString(" · "),
                style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        when {
            current -> Icon(Icons.Default.Check, stringResource(Res.string.ymix_current_room), tint = YmixAccent)
            !info.canVote -> Icon(Icons.Outlined.Headphones, stringResource(Res.string.ymix_listen_only), Modifier.size(18.dp), tint = DesignColors.InkSoft)
        }
    }
}

@Composable
private fun NoTicketDialog(me: YmixMe?, freeTicketMs: Long, clock: YmixClock, onGetTickets: (() -> Unit)?, onVote: () -> Unit, onDismiss: () -> Unit) {
    val held by remember(me, clock) { derivedStateOf { me?.tickets(clock.now) ?: 0 } }
    val ready = held > 0
    ElevatedBarDialog(
        title = stringResource(if (ready) Res.string.ymix_free_ticket_ready else Res.string.ymix_no_ticket_title),
        onDismiss = onDismiss,
        canScrollBackward = false,
        canScrollForward = false,
        buttons = {
            if (ready) {
                onGetTickets?.let { open -> DialogSecondaryButton(stringResource(Res.string.ymix_store_get_tickets), onClick = open) }
                Spacer(Modifier.weight(1f))
                DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss)
                TextButton(onClick = onVote) { Text(stringResource(Res.string.ymix_vote), color = YmixAccent) }
            } else {
                DialogSecondaryButton(stringResource(Res.string.ymix_no_ticket_wait), onClick = onDismiss)
                onGetTickets?.let { open -> TextButton(onClick = open) { Text(stringResource(Res.string.ymix_store_get_tickets), color = YmixAccent) } }
            }
        },
    ) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space16),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
        ) {
            Box(Modifier.size(64.dp).clip(CircleShape).background(YmixAccentSoft), contentAlignment = Alignment.Center) {
                Icon(Icons.Outlined.ConfirmationNumber, null, Modifier.size(30.dp), tint = YmixAccent)
            }
            Text(
                stringResource(Res.string.ymix_no_ticket_body, minutesLabel(freeTicketMs)),
                style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted, textAlign = TextAlign.Center),
            )
            if (ready) {
                Text(
                    pluralStringResource(Res.plurals.ymix_shop_you_have, held, formatCount(held)),
                    style = TextStyle(fontSize = 20.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong, textAlign = TextAlign.Center),
                    modifier = Modifier.padding(top = DesignSpacing.Space8),
                )
            } else if (me != null) {
                Text(
                    stringResource(Res.string.ymix_next_free_ticket),
                    style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Medium, color = DesignColors.InkMuted, letterSpacing = 0.5.sp),
                    modifier = Modifier.padding(top = DesignSpacing.Space8),
                )
                Countdown(clock, me.freeTicketAt, TextStyle(fontSize = 44.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong))
            }
            Text(
                stringResource(Res.string.ymix_no_ticket_support),
                style = TextStyle(fontSize = 13.sp, color = DesignColors.Ink),
                modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(DesignColors.SurfaceElevated).padding(DesignSpacing.Space16),
            )
        }
    }
}

/**
 * A vote, through a captcha when the service asks for one (then sent again); true when it went through. The song's
 * claim goes with it when the room lacks the song (`known` false) or refuses the vote `meta_required` (then sent once
 * more with it); a refusal the filter answers on the claim sends nothing. A refusal goes to [onRefusal], anything else
 * (reading the claim included) is said in the snackbar.
 */
private suspend fun vote(
    actions: YmixActions,
    graph: AppGraph,
    videoId: String,
    amount: Int,
    onNoTicket: () -> Unit,
    onRefusal: (YmixRefusal) -> Unit,
): Boolean {
    var needsClaim = actions.room.state.value.watched[videoId]?.known == false
    var meta: YmixVideoMeta? = null
    var captchaToken: String? = null
    while (true) {
        try {
            if (needsClaim && meta == null) {
                val claim = videoClaim(graph, videoId, actions.log)
                YmixFilter.reason(claim, actions.room.state.value.rules)?.let { local ->
                    onRefusal(YmixRefusal(local, 0))
                    return false
                }
                meta = claim
            }
            actions.room.vote(videoId, amount, meta, captchaToken)
            return true
        } catch (e: CancellationException) {
            throw e
        } catch (required: CaptchaRequired) {
            captchaToken = when (val outcome = actions.solveCaptcha(required.ticket)) {
                is CaptchaOutcome.Passed -> outcome.token
                CaptchaOutcome.Renew -> null
                CaptchaOutcome.Cancelled -> return false
            }
        } catch (refusal: YmixRefusal) {
            when {
                refusal.reason == "meta_required" && !needsClaim -> needsClaim = true
                refusal.reason == "no_ticket" -> {
                    onNoTicket()
                    return false
                }
                else -> {
                    onRefusal(refusal)
                    return false
                }
            }
        } catch (e: Exception) {
            actions.log?.captureUnlessEnvironmental(e, if (needsClaim && meta == null) "ymix: video meta for a vote failed" else "ymix: vote failed")
            actions.say(ymixErrorText(e).load())
            return false
        }
    }
}

/** The app's own reading of [videoId] for a vote's claim. */
private suspend fun videoClaim(graph: AppGraph, videoId: String, log: Logger?): YmixVideoMeta {
    val meta = graph.engines.extractVideoMeta(videoId, log)
    return YmixVideoMeta(
        title = meta.title,
        channel = meta.channel,
        channelId = meta.channelId,
        durationMs = meta.durationMs,
        category = meta.category,
        familySafe = meta.familySafe,
        live = meta.live,
        countries = meta.countries,
        ageGated = meta.ageGated,
        notFound = meta.notFound,
    )
}

/** Posts [text]; true when it went out. */
private suspend fun sendChat(actions: YmixActions, text: String): Boolean {
    var captchaToken: String? = null
    while (true) {
        try {
            actions.room.chat(text, captchaToken)
            return true
        } catch (e: CancellationException) {
            throw e
        } catch (required: CaptchaRequired) {
            captchaToken = when (val outcome = actions.solveCaptcha(required.ticket)) {
                is CaptchaOutcome.Passed -> outcome.token
                CaptchaOutcome.Renew -> null
                CaptchaOutcome.Cancelled -> return false
            }
        } catch (refusal: YmixRefusal) {
            actions.say(ymixErrorText(refusal, chat = true).load())
            return false
        } catch (e: Exception) {
            actions.log?.captureUnlessEnvironmental(e, "ymix: chat failed")
            actions.say(ymixErrorText(e).load())
            return false
        }
    }
}

private suspend fun attempt(actions: YmixActions, what: String, block: suspend () -> Unit) {
    try {
        block()
    } catch (e: CancellationException) {
        throw e
    } catch (refusal: YmixRefusal) {
        actions.say(ymixErrorText(refusal).load())
    } catch (e: Exception) {
        actions.log?.captureUnlessEnvironmental(e, "ymix: $what failed")
        actions.say(ymixErrorText(e).load())
    }
}

/**
 * A failure for the user: a refusal as its own sentence, otherwise network / "Something went wrong (E…)". With
 * [serverNow], a cooldown refusal says when votes open.
 */
internal fun ymixErrorText(error: Throwable, chat: Boolean = false, serverNow: Long? = null): UiText {
    val code = error.errorCode() ?: "E94007"
    val reason = code.takeIf { it.startsWith(YmixRefusal.REFUSAL_PREFIX) }?.removePrefix(YmixRefusal.REFUSAL_PREFIX)
    val until = (error as? YmixRefusal)?.until
    if (reason == "cooldown" && until != null && serverNow != null && until > serverNow) {
        return UiText.Resource(Res.string.ymix_error_cooldown, minutesLabel(until - serverNow))
    }
    return reason?.let { refusalText(it, chat) }?.let { UiText.Resource(it) } ?: errorText(code)
}

private fun refusalText(reason: String, chat: Boolean): StringResource? = when (reason) {
    "unknown_room" -> Res.string.ymix_error_unknown_room
    "unauthorized" -> Res.string.ymix_error_signed_out
    "no_ticket" -> Res.string.ymix_error_no_ticket
    "refund_blocked" -> Res.string.ymix_error_refund_blocked
    "room_not_allowed" -> Res.string.ymix_error_room_not_allowed
    "vote_banned" -> Res.string.ymix_error_vote_banned
    "locked" -> Res.string.ymix_error_locked
    "cooldown" -> Res.string.ymix_error_cooldown_generic
    "not_found" -> Res.string.ymix_error_not_found
    "not_music" -> Res.string.ymix_error_not_music
    "too_short" -> Res.string.ymix_error_too_short
    "too_long" -> if (chat) Res.string.ymix_error_chat_too_long else Res.string.ymix_error_too_long
    "live" -> Res.string.ymix_error_live
    "age" -> Res.string.ymix_error_age
    "region" -> Res.string.ymix_error_region
    "blocked" -> Res.string.ymix_error_blocked
    "not_premium" -> Res.string.ymix_chat_join_body
    "muted" -> Res.string.ymix_error_muted
    "too_fast" -> Res.string.ymix_error_too_fast
    "empty" -> Res.string.ymix_error_chat_empty
    "unknown_message" -> Res.string.ymix_error_unknown_message
    "too_many" -> Res.string.ymix_error_too_many
    "unavailable", "not_leader", "meta_required" -> Res.string.ymix_error_unavailable
    else -> null
}

internal fun formatCount(count: Int): String {
    val digits = count.toString()
    if (count < 1000) return digits
    return digits.reversed().chunked(3).joinToString(",").reversed()
}

/** The first [max] code points, as the service counts a message, never splitting a surrogate pair. */
private fun String.takeCodePoints(max: Int): String {
    if (length <= max) return this
    var end = 0
    var taken = 0
    while (end < length && taken < max) {
        end += if (this[end].isHighSurrogate() && end + 1 < length && this[end + 1].isLowSurrogate()) 2 else 1
        taken++
    }
    return if (end == length) this else substring(0, end)
}

/** Whole minutes, rounded up: "42 min". */
private fun minutesLabel(ms: Long): Int = ((ms + 59_999) / 60_000).toInt().coerceAtLeast(1)

private const val CLOCK_TICK_MS = 1_000L
private const val CHAT_MAX_CHARS = 200
private const val CHAT_MAX_LINES = 4

/** The composer counts down the characters left from here. */
private const val CHAT_CHARS_LEFT_SHOWN = 20

/** What the service takes out of a message. */
private val ChatLink = Regex(
    """(?:https?://|www\.)\S|\b[a-z0-9-]+\.(?:com|net|org|io|me|ly|gg|xyz|co|tv|app|link|site|info|biz|ru|id|in|br|vn|to|cc|us|uk|be|ws|top|live|shop|club)\b""",
    RegexOption.IGNORE_CASE,
)
