package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.HelpOutline
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.Devices
import androidx.compose.material.icons.outlined.Tv
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.remoteplay.RemoteCapability
import io.ymusic.remoteplay.RemoteController
import io.ymusic.remoteplay.RemoteDevice
import io.ymusic.remoteplay.RemoteDeviceIdentity
import io.ymusic.remoteplay.RemoteVersionGap
import io.ymusic.settings.SettingsStore
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_close
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.remote_play_busy
import io.ymusic.ui.resources.remote_play_cant_connect
import io.ymusic.ui.resources.remote_play_connected
import io.ymusic.ui.resources.remote_play_connecting
import io.ymusic.ui.resources.remote_play_disconnect
import io.ymusic.ui.resources.remote_play_disconnect_body
import io.ymusic.ui.resources.remote_play_disconnect_title
import io.ymusic.ui.resources.remote_play_disconnected
import io.ymusic.ui.resources.remote_play_empty
import io.ymusic.ui.resources.remote_play_empty_hint
import io.ymusic.ui.resources.remote_play_empty_tv
import io.ymusic.ui.resources.remote_play_empty_tv_hint
import io.ymusic.ui.resources.remote_play_keep_playing
import io.ymusic.ui.resources.remote_play_kind_desktop
import io.ymusic.ui.resources.remote_play_kind_tv
import io.ymusic.ui.resources.remote_play_local_file
import io.ymusic.ui.resources.remote_play_local_file_computer
import io.ymusic.ui.resources.remote_play_locked
import io.ymusic.ui.resources.remote_play_offline
import io.ymusic.ui.resources.remote_play_offline_help
import io.ymusic.ui.resources.remote_play_offline_why
import io.ymusic.ui.resources.remote_play_playing_on
import io.ymusic.ui.resources.remote_play_refused
import io.ymusic.ui.resources.remote_play_sign_in_first
import io.ymusic.ui.resources.remote_play_slow_hint
import io.ymusic.ui.resources.remote_play_stations
import io.ymusic.ui.resources.remote_play_stop_music
import io.ymusic.ui.resources.remote_play_taken
import io.ymusic.ui.resources.remote_play_taken_other
import io.ymusic.ui.resources.remote_play_title
import io.ymusic.ui.resources.remote_play_update_device
import io.ymusic.ui.resources.remote_play_update_this
import io.ymusic.ui.resources.remote_play_video_on_desktop
import io.ymusic.ui.resources.remote_play_video_on_tv
import io.ymusic.ui.resources.retry
import io.ymusic.ui.resources.ymix_sign_in
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.StateFlow
import org.jetbrains.compose.resources.stringResource

/** The device the app plays on while "Play on TV" is on; [sound] when it takes pitch, the equalizer and the sleep timer. */
internal class PlayingOn(val name: String, val kind: String, val reconnecting: Boolean, val sound: Boolean)

/** Null while this device plays for itself. */
internal val LocalPlayingOn = compositionLocalOf<PlayingOn?> { null }

/** Pitch, the equalizer and the sleep timer can be set: this device plays, or the one played on takes them. */
internal val PlayingOn?.takesSound: Boolean get() = this == null || sound

/** [capabilities]: what the device played on lists. */
internal fun RemotePlayState.playingOn(capabilities: Set<String>): PlayingOn? = (this as? RemotePlayState.On)?.let {
    PlayingOn(it.device.name, it.device.kind, it.reconnecting, sound = RemoteCapability.SOUND in capabilities)
}

/** A kind this build does not know is a device like any other, under a plain icon and no kind line. */
internal fun remoteDeviceIcon(kind: String): ImageVector = when (kind) {
    RemoteDeviceIdentity.KIND_DESKTOP -> Icons.Outlined.Computer
    RemoteDeviceIdentity.KIND_TV -> Icons.Outlined.Tv
    else -> Icons.Outlined.Devices
}

@Composable
private fun updateText(gap: RemoteVersionGap, device: String): String = when (gap) {
    RemoteVersionGap.PeerTooOld -> stringResource(Res.string.remote_play_update_device, device)
    RemoteVersionGap.ThisTooOld -> stringResource(Res.string.remote_play_update_this)
}

