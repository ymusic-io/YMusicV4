package io.ymusic.ui

import io.ymusic.player.PlayableItem
import io.ymusic.player.Player
import io.ymusic.player.QueueSource
import io.ymusic.remoteplay.RemoteCapability
import io.ymusic.remoteplay.RemoteDeviceVolumeHost
import io.ymusic.remoteplay.RemoteDevicesApi
import io.ymusic.settings.SettingsStore
import io.ymusic.ymix.YmixApi
import io.ymusic.ymix.YmixRoom
import io.ymusic.ymix.YmixStations
import io.ymusic.ymix.YmixStore
import io.ymusic.ymusicaccount.YmusicAccountApi
import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import projectcommon.log.captureUnlessEnvironmental

/** The ymix service's clients at one base url, over the shell's HTTP stack; no [remote] leaves remote play off. */
class YmixClients(val accounts: YmusicAccountApi, val ymix: YmixApi, val remote: RemoteDevicesApi? = null)

/**
 * ymix at one service [url]: the ymusic account, the watched room, the store and what rides them, on this device's own
 * [player]. One at a time per process ([AppGraph.ymix]); [close] ends live mode and every job of them, the room's
 * socket included, once the url changes or goes. The account's session is kept in the settings, so the next instance
 * starts signed in. [playedOn] holds the device the app plays on while it plays on another ([RemotePlayMode]), and
 * [playingOn] its name.
 */
class YmixServices internal constructor(
    val url: String,
    clients: YmixClients,
    leaves: StateFlow<List<String>>,
    player: Player,
    settings: SettingsStore,
    storeBilling: StoreBilling?,
    parent: CoroutineScope,
    private val logger: Logger?,
    /** Asked before live mode takes [player]: false while the app plays on a device that follows no station for it. */
    liveAllowed: () -> Boolean = { true },
    playedOn: StateFlow<Player?> = MutableStateFlow(null),
    playingOn: StateFlow<String?> = MutableStateFlow(null),
    /** A controlling device put a song up on this one ([RemotePlay]). */
    onRemotePlayTaken: () -> Unit = {},
    deviceVolume: RemoteDeviceVolumeHost? = null,
    remoteQueueSource: (resumeToken: String, queued: List<PlayableItem>) -> QueueSource? = { _, _ -> null },
) {
    /** A main one: [live] calls the player. */
    private val scope = CoroutineScope(parent.coroutineContext + SupervisorJob(parent.coroutineContext.job))

    /** The ymusic account (ymix voting). */
    val accounts = YmusicAccounts(clients.accounts, settings, scope, logger)

    /** The played ymix room or station: the one [live] follows, the mini player and Now Playing show. */
    val room = YmixRoom(clients.ymix, accounts, settings, scope, logger, leaves)

    /**
     * A station on screen that [room] doesn't have ([holdPreview]): watched without listening, never played, and
     * nothing of it kept in the settings.
     */
    val preview = YmixRoom(clients.ymix, accounts, settings = null, scope, logger?.fork("ymix-preview"), leaves).apply { listen(false) }

    private val previewHolds = MutableStateFlow(0)

    /** The ymix store's service half. */
    val store = YmixStore(clients.ymix, accounts, room)

    /** ymix stations: browsing, likes and the creator's own; listening is [room]. */
    val stations = YmixStations(clients.ymix, accounts, room)

    /** Play purchases handed to the service; null without [StoreBilling]. */
    val purchases: YmixPurchases? = storeBilling?.let { billing ->
        YmixPurchases(billing, store, accounts, settings, scope, logger, badgeNow = { room.me.value?.badge })
    }

    /** "Claim Premium" for an owner of the Support Development app; null without [StoreBilling]. */
    val supporterClaim: SupporterClaim? = storeBilling?.let { billing -> SupporterClaim(billing, store, settings, scope, logger) }

    /** This device's own live mode: [player] following [room]. */
    val localLive = YmixLive(player, room, scope, logger, liveAllowed)

    /** Remote play among the account's devices; null where the shell gave no client for it. */
    val remotePlay: RemotePlay? = clients.remote?.let {
        RemotePlay(it, accounts, player, settings, remoteQueueSource, scope, logger, onRemotePlayTaken, StationLiveHost(localLive, room), playingOn, deviceVolume)
    }

    /**
     * Live mode as screens and controls use it: [localLive], or the one of the device the app plays on, where that
     * device follows stations for it ([RemoteCapability.LIVE]).
     */
    val live: LiveMode = remotePlay?.devices?.player?.let { remote ->
        val elsewhere = RemoteLiveMode(remote, room, ComputedState(playedOn) { playedOn.value != null }, localLive::holdOnScreen, scope)
        val steered = ComputedState(combine(playedOn, remote.capabilities) { _, _ -> }) {
            elsewhere.takeIf { playedOn.value != null && RemoteCapability.LIVE in remote.capabilities.value }
        }
        RoutedLive(localLive, steered)
    } ?: localLive

    /** The votes cast on [room], shared by every place that shows its ranking. */
    internal val votes: YmixVotes by lazy { YmixVotes(room, scope) }

    /** The ymix section's station list and the pages opened over it. */
    internal val stationsUi: YmixStationsUi by lazy { YmixStationsUi(stations, accounts, scope, logger?.fork("ymix-stations")) }

    init {
        scope.launch {
            previewHolds.map { it > 0 }.distinctUntilChanged().collectLatest { held ->
                if (held) return@collectLatest
                val station = preview.state.value.roomId ?: return@collectLatest
                if (room.state.value.roomId != station) delay(PREVIEW_LEAVE_AFTER_MS)
                if (previewHolds.value == 0) preview.leave()
            }
        }
        scope.launch {
            try {
                room.checkEnabled()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                logger?.fork("ymix")?.captureUnlessEnvironmental(e, "ymix: checking whether the service is on failed")
            }
        }
    }

    /**
     * [preview] watches [stationId] for a screen showing it, until cancelled. It leaves once no screen holds it: at once
     * when [room] has the station, else [PREVIEW_LEAVE_AFTER_MS] later, so a quick trip away keeps its socket. Main thread.
     */
    internal suspend fun holdPreview(stationId: String): Nothing {
        previewHolds.update { it + 1 }
        try {
            preview.join(stationId)
            awaitCancellation()
        } finally {
            previewHolds.update { it - 1 }
        }
    }

    /** Main thread. */
    internal fun close() {
        localLive.stop()
        scope.cancel()
    }
}

/** As long as the played room is kept after its screen goes. */
private const val PREVIEW_LEAVE_AFTER_MS = 60_000L
