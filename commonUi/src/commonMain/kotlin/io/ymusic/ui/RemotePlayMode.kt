package io.ymusic.ui

import androidx.compose.runtime.mutableStateOf
import io.ymusic.player.Player
import io.ymusic.remoteplay.RemoteCapability
import io.ymusic.remoteplay.RemoteCommand
import io.ymusic.remoteplay.RemoteConnection
import io.ymusic.remoteplay.RemoteDevice
import io.ymusic.remoteplay.RemoteDevices
import io.ymusic.remoteplay.RemoteDevicesRefusal
import io.ymusic.remoteplay.RemoteLostReason
import io.ymusic.remoteplay.RemotePlayer
import io.ymusic.remoteplay.RemoteRefusal
import io.ymusic.remoteplay.RemoteRefusalReason
import io.ymusic.remoteplay.RemoteVersionGap
import io.ymusic.ymix.YmixStation
import io.ymusic.ymusicaccount.YmusicAccountState
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import projectcommon.error.errorCode
import projectcommon.log.captureUnlessEnvironmental
import kotlin.math.roundToInt
import kotlin.time.TimeSource

/** Where playing on another device of the ymusic account stands. */
sealed interface RemotePlayState {
    data object Off : RemotePlayState

    /** Asked for [device] and not through yet: this device still plays for itself. */
    data class Connecting(val device: RemoteDevice) : RemotePlayState

    /** Every control of the app drives [device]. [reconnecting] while a lost connection is being made again. */
    data class On(val device: RemoteDevice, val reconnecting: Boolean) : RemotePlayState
}

/** The account's devices this one plays on ([RemotePlay.playsOn]), as last listed. */
sealed interface RemoteDeviceList {
    data object Loading : RemoteDeviceList

    class Loaded(val devices: List<RemoteDevice>) : RemoteDeviceList

    class Failed(val code: String) : RemoteDeviceList
}

/**
 * The last try to reach device [deviceId] gave up; [code] when the failure has one, [gap] when the two apps share no
 * version of the protocol, [taken] when the device turned this one away.
 */
class RemoteConnectFailure(val deviceId: Long, val code: String?, val gap: RemoteVersionGap? = null, val taken: RemotePlayMessage.Taken? = null)

/** Something the mode has to tell the user, wherever they are in the app. [device] is the device's name. */
sealed interface RemotePlayMessage {
    /** A file that exists only on this device was to play on [device]. */
    class LocalFile(val device: String) : RemotePlayMessage

    /** A ymix station was to play while another device plays. */
    data object Stations : RemotePlayMessage

    /** [device] went away; the app is back on its own player. */
    class Disconnected(val device: String) : RemotePlayMessage

    /** [device] follows a station of its own, whose queue only that device changes. */
    class Locked(val device: String) : RemotePlayMessage

    class Refused(val device: String) : RemotePlayMessage

    /** [device]'s app, or this one, is too old for the other. */
    class Update(val device: String, val gap: RemoteVersionGap) : RemotePlayMessage

    /**
     * Another device, [controller] when it gave its name, controls [device]: one controls it at a time. With
     * [playingOn], [device] plays on that device itself, and nobody controls it meanwhile.
     */
    class Taken(val device: String, val controller: String?, val playingOn: String? = null) : RemotePlayMessage
}

/**
 * "Play on TV": the one switch between this device's player and another device of the ymusic account, over
 * [RemotePlay.devices]. While [state] is [RemotePlayState.On], [player] holds that device and [RoutedPlayer] sends
 * every control there; what the app shows is what that device reports, never what was just asked of it.
 *
 * On the way in [localPlayer] is paused, keeping its queue for the way out, and that queue is offered to the device,
 * which takes it only while it plays nothing of its own. A device switched to from another one played on is offered
 * nothing: the app shows what it plays. What the device does not list among its capabilities is not asked of it.
 * This device's own live mode ends on the way in and [liveAllowed] keeps it from starting. A device that follows
 * stations for its controller ([RemoteCapability.LIVE]) is handed the station this one followed, on the same terms as
 * the queue, and steered from then on ([YmixServices.live]); a device already following a station is offered nothing
 * and shown as it is. To any other device a station is not offered and cannot be played.
 *
 * A connection that broke is given [RECONNECT_GRACE_MS] to come back before the mode is left; a device that went
 * offline ends it at once. [scope] is a main one.
 */