/** What the account page of a device that lets itself be controlled shows: its switch, and who controls it now. */
internal class RemoteControlPanel(val settings: SettingsStore, val controllers: StateFlow<List<RemoteController>>)

/** Null on a device that only controls others. */
internal val LocalRemoteControl = compositionLocalOf<RemoteControlPanel?> { null }

/** The side menu's "Play on TV": [device] names the device played on, [onClick] opens the picker. */
class PlayOnTvEntry(val device: String?, val onClick: () -> Unit)

/**
 * The side menu's entry on a device that plays on others ([RemotePlay.controls]) while there is something to pick: the
 * account has a device this one plays on, or one is being played on. Null otherwise.
 */
@Composable
internal fun rememberPlayOnTvEntry(graph: AppGraph): PlayOnTvEntry? {
    val remotePlay by graph.remotePlay.collectAsStateWithLifecycle()
    if (remotePlay?.controls != true) return null
    val mode = graph.remotePlayMode
    val state by mode.state.collectAsStateWithLifecycle()
    val devices by mode.devices.collectAsStateWithLifecycle()
    val listed = (devices as? RemoteDeviceList.Loaded)?.devices?.isNotEmpty() == true
    if (!listed && state is RemotePlayState.Off) return null
    val device = (state as? RemotePlayState.On)?.device?.name
    return remember(mode, device) { PlayOnTvEntry(device) { mode.pickerOpen.value = true } }
}

private suspend fun RemotePlayMessage.text(isComputer: Boolean): String = when (this) {
    is RemotePlayMessage.LocalFile -> UiText.Resource(if (isComputer) Res.string.remote_play_local_file_computer else Res.string.remote_play_local_file, device)
    RemotePlayMessage.Stations -> UiText.Resource(Res.string.remote_play_stations)
    is RemotePlayMessage.Disconnected -> UiText.Resource(Res.string.remote_play_disconnected, device)
    is RemotePlayMessage.Locked -> UiText.Resource(Res.string.remote_play_locked, device)
    is RemotePlayMessage.Refused -> UiText.Resource(Res.string.remote_play_refused, device)
    is RemotePlayMessage.Update -> when (gap) {
        RemoteVersionGap.PeerTooOld -> UiText.Resource(Res.string.remote_play_update_device, device)
        RemoteVersionGap.ThisTooOld -> UiText.Resource(Res.string.remote_play_update_this)
    }
    is RemotePlayMessage.Taken -> takenText()
}.load()

private fun RemotePlayMessage.Taken.takenText(): UiText = when {
    playingOn != null -> UiText.Resource(Res.string.remote_play_busy, device, playingOn)
    controller != null -> UiText.Resource(Res.string.remote_play_taken, device, controller)
    else -> UiText.Resource(Res.string.remote_play_taken_other, device)
}

/** The picker, the way out, the mode's messages and the played-on device's volume, over whatever screen is up. */
@Composable
internal fun RemotePlayHost(graph: AppGraph, showSnackbar: (String) -> Unit) {
    val mode = graph.remotePlayMode
    LaunchedEffect(mode) {
        mode.messages.collect { showSnackbar(it.text(isComputer = graph.remotePlay.value?.hosts == true)) }
    }
    var leaving by remember { mutableStateOf<Leaving?>(null) }
    var signingIn by remember { mutableStateOf(false) }
    val remotePlay by graph.remotePlay.collectAsStateWithLifecycle()
    if (mode.pickerOpen.value) {
        RemotePlayPicker(
            mode,
            tvsOnly = remotePlay?.hosts == true,
            onSwitch = { from, to -> leaving = Leaving(from, next = to) },
            onDisconnect = { leaving = Leaving(it, next = null) },
            onSignIn = { signingIn = true },
            onDismiss = { mode.pickerOpen.value = false },
        )
    }
    leaving?.let { asked ->
        val answer = { stopPlayback: Boolean ->
            leaving = null
            if (asked.next != null) {
                mode.connect(asked.next, stopPlayback)
            } else {
                mode.pickerOpen.value = false
                mode.leave(stopPlayback)
            }
        }
        DisconnectDialog(asked.device.name, onStop = { answer(true) }, onKeep = { answer(false) }, onDismiss = { leaving = null })
    }
    val ymix = graph.ymix.collectAsStateWithLifecycle().value
    if (signingIn && ymix != null) {
        YmusicAccountDialog(ymix.accounts, graph.logger, closeOnSignIn = true, purchases = ymix.purchases, onDismiss = { signingIn = false })
    }
    RemoteVolume(graph)
}

