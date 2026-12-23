package io.ymusic.ui

import io.ymusic.remoteplay.RemoteLiveFailure
import io.ymusic.remoteplay.RemoteLiveHost
import io.ymusic.remoteplay.RemoteLivePlay
import io.ymusic.remoteplay.RemoteLiveState
import io.ymusic.remoteplay.RemoteLiveTrack
import io.ymusic.remoteplay.RemotePlayer
import io.ymusic.ymix.YmixPlay
import io.ymusic.ymix.YmixRoom
import io.ymusic.ymix.YmixStation
import io.ymusic.ymix.YmixTrack
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalForInheritanceCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.FlowCollector
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/**
 * The player's live mode as screens and controls use it: this device's own ([YmixLive]), or the one of the device
 * the app plays on ([RemoteLiveMode]); [RoutedLive] is whichever applies. Main thread.
 */
interface LiveMode {
    /** The player plays the room: its rules (speed, order, queue) hold, in sync or not. */
    val following: StateFlow<Boolean>

    /** Following a voting room: seeking and skipping are off. */
    val locked: StateFlow<Boolean>

    /** Following a station on the listener's own way through its playlist, off everyone's. */
    val outOfSync: StateFlow<Boolean>

    /** The room's play the player is on while following, with its trim; null on a song that is not the room's play. */
    val livePlay: StateFlow<YmixPlay?>

    /** The room's play the player failed on while following, until the room plays a later one. */
    val failed: StateFlow<LiveFailure?>

    /** Holds the played room for a ymix screen on screen until cancelled. */
    suspend fun holdOnScreen(): Nothing

    /** Plays station [stationId] from its live position, in sync. */
    fun join(stationId: String)

    /** [track] of station [stationId] plays from its start, out of sync, the playlist going on from it. */
    fun pick(stationId: String, track: YmixTrack)

    /** Out of sync: back to the station's live play at its live position. */
    fun syncWithEveryone()

    /** A seek from any control; false when it isn't live mode's (the player takes it). */
    fun seekTo(positionMs: Long): Boolean

    /** The next song from any control; false when it isn't live mode's. */
    fun skipNext(): Boolean

    /** The previous song from any control, or the start of this one; false when it isn't live mode's. */
    fun skipPrev(): Boolean

    /** A jump to the player's queue item [index]; false when it isn't live mode's. */
    fun playAt(index: Int): Boolean
}

/** [local], or [remote]'s while it holds one. State and commands switch together. */
internal class RoutedLive(private val local: LiveMode, private val remote: StateFlow<LiveMode?>) : LiveMode {
    private val target: LiveMode get() = remote.value ?: local

    private fun <T> routed(pick: (LiveMode) -> StateFlow<T>): StateFlow<T> = RoutedState(local, remote, pick)

    override val following: StateFlow<Boolean> = routed { it.following }
    override val locked: StateFlow<Boolean> = routed { it.locked }
    override val outOfSync: StateFlow<Boolean> = routed { it.outOfSync }
    override val livePlay: StateFlow<YmixPlay?> = routed { it.livePlay }
    override val failed: StateFlow<LiveFailure?> = routed { it.failed }

    /** The room on screen is this device's, whichever device plays it. */
    override suspend fun holdOnScreen(): Nothing = local.holdOnScreen()

    override fun join(stationId: String) = target.join(stationId)

    override fun pick(stationId: String, track: YmixTrack) = target.pick(stationId, track)

    override fun syncWithEveryone() = target.syncWithEveryone()

    override fun seekTo(positionMs: Long): Boolean = target.seekTo(positionMs)

    override fun skipNext(): Boolean = target.skipNext()

    override fun skipPrev(): Boolean = target.skipPrev()

    override fun playAt(index: Int): Boolean = target.playAt(index)
}

/**
 * The live mode of the device the app plays on, [remote]: everything shown is what that device reports, and a join,
 * a pick and "ymix sync" are commands to it, which show once it reports them. Seeks, skips and jumps are not taken
 * here: they reach the device as the player's own commands, and it leaves sync for them as it does for its own.
 *
 * While [playedOn] and the device follows a station, this device's [room] watches that station too, never as a
 * listener: its name, playlist and live song show as they do for a station played here. [hold] keeps the room.
 */