class RemotePlayMode internal constructor(
    ymix: StateFlow<YmixServices?>,
    private val localPlayer: Player,
    private val scope: CoroutineScope,
    logger: Logger?,
) {
    private val log = logger?.fork("remote-play-mode")

    private val mutableState = MutableStateFlow<RemotePlayState>(RemotePlayState.Off)
    val state: StateFlow<RemotePlayState> = mutableState.asStateFlow()

    /** The name of the device played on; null while this device plays for itself. */
    internal val playingOn: StateFlow<String?> = ComputedState(state) { (state.value as? RemotePlayState.On)?.device?.name }

    private val mutablePlayer = MutableStateFlow<Player?>(null)

    /** The device played on, as a player; null while this device plays for itself. */
    internal val player: StateFlow<Player?> = mutablePlayer.asStateFlow()

    private val mutableDevices = MutableStateFlow<RemoteDeviceList>(RemoteDeviceList.Loading)
    val devices: StateFlow<RemoteDeviceList> = mutableDevices.asStateFlow()

    private val mutableFailure = MutableStateFlow<RemoteConnectFailure?>(null)
    val failure: StateFlow<RemoteConnectFailure?> = mutableFailure.asStateFlow()

    private val mutableSignedIn = MutableStateFlow(false)

    /** A ymusic account is signed in: without one there are no devices to list. */
    val signedIn: StateFlow<Boolean> = mutableSignedIn.asStateFlow()

    private val mutableMessages = MutableSharedFlow<RemotePlayMessage>(extraBufferCapacity = 8)
    val messages: SharedFlow<RemotePlayMessage> = mutableMessages.asSharedFlow()

    private val mutableVolumeSteps = MutableStateFlow(0)

    /** Counts [stepVolume]s that were taken: the device's volume goes on show for a moment at each. */
    val volumeSteps: StateFlow<Int> = mutableVolumeSteps.asStateFlow()

    /** The device picker is open. */
    val pickerOpen = mutableStateOf(false)

    private var services: YmixServices? = null
    private var wanted: RemoteDevice? = null

    /** This device's own playback went to a device played on, and the mode was not left since: nothing more is offered. */
    private var handedOver = false
    private var graceJob: Job? = null
    private var offJob: Job? = null
    private var listJob: Job? = null
    private var offerJob: Job? = null

    /** The volumes last asked of the device: key presses that come before its answer add up. */
    private var askedVolume: Asked<Float>? = null
    private var askedDeviceVolume: Asked<Int>? = null

    /** The device's system volume when this one began to play on it: the volume keys never lower it further. */
    private var startDeviceVolume: Int? = null
    private var startVolumeJob: Job? = null

    init {
        scope.launch {
            ymix.collectLatest { current ->
                reset()
                services = current
                val remote = current?.remotePlay ?: return@collectLatest
                coroutineScope {
                    launch { remote.devices.connection.collect { onConnection(remote.devices, it) } }
                    launch { remote.devices.player.refusals.collect(::onRefusal) }
                    launch {
                        current.accounts.state.map { it is YmusicAccountState.SignedIn }.distinctUntilChanged().collect { signedIn ->
                            mutableSignedIn.value = signedIn
                            if (signedIn) {
                                refresh()
                            } else {
                                listJob?.cancel()
                                mutableDevices.value = RemoteDeviceList.Loading
                                if (wanted != null) end(remote.devices, lost = true)
                            }
                        }
                    }
                }
            }
        }
    }

    /** Reads the account's devices again; [devices] keeps its last list while it does. Nothing on a TV. */
    fun refresh() {
        val remote = services?.remotePlay?.takeIf { it.controls } ?: return
        if (listJob?.isActive == true) return
        listJob = scope.launch {
            mutableDevices.value = try {
                RemoteDeviceList.Loaded(remote.devices.list().filter(remote::playsOn))
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (refusal: RemoteDevicesRefusal) {
                log?.log(Logger.Level.WARN, "remote play: listing the devices was refused", refusal)
                RemoteDeviceList.Failed(refusal.code)
            } catch (error: Exception) {
                log?.captureUnlessEnvironmental(error, "remote play: listing the devices failed")
                RemoteDeviceList.Failed(error.errorCode() ?: "E95007")
            }
        }
    }

    /**
     * Plays on [device] from now on, once it is reached. Another device played on is left: with [stopPlayback] it is
     * first told to stop and to empty its queue, as [leave] does; otherwise it plays on. One asked for and not reached
     * yet plays nothing from this device, and is simply dropped. Only a device reached from this device's own
     * playback is offered its queue.
     */
    fun connect(device: RemoteDevice, stopPlayback: Boolean) {
        val remote = services?.remotePlay ?: return
        val state = mutableState.value
        val current = when (state) {
            is RemotePlayState.On -> state.device
            is RemotePlayState.Connecting -> state.device
            RemotePlayState.Off -> null
        }
        if (current?.id == device.id) return
        if (!device.online || device.versionGap != null) return
        graceJob?.cancel()
        offerJob?.cancel()
        mutableFailure.value = null
        wanted = device
        mutablePlayer.value = null
        mutableState.value = RemotePlayState.Connecting(device)
        remote.devices.connect(device, stopPlayback = stopPlayback && state is RemotePlayState.On)
    }

    /**
     * Back to this device's own player. With [stopPlayback] the other device is first told to stop and to empty its
     * queue; otherwise it plays on.
     */
    fun leave(stopPlayback: Boolean) {
        val remote = services?.remotePlay ?: return
        wanted = null
        handedOver = false
        graceJob?.cancel()
        offerJob?.cancel()
        mutablePlayer.value = null
        mutableState.value = RemotePlayState.Off
        remote.devices.leave(stopPlayback)
    }

    /** The hardware volume keys are the other device's volume ([stepVolume]): it is played on, and takes a volume. */
    val takesVolumeKeys: Boolean get() = volumePlayer() != null

    private fun volumePlayer(): RemotePlayer? {
        if (mutablePlayer.value == null) return null
        return services?.remotePlay?.devices?.player?.takeIf { RemoteCapability.VOLUME in it.capabilities.value }
    }

    /**
     * A hardware volume key while another device plays: one step of the player's volume there, a twentieth, or of the
     * device's system volume. Up raises the player's to its maximum, then the system's; down lowers the system's to
     * [startDeviceVolume], then the player's. False, the key being the system's, while this device plays for itself.
     */
    fun stepVolume(up: Boolean): Boolean {
        val remote = volumePlayer() ?: return false
        val volume = askedVolume?.unanswered() ?: remote.config.value.volume
        val device = remote.deviceVolume.value
        val deviceVolume = askedDeviceVolume?.unanswered() ?: device?.value ?: 0
        val stepsDevice = device != null && if (up) volume >= 1f else deviceVolume > (startDeviceVolume ?: deviceVolume)
        if (device != null && stepsDevice) {
            val next = (deviceVolume + if (up) 1 else -1).coerceIn(0, device.max)
            askedDeviceVolume = Asked(next)
            remote.setDeviceVolume(next)
        } else {
            val steps = (volume * VOLUME_STEPS).roundToInt() + if (up) 1 else -1
            val next = steps.coerceIn(0, VOLUME_STEPS).toFloat() / VOLUME_STEPS
            askedVolume = Asked(next)
            remote.volume = next
        }
        mutableVolumeSteps.value++
        return true
    }

    /**
     * Asked by this device's own live mode before it takes the player; false, with a message, while another device
     * plays: one that follows stations itself is steered instead and never gets here.
     */
    internal fun liveAllowed(): Boolean {
        if (mutableState.value !is RemotePlayState.On) return true
        mutableMessages.tryEmit(RemotePlayMessage.Stations)
        return false
    }

    private fun reset() {
        wanted = null
        handedOver = false
        graceJob?.cancel()
        offJob?.cancel()
        listJob?.cancel()
        offerJob?.cancel()
        mutablePlayer.value = null
        mutableState.value = RemotePlayState.Off
        mutableDevices.value = RemoteDeviceList.Loading
        mutableFailure.value = null
        mutableSignedIn.value = false
    }

    private fun onConnection(devices: RemoteDevices, connection: RemoteConnection) {
        offJob?.cancel()
        val wanted = wanted ?: return
        val device = when (connection) {
            is RemoteConnection.ConnectingLan -> connection.device
            is RemoteConnection.WaitingForDevice -> connection.device
            is RemoteConnection.ConnectedLan -> connection.device
            is RemoteConnection.ConnectedRelay -> connection.device
            is RemoteConnection.Lost -> connection.device
            RemoteConnection.Off -> {
                // Off from a leave that came before the connect asked for, or the session ended under it.
                offJob = scope.launch {
                    delay(OFF_SETTLE_MS)
                    if (devices.connection.value is RemoteConnection.Off) end(devices, lost = true)
                }
                return
            }
        }
        if (device.id != wanted.id) return
        val on = mutableState.value is RemotePlayState.On
        when (connection) {
            is RemoteConnection.ConnectedLan, is RemoteConnection.ConnectedRelay -> {
                graceJob?.cancel()
                if (!on) enter(devices)
                mutablePlayer.value = devices.player
                mutableState.value = RemotePlayState.On(device, reconnecting = false)
            }
            is RemoteConnection.Lost -> {
                val gap = when (connection.reason) {
                    RemoteLostReason.UpdateDevice -> RemoteVersionGap.PeerTooOld
                    RemoteLostReason.UpdateThis -> RemoteVersionGap.ThisTooOld
                    else -> null
                }
                val taken = if (connection.reason == RemoteLostReason.Taken) {
                    RemotePlayMessage.Taken(device.name, connection.controller, connection.playingOn)
                } else {
                    null
                }
                when {
                    !on -> {
                        mutableFailure.value = RemoteConnectFailure(device.id, connection.code, gap, taken)
                        end(devices, lost = false)
                    }
                    gap != null -> {
                        end(devices, lost = false)
                        mutableMessages.tryEmit(RemotePlayMessage.Update(device.name, gap))
                    }
                    taken != null -> {
                        end(devices, lost = false)
                        mutableMessages.tryEmit(taken)
                    }
                    connection.reason == RemoteLostReason.DeviceOff || connection.reason == RemoteLostReason.Refused -> end(devices, lost = true)
                    else -> reconnecting(devices, device)
                }
            }
            else -> if (on) reconnecting(devices, device) else mutableState.value = RemotePlayState.Connecting(device)
        }
    }

    private fun enter(devices: RemoteDevices) {
        val own = services?.localLive
        val station = services?.room?.state?.value?.roomId?.takeIf { own?.following?.value == true && YmixStation.isStationId(it) }
        own?.stop()
        val queue = localPlayer.queue.value
        val positionMs = localPlayer.progress.value.positionMs
        localPlayer.pause()
        askedVolume = null
        askedDeviceVolume = null
        startDeviceVolume = null
        startVolumeJob?.cancel()
        startVolumeJob = scope.launch { startDeviceVolume = devices.player.deviceVolume.filterNotNull().first().value }
        if (handedOver) return
        handedOver = true
        val ownQueue = queue.queueId?.startsWith(YMIX_QUEUE_PREFIX) != true
        if (!ownQueue && station == null) return
        offerJob = scope.launch {
            // The device's first state: a command sent before it has no session to ride.
            devices.player.device.first { it != null }
            when {
                devices.player.live.value != null -> Unit
                station != null -> devices.player.liveJoin(station, ifIdle = true)
                ownQueue -> devices.player.offer(queue, positionMs)
            }
        }
    }

    private fun reconnecting(devices: RemoteDevices, device: RemoteDevice) {
        mutableState.value = RemotePlayState.On(device, reconnecting = true)
        if (graceJob?.isActive == true) return
        graceJob = scope.launch {
            delay(RECONNECT_GRACE_MS)
            end(devices, lost = true)
        }
    }

    private fun end(devices: RemoteDevices, lost: Boolean) {
        val state = mutableState.value
        wanted = null
        handedOver = false
        graceJob?.cancel()
        offerJob?.cancel()
        mutablePlayer.value = null
        mutableState.value = RemotePlayState.Off
        devices.leave(stopPlayback = false)
        if (lost && state is RemotePlayState.On) mutableMessages.tryEmit(RemotePlayMessage.Disconnected(state.device.name))
    }

    private fun onRefusal(refusal: RemoteRefusal) {
        val device = (mutableState.value as? RemotePlayState.On)?.device?.name ?: return
        // The offer is the mode's own: a device that keeps its queue is the answer, not a failure to word.
        if (refusal.command == RemoteCommand.OFFER) return
        if (refusal.command == RemoteCommand.LIVE_JOIN && refusal.reason == RemoteRefusalReason.BUSY) return
        val message = when (refusal.reason) {
            RemoteRefusalReason.LOCAL_ITEM -> RemotePlayMessage.LocalFile(device)
            RemoteRefusalReason.LOCKED -> RemotePlayMessage.Locked(device)
            // A broken connection shows as reconnecting; an entry already gone, or a station already left, needs no word.
            RemoteRefusalReason.NOT_CONNECTED, RemoteRefusalReason.UNKNOWN_ENTRY, RemoteRefusalReason.NOT_LIVE -> return
            else -> RemotePlayMessage.Refused(device)
        }
        log?.log(Logger.Level.WARN, "remote play: ${refusal.command} refused: ${refusal.reason}")
        mutableMessages.tryEmit(message)
    }

    private companion object {
        const val RECONNECT_GRACE_MS = 30_000L

        /** A leave's Off reaches here before the connect behind it changes it; one that stays is the session's end. */
        const val OFF_SETTLE_MS = 3_000L

        class Asked<T>(private val value: T) {
            private val at = TimeSource.Monotonic.markNow()

            /** The value, while it stands in for the device's report of it. */
            fun unanswered(): T? = value.takeIf { at.elapsedNow().inWholeMilliseconds < VOLUME_ANSWER_MS }
        }

        const val VOLUME_STEPS = 20

        /** As long as the volume last asked stands in for the device's report of it. */
        const val VOLUME_ANSWER_MS = 1_000L
    }
}