/** The disconnect dialog's question about [device]; [next] is the device picked to play on after it, if any. */
private class Leaving(val device: RemoteDevice, val next: RemoteDevice?)

/**
 * [tvsOnly]: this device plays on TVs only ([RemotePlay.playsOn]), as a computer does. A device picked while another is
 * played on goes to [onSwitch], which asks about the one played on first.
 */
@Composable
internal fun RemotePlayPicker(
    mode: RemotePlayMode,
    tvsOnly: Boolean,
    onSwitch: (from: RemoteDevice, to: RemoteDevice) -> Unit,
    onDisconnect: (RemoteDevice) -> Unit,
    onSignIn: () -> Unit,
    onDismiss: () -> Unit,
) {
    val state by mode.state.collectAsStateWithLifecycle()
    val listing by mode.devices.collectAsStateWithLifecycle()
    val failure by mode.failure.collectAsStateWithLifecycle()
    val signedIn by mode.signedIn.collectAsStateWithLifecycle()
    LaunchedEffect(mode, signedIn) {
        while (signedIn) {
            mode.refresh()
            delay(PICKER_REFRESH_MS)
        }
    }
    val onConnect = { device: RemoteDevice ->
        val playedOn = (mode.state.value as? RemotePlayState.On)?.device
        if (playedOn != null && playedOn.id != device.id) onSwitch(playedOn, device) else mode.connect(device, stopPlayback = false)
    }
    RemotePlayPickerDialog(state, listing, failure, signedIn, tvsOnly, onConnect, mode::refresh, onDisconnect, onSignIn, onDismiss)
}