internal class RemoteLiveMode(
    private val remote: RemotePlayer,
    private val room: YmixRoom,
    playedOn: StateFlow<Boolean>,
    private val hold: suspend () -> Nothing,
    scope: CoroutineScope,
) : LiveMode {
    private val state = remote.live

    override val following: StateFlow<Boolean> = ComputedState(state) { state.value != null }
    override val locked: StateFlow<Boolean> = MutableStateFlow(false)
    override val outOfSync: StateFlow<Boolean> = ComputedState(state) { state.value?.outOfSync == true }
    override val livePlay: StateFlow<YmixPlay?> = ComputedState(state) { state.value?.play?.toPlay() }
    override val failed: StateFlow<LiveFailure?> = ComputedState(state) {
        state.value?.let { live -> live.failure?.let { LiveFailure(live.room, it.seq, it.error) } }
    }

    init {
        scope.launch {
            combine(playedOn, state.map { it?.room }) { on, station -> station.takeIf { on } }.distinctUntilChanged().collectLatest { station ->
                if (station == null) return@collectLatest
                room.join(station)
                hold()
            }
        }
    }

    override suspend fun holdOnScreen(): Nothing = hold()

    override fun join(stationId: String) = remote.liveJoin(stationId)

    override fun pick(stationId: String, track: YmixTrack) =
        remote.livePick(stationId, RemoteLiveTrack(track.videoId, track.title, track.channel, track.durationMs))

    override fun syncWithEveryone() = remote.liveSync()

    override fun seekTo(positionMs: Long): Boolean = false

    override fun skipNext(): Boolean = false

    override fun skipPrev(): Boolean = false

    override fun playAt(index: Int): Boolean = false

    /** The play's title and channel are the queue item's; only its trim is read from here. */
    private fun RemoteLivePlay.toPlay() = YmixPlay(videoId, title = "", channel = "", durationMs, seq, startsAt, score = null, skipStartMs, skipEndMs)
}

/**
 * This device's live mode as a controlling device sees and steers it ([RemoteLiveHost]): [live] following a station
 * of [room]. A voting room is not reported.
 */
internal class StationLiveHost(private val live: YmixLive, private val room: YmixRoom) : RemoteLiveHost {
    override val state: StateFlow<RemoteLiveState?> = ComputedState(
        combine(live.following, room.state.map { it.roomId }.distinctUntilChanged(), live.outOfSync, live.livePlay, live.failed) { _, _, _, _, _ -> },
        ::report,
    )

    private fun report(): RemoteLiveState? {
        val station = room.state.value.roomId?.takeIf { live.following.value && YmixStation.isStationId(it) } ?: return null
        return RemoteLiveState(
            room = station,
            outOfSync = live.outOfSync.value,
            play = live.livePlay.value?.let { RemoteLivePlay(it.videoId, it.seq, it.startsAt, it.durationMs, it.skipStartMs, it.skipEndMs) },
            failure = live.failed.value?.takeIf { it.roomId == station }?.let { RemoteLiveFailure(it.seq, it.error) },
        )
    }

    override fun join(room: String): Boolean {
        if (!YmixStation.isStationId(room)) return false
        live.join(room)
        return true
    }

    override fun sync() = live.syncWithEveryone()

    override fun pick(room: String, track: RemoteLiveTrack): Boolean {
        if (!YmixStation.isStationId(room)) return false
        live.pick(room, YmixTrack(track.videoId, track.title, track.channel, track.durationMs))
        return true
    }

    override fun seekTo(positionMs: Long): Boolean = live.seekTo(positionMs)

    override fun skipNext(): Boolean = live.skipNext()

    override fun skipPrev(): Boolean = live.skipPrev()

    override fun playAt(index: Int): Boolean = live.playAt(index)
}

/** [compute] over [sources] as a state: read straight from them, collected as they change. */
@OptIn(ExperimentalForInheritanceCoroutinesApi::class)
internal class ComputedState<T>(private val sources: Flow<*>, private val compute: () -> T) : StateFlow<T> {
    override val value: T get() = compute()

    override val replayCache: List<T> get() = listOf(value)

    override suspend fun collect(collector: FlowCollector<T>): Nothing {
        sources.map { compute() }.distinctUntilChanged().collect(collector)
        awaitCancellation()
    }
}
