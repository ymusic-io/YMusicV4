package io.ymusic.ui

import io.ymusic.remoteplay.RemoteLiveFailure
import io.ymusic.remoteplay.RemoteLiveHost
import io.ymusic.remoteplay.RemoteLivePlay
import io.ymusic.remoteplay.RemoteLiveState
import io.ymusic.remoteplay.RemoteLiveTrack
import io.ymusic.ymix.YmixRoom
import io.ymusic.ymix.YmixStation
import io.ymusic.ymix.YmixTrack
import kotlinx.coroutines.ExperimentalForInheritanceCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.FlowCollector
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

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