@Composable
internal fun RemotePlayPickerDialog(
    state: RemotePlayState,
    listing: RemoteDeviceList,
    failure: RemoteConnectFailure?,
    signedIn: Boolean,
    tvsOnly: Boolean,
    onConnect: (RemoteDevice) -> Unit,
    onRetry: () -> Unit,
    onDisconnect: (RemoteDevice) -> Unit,
    onSignIn: () -> Unit,
    onDismiss: () -> Unit,
) {
    val on = state as? RemotePlayState.On
    val connecting = (state as? RemotePlayState.Connecting)?.device
    var slow by remember { mutableStateOf(false) }
    LaunchedEffect(connecting?.id) {
        slow = false
        if (connecting != null) {
            delay(SLOW_HINT_AFTER_MS)
            slow = true
        }
    }
    val scroll = rememberScrollState()
    ElevatedBarDialog(
        title = on?.let { stringResource(Res.string.remote_play_playing_on, it.device.name) } ?: stringResource(Res.string.remote_play_title),
        onDismiss = onDismiss,
        canScrollBackward = scroll.canScrollBackward,
        canScrollForward = scroll.canScrollForward,
        buttons = {
            if (on != null) {
                TextButton(
                    onClick = { onDisconnect(on.device) },
                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                ) { Text(stringResource(Res.string.remote_play_disconnect)) }
                Spacer(Modifier.weight(1f))
            }
            DialogSecondaryButton(stringResource(Res.string.cd_close), onClick = onDismiss)
        },
    ) {
        Column(Modifier.fillMaxWidth().verticalScroll(scroll).padding(vertical = DesignSpacing.Space8)) {
            val loaded = listing
            // The device played on or asked for stays on show while a list that lacks it loads or fails.
            val current = on?.device ?: connecting
            when {
                !signedIn -> PickerNote(stringResource(Res.string.remote_play_sign_in_first)) {
                    TextButton(onClick = onSignIn) { Text(stringResource(Res.string.ymix_sign_in)) }
                }
                loaded is RemoteDeviceList.Failed && current == null -> PickerNote(errorMessage(loaded.code)) {
                    TextButton(onClick = onRetry) { Text(stringResource(Res.string.retry)) }
                }
                loaded is RemoteDeviceList.Loading && current == null -> Box(Modifier.fillMaxWidth().padding(DesignSpacing.Space24), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(Modifier.size(PickerSpinner), color = DesignColors.Accent)
                }
                else -> {
                    val listed = (loaded as? RemoteDeviceList.Loaded)?.devices.orEmpty()
                    val devices = if (current != null && listed.none { it.id == current.id }) listOf(current) + listed else listed
                    if (devices.isEmpty() && tvsOnly) {
                        PickerNote(stringResource(Res.string.remote_play_empty_tv), stringResource(Res.string.remote_play_empty_tv_hint))
                    } else if (devices.isEmpty()) {
                        PickerNote(stringResource(Res.string.remote_play_empty), stringResource(Res.string.remote_play_empty_hint))
                    }
                    devices.forEach { device ->
                        val failed = failure?.takeIf { it.deviceId == device.id }
                        val gap = device.versionGap ?: failed?.gap
                        val status = when {
                            on?.device?.id == device.id -> if (on.reconnecting) DeviceStatus.Connecting else DeviceStatus.Connected
                            connecting?.id == device.id -> DeviceStatus.Connecting
                            !device.online -> DeviceStatus.Offline
                            gap != null -> DeviceStatus.Update
                            failed != null -> DeviceStatus.Failed
                            else -> DeviceStatus.Idle
                        }
                        DeviceRow(device, status, failed?.code, gap, failed?.taken) { onConnect(device) }
                    }
                    if (slow) {
                        Text(
                            stringResource(Res.string.remote_play_slow_hint),
                            style = TextStyle(fontSize = 12.sp, lineHeight = 17.sp, color = DesignColors.InkSecondary),
                            modifier = Modifier.padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space8),
                        )
                    }
                }
            }
        }
    }
}

private enum class DeviceStatus { Idle, Connecting, Connected, Failed, Offline, Update }

@Composable
private fun PickerNote(text: String, hint: String? = null, action: (@Composable () -> Unit)? = null) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space16),
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Text(text, style = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, color = DesignColors.Ink))
        hint?.let { Text(it, style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, color = DesignColors.InkSecondary)) }
        // A text button's label sits inside its own padding: pulled back, it starts on the text's edge.
        action?.let { Box(Modifier.offset(x = -TextButtonInset)) { it() } }
    }
}

