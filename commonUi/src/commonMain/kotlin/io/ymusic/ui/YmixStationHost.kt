package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.Sensors
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.sp
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_close
import io.ymusic.ui.resources.ymix_cd_play_now
import io.ymusic.ui.resources.ymix_delete
import io.ymusic.ui.resources.ymix_delete_body
import io.ymusic.ui.resources.ymix_delete_station
import io.ymusic.ui.resources.ymix_delete_title
import io.ymusic.ui.resources.ymix_deleted
import io.ymusic.ui.resources.ymix_edit
import io.ymusic.ui.resources.ymix_edit_station
import io.ymusic.ui.resources.ymix_go_live
import io.ymusic.ui.resources.ymix_host_on_air_until
import io.ymusic.ui.resources.ymix_jump_body
import io.ymusic.ui.resources.ymix_jump_title
import io.ymusic.ui.resources.ymix_just_for_me
import io.ymusic.ui.resources.ymix_not_music_note
import io.ymusic.ui.resources.ymix_on_air_now
import io.ymusic.ui.resources.ymix_play_now
import io.ymusic.ui.resources.ymix_stop
import io.ymusic.ui.resources.ymix_stop_body
import io.ymusic.ui.resources.ymix_stop_station
import io.ymusic.ui.resources.ymix_stop_title
import io.ymusic.ui.resources.ymix_stopped
import io.ymusic.ui.resources.ymix_your_station_off_air
import io.ymusic.ui.resources.ymix_your_station_on_air
import io.ymusic.ymix.YmixMyStation
import io.ymusic.ymix.YmixRefusal
import io.ymusic.ymix.YmixStation
import io.ymusic.ymix.YmixStationOffReason
import io.ymusic.ymix.YmixStationPlaylist
import io.ymusic.ymix.YmixStationVideo
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.getString
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource
import projectcommon.log.captureUnlessEnvironmental

/** The host's dialogs, one at a time. */
internal sealed interface HostDialog {
    class Jump(val video: YmixStationVideo) : HostDialog

    data object GoLive : HostDialog

    data object Stop : HostDialog

    data object Delete : HostDialog
}

/**
 * The station screen as its creator sees it (ST-host*.dc.html): the whole playlist with each
 * video's flags, Play now for everyone or just for the creator, and the station's Edit, Stop, Go live and Delete.
 */
@Stable
internal class StationHost(
    val stationId: String,
    private val ymix: YmixServices,
    private val voting: YmixVoting,
    private val scope: CoroutineScope,
    private val log: Logger?,
    private val say: (String) -> Unit,
) {
    var playlist by mutableStateOf<YmixStationPlaylist?>(null)
        private set
    var failure by mutableStateOf<UiText?>(null)
        private set
    var dialog by mutableStateOf<HostDialog?>(null)
    var busy by mutableStateOf(false)
        private set
    var asking by mutableStateOf(false)
        private set
    private val ui get() = ymix.stationsUi

    /** The account's view of this station, from My stations' list. */
    val mine: YmixMyStation? get() = ui.mine.items?.firstOrNull { it.station.id == stationId }

    suspend fun load() {
        try {
            playlist = ymix.stations.playlist(stationId)
            failure = null
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            log?.captureUnlessEnvironmental(error, "ymix: host playlist failed")
            failure = stationErrorText(error)
        }
    }

    fun retry() {
        scope.launch { load() }
    }

    fun edit(seed: YmixStation?) = ui.openEditor(stationId, seed)

    fun jump(video: YmixStationVideo) = act("station jump") {
        ymix.stations.jump(stationId, video.track.videoId)
        dialog = null
        load()
    }

    /** [video] plays for the creator alone, out of sync; the station plays on for everyone else. */
    fun justForMe(video: YmixStationVideo) {
        ymix.room.join(stationId)
        ymix.live.playOwn(video.track)
        dialog = null
    }

    /** Go live? once what it takes is read ([asking] meanwhile), or the ticket store when the account lacks the ticket it takes. */
    fun askGoLive() = act("station live cost") {
        asking = true
        try {
            if (voting.canAskGoLive(stationId)) dialog = HostDialog.GoLive
        } finally {
            asking = false
        }
    }

    fun goLive(station: YmixStation) = act("station go live", onRefusal = { refusal -> voting.goLiveRefused(refusal).also { if (it) dialog = null } }) {
        val title = station.title
        ui.mine.onAirChanged(ymix.stations.goLive(stationId))
        dialog = null
        say(getString(Res.string.ymix_on_air_now, title))
    }

    fun stop(title: String) = act("station stop") {
        ui.mine.onAirChanged(ymix.stations.stop(stationId))
        dialog = null
        say(getString(Res.string.ymix_stopped, title))
    }

    fun delete() = act("station delete") {
        ymix.stations.delete(stationId)
        dialog = null
        say(getString(Res.string.ymix_deleted))
        ui.mine.drop(stationId)
        ui.closeStation(stationId)
    }

    private fun act(what: String, onRefusal: (YmixRefusal) -> Boolean = { false }, block: suspend () -> Unit) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                stationCall(log, what, say, onRefusal, block)
            } finally {
                busy = false
            }
        }
    }
}

