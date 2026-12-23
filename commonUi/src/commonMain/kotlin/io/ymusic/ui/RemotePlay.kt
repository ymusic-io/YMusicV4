package io.ymusic.ui

import io.ymusic.player.PlayableItem
import io.ymusic.player.Player
import io.ymusic.player.QueueSource
import io.ymusic.remoteplay.RemoteController
import io.ymusic.remoteplay.RemoteDeviceIdentity
import io.ymusic.remoteplay.RemoteDevices
import io.ymusic.remoteplay.RemoteDevicesApi
import io.ymusic.remoteplay.RemoteHost
import io.ymusic.remoteplay.RemoteLiveHost
import io.ymusic.remoteplay.defaultRemoteDeviceName
import io.ymusic.remoteplay.remoteDeviceName
import io.ymusic.settings.AppSettings
import io.ymusic.settings.SettingsStore
import io.ymusic.settings.flow
import io.ymusic.ymusicaccount.YmusicAccountState
import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.log.Logger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlin.concurrent.Volatile

/**
 * Remote play among the devices of one ymusic account, against its service: [devices] is this device controlling
 * another, and a TV or desktop ([hosts]) lets itself be controlled.
 *
 * Such a device publishes itself, listens on the local network and serves [player] to its controllers while an
 * account is signed in and [AppSettings.remoteControlAllowed] is on; once either turns false it stops listening and
 * withdraws its record. An app that merely closes withdraws nothing: the account lists the device as offline.
 * [queueSource] rebuilds the source of a queue a controller sent, from its resume token. [onPlayTaken] runs on the
 * main thread each time a controller put a song up ([RemoteHost]). [player] is this device's
 * own, and [live] its own live mode, which a controller then steers. [scope] is a main one: the player is driven on it.
 */
class RemotePlay internal constructor(
    api: RemoteDevicesApi,
    accounts: YmusicAccounts,
    player: Player,
    settings: SettingsStore,
    queueSource: (resumeToken: String, queued: List<PlayableItem>) -> QueueSource?,
    scope: CoroutineScope,
    logger: Logger?,
    onPlayTaken: () -> Unit = {},
    live: RemoteLiveHost? = null,
) {
    /** Whether others may control this device: a TV or a desktop. */
    val hosts: Boolean = !platformUsesTouch

    private val kind = if (platformIsTelevision) RemoteDeviceIdentity.KIND_TV else RemoteDeviceIdentity.KIND_DESKTOP

    @Volatile
    private var deviceName: String? = null

    private val naming = scope.launch(Dispatchers.IO) {
        deviceName = remoteDeviceName(defaultRemoteDeviceName(), fallback = "").ifEmpty { null }
    }

    /**
     * The controlling end: the account's devices, the connection to the one picked, and that device as a player.
     * Nothing routes the app's own playback through it yet.
     */
    val devices = RemoteDevices(
        api,
        accounts::sessionToken,
        accounts::sessionEnded,
        scope,
        logger,
        controllerName = { deviceName },
        controllerId = accounts::installId,
    )

    private val host = if (hosts) RemoteHost(player, ::identity, scope, queueSource = queueSource, onPlayTaken = onPlayTaken, live = live) else null

    /** The devices controlling this one now. */
    val controllers: StateFlow<List<RemoteController>> = host?.controllers ?: MutableStateFlow(emptyList())

    init {
        if (host != null) {
            scope.launch {
                val signedIn = accounts.state.map { it is YmusicAccountState.SignedIn }
                combine(signedIn, settings.flow(AppSettings.remoteControlAllowed)) { signed, allowed -> signed && allowed }
                    .distinctUntilChanged()
                    .collectLatest { published ->
                        if (!published) {
                            devices.unpublish()
                            return@collectLatest
                        }
                        naming.join()
                        while (true) {
                            devices.publish(host, ::identity)
                            // It returns when its session ended; one that replaced it without a sign-out is published next.
                            delay(REPUBLISH_WAIT_MS)
                        }
                    }
            }
        }
    }

    private fun identity() = RemoteDeviceIdentity(deviceName ?: kind, kind)

    private companion object {
        const val REPUBLISH_WAIT_MS = 30_000L
    }
}