@Composable
private fun DeviceRow(device: RemoteDevice, status: DeviceStatus, failureCode: String?, gap: RemoteVersionGap?, taken: RemotePlayMessage.Taken?, onConnect: () -> Unit) {
    val offline = status == DeviceStatus.Offline
    val accent = status == DeviceStatus.Connected || status == DeviceStatus.Connecting
    var helpShown by remember(device.id) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth()
                .then(if (status == DeviceStatus.Idle || status == DeviceStatus.Failed) Modifier.clickable(role = Role.Button, onClick = onConnect) else Modifier)
                .padding(start = DesignSpacing.Space24, end = DesignSpacing.Space16, top = DesignSpacing.Space8, bottom = DesignSpacing.Space8),
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                remoteDeviceIcon(device.kind),
                null,
                Modifier.size(DesignSpacing.Space24),
                tint = when {
                    status == DeviceStatus.Connected -> DesignColors.Accent
                    offline -> DesignColors.InkFaint
                    else -> DesignColors.InkMuted
                },
            )
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
                Text(
                    device.name,
                    style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = if (offline) DesignColors.InkFaint else DesignColors.Ink),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val line = when (status) {
                    DeviceStatus.Connecting -> stringResource(Res.string.remote_play_connecting)
                    DeviceStatus.Connected -> stringResource(Res.string.remote_play_connected)
                    DeviceStatus.Failed -> taken?.takenText()?.resolve() ?: failureCode?.let { errorMessage(it) } ?: stringResource(Res.string.remote_play_cant_connect)
                    DeviceStatus.Offline -> stringResource(Res.string.remote_play_offline)
                    DeviceStatus.Update -> gap?.let { updateText(it, device.name) }
                    DeviceStatus.Idle -> when (device.kind) {
                        RemoteDeviceIdentity.KIND_DESKTOP -> stringResource(Res.string.remote_play_kind_desktop)
                        RemoteDeviceIdentity.KIND_TV -> stringResource(Res.string.remote_play_kind_tv)
                        else -> null
                    }
                }
                if (line != null) Text(
                    line,
                    style = TextStyle(
                        fontSize = 13.sp,
                        lineHeight = 18.sp,
                        color = when {
                            accent -> DesignColors.Accent
                            status == DeviceStatus.Failed || status == DeviceStatus.Update -> MaterialTheme.colorScheme.error
                            offline -> DesignColors.InkFaint
                            else -> DesignColors.InkSecondary
                        },
                    ),
                )
            }
            when (status) {
                DeviceStatus.Connecting -> CircularProgressIndicator(
                    Modifier.padding(end = DesignSpacing.Space8).size(PickerRowSpinner),
                    color = DesignColors.Accent,
                    strokeWidth = DesignSpacing.Space2,
                )
                DeviceStatus.Offline -> ActionIcon(
                    Icons.AutoMirrored.Outlined.HelpOutline,
                    stringResource(Res.string.remote_play_offline_why),
                    tint = DesignColors.InkSecondary,
                    onClick = { helpShown = !helpShown },
                )
                else -> Unit
            }
        }
        if (offline && helpShown) {
            Text(
                stringResource(Res.string.remote_play_offline_help),
                style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, color = DesignColors.InkSecondary),
                modifier = Modifier.padding(start = PickerTextStart, end = DesignSpacing.Space24, bottom = DesignSpacing.Space8),
            )
        }
    }
}

/** Leaving the device: Keep playing at the start, then Cancel and Stop music, which also empties its queue, at the end. */
@Composable
internal fun DisconnectDialog(device: String, onStop: () -> Unit, onKeep: () -> Unit, onDismiss: () -> Unit) {
    ElevatedBarDialog(
        title = stringResource(Res.string.remote_play_disconnect_title, device),
        onDismiss = onDismiss,
        canScrollBackward = false,
        canScrollForward = false,
        buttons = {
            LeaveButtons(Modifier.weight(1f)) {
                LeaveAction(stringResource(Res.string.remote_play_keep_playing), DesignColors.InkSecondary, enabled = true, Alignment.CenterStart, onClick = onKeep)
                LeaveAction(stringResource(Res.string.dialog_cancel), DesignColors.InkSecondary, enabled = true, Alignment.Center, onClick = onDismiss)
                LeaveAction(stringResource(Res.string.remote_play_stop_music), DesignColors.Accent, enabled = true, Alignment.Center, onClick = onStop)
            }
        },
    ) {
        Text(
            stringResource(Res.string.remote_play_disconnect_body),
            style = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, color = DesignColors.Ink),
            modifier = Modifier.padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space16),
        )
    }
}

/**
 * The picture's place in Now Playing while another device plays: the cover, dimmed, under which device it is. Where
 * the video overlay can show ([VideoOverlayNative.armed]) its transport row takes the centre, and the labels sit above.
 */