/** The playlist read again whenever the play on now or the live order changes; My stations read once per account for the station's state. */
@Composable
internal fun HostRefresh(host: StationHost, ui: StationUi, ymix: YmixServices) {
    val stationsUi = ymix.stationsUi
    LaunchedEffect(host, stationsUi.accountId) { if (stationsUi.mine.items == null) stationsUi.mine.refresh() }
    LaunchedEffect(host, ui) {
        snapshotFlow { Triple(ui.now?.seq, ui.playlist, ui.station?.ver) }
            .distinctUntilChanged()
            .collectLatest {
                if (host.playlist != null) delay(REFRESH_DELAY_MS)
                host.load()
            }
    }
}

/** "● Your station · on air" under the title in the host's bar. */
@Composable
internal fun HostBarLine(onAir: Boolean) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2)) {
        Box(Modifier.size(StationMetrics.LiveDot - DesignSpacing.Space2).clip(RoundedCornerShape(50)).background(if (onAir) YmixAccent else DesignColors.InkFaint))
        Text(
            stringResource(if (onAir) Res.string.ymix_your_station_on_air else Res.string.ymix_your_station_off_air),
            style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Bold, color = if (onAir) YmixAccentInk else DesignColors.InkMuted),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** The host's ⋮: Edit station, Stop station or Go live, Save as YouTube playlist and Download, Delete station. */
@Composable
internal fun HostMenu(host: StationHost, station: YmixStation?, menu: StationMenuItems?) {
    Box {
        var open by remember { mutableStateOf(false) }
        StationMenuButton(menu) { open = true }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            DropdownMenuItem(
                text = { Text(stringResource(Res.string.ymix_edit_station)) },
                onClick = {
                    open = false
                    host.edit(station)
                },
            )
            if (station?.onAir == true) {
                DropdownMenuItem(
                    text = { Text(stringResource(Res.string.ymix_stop_station)) },
                    onClick = {
                        open = false
                        host.dialog = HostDialog.Stop
                    },
                )
            } else if (host.mine?.offReason != YmixStationOffReason.ADMIN) {
                DropdownMenuItem(
                    text = { Text(stringResource(Res.string.ymix_go_live)) },
                    onClick = {
                        open = false
                        host.askGoLive()
                    },
                )
            }
            menu?.let { StationMenuEntries(it) { open = false } }
            DropdownMenuItem(
                text = { Text(stringResource(Res.string.ymix_delete_station), color = RefusalInk) },
                onClick = {
                    open = false
                    host.dialog = HostDialog.Delete
                },
            )
        }
    }
}

/** How long it stays on air, and Edit: a strip under the radio card on a phone, a card under the player column. */
@Composable
internal fun HostStrip(ui: StationUi, host: StationHost, modifier: Modifier, card: Boolean) {
    Row(
        modifier.fillMaxWidth().then(
            if (card) {
                Modifier.clip(RoundedCornerShape(StationMetrics.ThumbCorner)).background(DesignColors.SettingsCard)
                    .padding(start = DesignSpacing.Space16, end = DesignSpacing.Space8 + DesignSpacing.Space4, top = DesignSpacing.Space8 + DesignSpacing.Space2, bottom = DesignSpacing.Space8 + DesignSpacing.Space2)
            } else {
                Modifier
            },
        ),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Icon(Icons.Outlined.Sensors, null, Modifier.size(CreatorMetrics.LineIcon), tint = DesignColors.InkSoft)
        Text(
            stringResource(Res.string.ymix_host_on_air_until),
            style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, color = DesignColors.InkSoft),
            modifier = Modifier.weight(1f),
        )
        OutlinedPill(stringResource(Res.string.ymix_edit), { host.edit(ui.station) }, icon = Icons.Default.Edit)
    }
}

/**
 * Up next as the host sees it: every video of the playlist from the one on for everyone on ([liveFirst]) with its
 * flags, tapped to play just for them, and Play now for everyone.
 */
@Composable
internal fun HostUpNextList(ui: StationUi, host: StationHost, list: UpNextListState, thumbWidth: Dp, modifier: Modifier) {
    val playlist = host.playlist
    val failure = host.failure
    Box(modifier) {
        when {
            playlist == null && failure != null -> ListMessage(failure.resolve(), onRetry = host::retry)
            playlist == null -> ListSpinner()
            else -> {
                val live = ui.liveVideoId
                val next = ui.nextVideoId
                val videos = remember(playlist, live, next) { playlist.videos.liveFirst(live, next) { it.track.videoId } }
                val notMusic = videos.any { it.state == YmixStationVideo.State.NOT_MUSIC }
                val playing = ui.playingVideoId ?: live
                val index = remember(videos, playing) { videos.indexOfFirst { it.track.videoId == playing } }
                val first = if (notMusic) 1 else 0
                FollowPlayingRow(list, if (index >= 0) index + first else index, playing, videos.firstOrNull()?.track?.videoId, first)
                LazyColumn(Modifier.fillMaxSize(), state = list.rows, contentPadding = PaddingValues(vertical = DesignSpacing.Space4)) {
                    if (notMusic) item(key = "not-music") { NotMusicNote(Modifier.padding(horizontal = DesignSpacing.Space8)) }
                    itemsIndexed(videos, key = { _, video -> video.track.videoId }) { index, video ->
                        Column {
                            StationRowHeading(index, startsLive = videos.first().track.videoId == live)
                            HostRow(ui, video, thumbWidth, onAir = ui.station?.onAir == true) { host.dialog = HostDialog.Jump(video) }
                        }
                    }
                }
            }
        }
    }
}

/** Why the creator sees videos flagged not music (FP-not-music*.dc.html): listeners never get them. */
@Composable
internal fun NotMusicNote(modifier: Modifier = Modifier) {
    Row(
        modifier.fillMaxWidth().padding(horizontal = DesignSpacing.Space8, vertical = DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Icon(Icons.Outlined.Info, null, Modifier.size(StationMetrics.ChipIcon - DesignSpacing.Space2), tint = DesignColors.InkSoft)
        Text(stringResource(Res.string.ymix_not_music_note), style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft))
    }
}

/** A video of the playlist with its flags, and the round Play now ([onJump]) unless it is the one on already. */
@Composable
private fun HostRow(ui: StationUi, video: YmixStationVideo, thumbWidth: Dp, onAir: Boolean, onJump: () -> Unit) {
    val track = video.track
    val playable = video.state.playable
    UpNextItem(
        ui,
        track,
        thumbWidth,
        onClick = { ui.onPick(track) }.takeIf { playable },
        thumbAlpha = if (playable) 1f else UNAVAILABLE_ALPHA,
        below = { VideoFlags(video.state, video.blockedIn, Modifier.padding(top = DesignSpacing.Space2)) },
    ) {
        val enabled = onAir && playable
        val description = stringResource(Res.string.ymix_cd_play_now, track.title)
        Box(
            Modifier.size(CreatorMetrics.RoundButton).focusClip(RoundedCornerShape(50)).background(DesignColors.FieldPill)
                .clickable(enabled = enabled, role = Role.Button, onClick = onJump)
                .semantics { contentDescription = description }
                .alpha(if (enabled) 1f else UNAVAILABLE_ALPHA),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Default.SkipNext, null, Modifier.size(CreatorMetrics.RoundIcon), tint = DesignColors.InkStrong)
        }
    }
}