@Composable
internal fun RemotePlayCover(playingOn: PlayingOn, artUrl: String?, modifier: Modifier = Modifier) {
    Box(modifier) {
        AudioOnlyCover(artUrl, Modifier.fillMaxSize())
        Box(Modifier.fillMaxSize().background(RemoteCoverScrim))
        Column(
            Modifier.align(if (VideoOverlayNative.armed) RemoteCoverLabelsAboveTransport else Alignment.Center)
                .padding(horizontal = DesignSpacing.Space24),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
        ) {
            Icon(remoteDeviceIcon(playingOn.kind), null, Modifier.size(RemoteCoverIcon), tint = Color.White)
            Text(
                stringResource(Res.string.remote_play_playing_on, playingOn.name),
                style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Color.White),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
            )
            val where = when {
                playingOn.reconnecting -> Res.string.remote_play_connecting
                playingOn.kind == RemoteDeviceIdentity.KIND_DESKTOP -> Res.string.remote_play_video_on_desktop
                playingOn.kind == RemoteDeviceIdentity.KIND_TV -> Res.string.remote_play_video_on_tv
                else -> null
            }
            if (where != null) Text(
                stringResource(where),
                style = TextStyle(fontSize = 12.sp, color = RemoteCoverSoftInk),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
            )
        }
    }
}

/** "Playing on <name>" in the artist line's place of a mini player. */
@Composable
internal fun PlayingOnLine(playingOn: PlayingOn, style: TextStyle) {
    Text(
        if (playingOn.reconnecting) stringResource(Res.string.remote_play_connecting) else stringResource(Res.string.remote_play_playing_on, playingOn.name),
        style = style.copy(color = DesignColors.Accent, fontWeight = FontWeight.SemiBold),
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

/** The played-on device's own volume, as it reports it, for a moment after each volume key. */
@Composable
private fun RemoteVolume(graph: AppGraph) {
    val mode = graph.remotePlayMode
    val steps by mode.volumeSteps.collectAsStateWithLifecycle()
    val playingOn = mode.state.collectAsStateWithLifecycle().value as? RemotePlayState.On
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(steps) {
        if (steps == 0) return@LaunchedEffect
        shown = true
        delay(VOLUME_SHOWN_MS)
        shown = false
    }
    if (!shown || playingOn == null) return
    val config by graph.player.config.collectAsStateWithLifecycle()
    Box(Modifier.fillMaxSize().statusBarsPadding().padding(top = DesignSpacing.Space16), contentAlignment = Alignment.TopCenter) {
        RemoteVolumePill(playingOn.device.kind, config.volume)
    }
}

@Composable
internal fun RemoteVolumePill(kind: String, volume: Float) {
    Row(
        Modifier.background(DesignColors.SurfaceElevated, RoundedCornerShape(DesignSpacing.Space24))
            .padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space8),
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(remoteDeviceIcon(kind), null, Modifier.size(RemoteVolumeIcon), tint = DesignColors.Accent)
        LinearProgressIndicator(
            progress = { volume },
            modifier = Modifier.width(RemoteVolumeBar).height(DesignSpacing.Space4).a11ySilent(),
            color = DesignColors.Accent,
            trackColor = DesignColors.OutlineSoft,
            strokeCap = StrokeCap.Round,
            drawStopIndicator = {},
            gapSize = 0.dp,
        )
        Text(
            "${(volume * 100).toInt()}",
            style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.Ink),
        )
    }
}

private const val PICKER_REFRESH_MS = 10_000L
private const val SLOW_HINT_AFTER_MS = 3_000L
private const val VOLUME_SHOWN_MS = 2_000L

private val PickerSpinner = 28.dp
private val PickerRowSpinner = 18.dp

/** Where a row's text starts: its start inset, the icon, and the gap after it. */
private val PickerTextStart = DesignSpacing.Space24 + DesignSpacing.Space24 + DesignSpacing.Space16

/** Material's text button pads its label by this much at each side. */
private val TextButtonInset = 12.dp

private val RemoteCoverScrim = Color.Black.copy(alpha = 0.62f)
private val RemoteCoverSoftInk = Color(0xFFDADADA)
private val RemoteCoverIcon = 36.dp
private val RemoteCoverLabelsAboveTransport = BiasAlignment(0f, -0.5f)
private val RemoteVolumeIcon = 18.dp
private val RemoteVolumeBar = 120.dp