/** The host's dialogs: Play now for everyone, Go live, Stop, Delete. */
@Composable
internal fun HostDialogs(host: StationHost, ui: StationUi) {
    val station = ui.station ?: return
    when (val dialog = host.dialog) {
        is HostDialog.Jump -> JumpDialog(
            dialog.video,
            ui.listeners ?: station.listeners,
            host.busy,
            onConfirm = { host.jump(dialog.video) },
            onJustForMe = { host.justForMe(dialog.video) },
            onDismiss = { host.dialog = null },
        )
        HostDialog.GoLive -> GoLiveDialog(
            station.title,
            liveCost = host.mine?.liveCost ?: 0,
            tickets = ui.me?.paidTickets,
            busy = host.busy,
            onConfirm = { host.goLive(station) },
            onDismiss = { host.dialog = null },
        )
        HostDialog.Stop -> StationConfirmDialog(
            stringResource(Res.string.ymix_stop_title),
            boldPart(stringResource(Res.string.ymix_stop_body, station.title), station.title),
            stringResource(Res.string.ymix_stop),
            busy = host.busy,
            onConfirm = { host.stop(station.title) },
            onDismiss = { host.dialog = null },
        )
        HostDialog.Delete -> StationConfirmDialog(
            stringResource(Res.string.ymix_delete_title),
            boldPart(stringResource(Res.string.ymix_delete_body, station.title), station.title),
            stringResource(Res.string.ymix_delete),
            busy = host.busy,
            onConfirm = host::delete,
            onDismiss = { host.dialog = null },
        )
        null -> {}
    }
}

/** Play now for everyone? (ST-jump*.dc.html): the video, who hears it, and that the order carries on from it; or just for me. */
@Composable
private fun JumpDialog(video: YmixStationVideo, listeners: Int, busy: Boolean, onConfirm: () -> Unit, onJustForMe: () -> Unit, onDismiss: () -> Unit) {
    val track = video.track
    ElevatedBarDialog(
        title = stringResource(Res.string.ymix_jump_title),
        onDismiss = { if (!busy) onDismiss() },
        canScrollBackward = false,
        canScrollForward = false,
        titleAction = { ActionIcon(Icons.Default.Close, stringResource(Res.string.cd_close), onClick = { if (!busy) onDismiss() }) },
        buttons = {
            // Measured last: a long label wraps instead of cutting Play now short.
            Box(Modifier.weight(1f, fill = false)) { DialogSecondaryButton(stringResource(Res.string.ymix_just_for_me), enabled = !busy, onClick = onJustForMe) }
            Spacer(Modifier.width(DesignSpacing.Space8))
            AccentPill(stringResource(Res.string.ymix_play_now), onConfirm, busy = busy, height = CreatorMetrics.DialogButtonHeight)
        },
    ) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space16),
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(StationMetrics.CardGap)) {
                WideVideoThumb(track.videoId, CreatorMetrics.AddThumbWidth)
                VideoLines(track.title, lengthAndChannel(track.channel, track.durationMs))
            }
            Text(
                pluralStringResource(Res.plurals.ymix_jump_body, listeners, formatCount(listeners)),
                style = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, color = DesignColors.Ink),
            )
        }
    }
}

/** Off air, its creator's way back: Go live (unless ymix took it off) and Edit. */
@Composable
internal fun HostOffAirActions(host: StationHost, station: YmixStation?) {
    Row(horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space2), modifier = Modifier.padding(top = DesignSpacing.Space8)) {
        if (host.mine?.offReason != YmixStationOffReason.ADMIN) {
            AccentPill(stringResource(Res.string.ymix_go_live), host::askGoLive, icon = Icons.Outlined.Sensors, busy = host.asking, height = CreatorMetrics.CompactPrimaryHeight)
        }
        OutlinedPill(stringResource(Res.string.ymix_edit), { host.edit(station) }, icon = Icons.Default.Edit, modifier = Modifier.padding(top = DesignSpacing.Space4))
    }
}

private const val UNAVAILABLE_ALPHA = 0.45f

/** A burst of changes (a jump: `now`, then the order) reads the playlist once. */
private const val REFRESH_DELAY_MS = 300L
