package io.ymusic.ui

import io.ymusic.player.AudioTrackState
import io.ymusic.player.CaptionLine
import io.ymusic.player.CaptionState
import io.ymusic.player.LoopMode
import io.ymusic.player.PlayableItem
import io.ymusic.player.PlaybackConfig
import io.ymusic.player.PlaybackStatus
import io.ymusic.player.Player
import io.ymusic.player.Progress
import io.ymusic.player.QueueOrigin
import io.ymusic.player.QueueSource
import io.ymusic.player.QueueState
import io.ymusic.player.ScaleMode
import io.ymusic.player.SkipSegment
import io.ymusic.player.VideoQualityState
import io.ymusic.player.WatchNextSeen
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.ExperimentalForInheritanceCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.FlowCollector
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest

/**
 * The player every control of the app drives: this device's own ([local]), or the device it plays on while [remote]
 * holds one. State and commands switch together, so nothing above it asks which one it is.
 *
 * What belongs to this device whichever plays stays with [local]: [watchNextSeen], [release], and the YouTube
 * engine's housekeeping, [refreshOnNext] and [prepareYoutubeEngine].
 */
internal class RoutedPlayer(private val local: Player, private val remote: StateFlow<Player?>) : Player {
    private val target: Player get() = remote.value ?: local

    private fun <T> routed(pick: (Player) -> StateFlow<T>): StateFlow<T> = RoutedState(local, remote, pick)

    override val status: StateFlow<PlaybackStatus> = routed { it.status }
    override val progress: StateFlow<Progress> = routed { it.progress }
    override val queue: StateFlow<QueueState> = routed { it.queue }
    override val videoQuality: StateFlow<VideoQualityState> = routed { it.videoQuality }
    override val captions: StateFlow<CaptionState> = routed { it.captions }
    override val captionLines: StateFlow<List<CaptionLine>> = routed { it.captionLines }
    override val audioTracks: StateFlow<AudioTrackState> = routed { it.audioTracks }
    override val audioSessionId: StateFlow<Int> = routed { it.audioSessionId }
    override val config: StateFlow<PlaybackConfig> = routed { it.config }
    override val sleepTimerMs: StateFlow<Long?> = routed { it.sleepTimerMs }
    override val sleepAfterCurrent: StateFlow<Boolean> = routed { it.sleepAfterCurrent }
    override val watchNextSeen: SharedFlow<WatchNextSeen> get() = local.watchNextSeen
    override val skipSegments: StateFlow<List<SkipSegment>> = routed { it.skipSegments }
    override val rateLocked: StateFlow<Boolean> = routed { it.rateLocked }
    override val orderLock: StateFlow<LoopMode?> = routed { it.orderLock }
    override val queueLocked: StateFlow<Boolean> = routed { it.queueLocked }

    override fun setQueue(
        items: List<PlayableItem>,
        playIndex: Int,
        startPositionMs: Long,
        playWhenReady: Boolean,
        queueId: String?,
        source: QueueSource?,
        origin: QueueOrigin,
    ) = target.setQueue(items, playIndex, startPositionMs, playWhenReady, queueId, source, origin)

    override fun loadMore() = target.loadMore()

    override fun add(items: List<PlayableItem>, at: Int?, owner: Boolean) = target.add(items, at, owner)

    override fun replaceAround(items: List<PlayableItem>, currentIndex: Int) = target.replaceAround(items, currentIndex)

    override fun setQueueAround(items: List<PlayableItem>, currentIndex: Int, source: QueueSource?, origin: QueueOrigin) =
        target.setQueueAround(items, currentIndex, source, origin)

    override fun preloadNext() = target.preloadNext()

    override fun addToPlayNext(items: List<PlayableItem>) = target.addToPlayNext(items)

    override fun moveToPlayNext(index: Int) = target.moveToPlayNext(index)

    override fun move(from: Int, to: Int) = target.move(from, to)

    override fun move(fromIndex: Int, toIndex: Int, newIndex: Int) = target.move(fromIndex, toIndex, newIndex)

    override fun removeAt(index: Int) = target.removeAt(index)

    override fun remove(fromIndex: Int, toIndex: Int) = target.remove(fromIndex, toIndex)

    override fun clearQueue() = target.clearQueue()

    override fun playAt(index: Int) = target.playAt(index)

    override fun play() = target.play()

    override fun pause() = target.pause()

    override fun togglePlay() = target.togglePlay()

    override fun stop() = target.stop()

    override fun seekTo(positionMs: Long) = target.seekTo(positionMs)

    override fun setSkipSegments(item: PlayableItem, segments: List<SkipSegment>) = target.setSkipSegments(item, segments)

    override fun clearSkipSegments() = target.clearSkipSegments()

    override fun skipNext() = target.skipNext()

    override fun skipPrev() = target.skipPrev()

    override fun fastForward(ms: Long) = target.fastForward(ms)

    override fun rewind(ms: Long) = target.rewind(ms)

    override fun setLoopMode(mode: LoopMode) = target.setLoopMode(mode)

    override fun setShuffle(enabled: Boolean) = target.setShuffle(enabled)

    override fun setOrderLock(loopMode: LoopMode?) = target.setOrderLock(loopMode)

    override fun setQueueLocked(locked: Boolean) = target.setQueueLocked(locked)

    override var volume: Float
        get() = target.volume
        set(value) {
            target.volume = value
        }

    override fun setDucked(ducked: Boolean) = target.setDucked(ducked)

    override fun setVoiceDucked(ducked: Boolean) = target.setVoiceDucked(ducked)

    override fun setVideoHidden(hidden: Boolean) = target.setVideoHidden(hidden)

    override var speed: Float
        get() = target.speed
        set(value) {
            target.speed = value
        }

    override fun setRateLocked(locked: Boolean) = target.setRateLocked(locked)

    override fun setFadeGain(gain: Float) = target.setFadeGain(gain)

    override fun setRateNudge(rate: Float) = target.setRateNudge(rate)

    override fun setPitch(pitch: Float) = target.setPitch(pitch)

    override fun setEqBands(bands: List<Float>) = target.setEqBands(bands)

    override fun setEqBand(index: Int, db: Float) = target.setEqBand(index, db)

    override fun setBassBoost(db: Float) = target.setBassBoost(db)

    override fun setVirtualizer(width: Float) = target.setVirtualizer(width)

    override fun setPreamp(db: Float) = target.setPreamp(db)

    override fun setInAppAudioFx(enabled: Boolean) = target.setInAppAudioFx(enabled)

    override fun setStableVolume(enabled: Boolean) = target.setStableVolume(enabled)

    override fun setAudioOnly(audioOnly: Boolean) = target.setAudioOnly(audioOnly)

    override fun selectVideoQuality(quality: String) = target.selectVideoQuality(quality)

    override fun selectCaption(languageCode: String?) = target.selectCaption(languageCode)

    override fun setCaptionVisible(visible: Boolean) = target.setCaptionVisible(visible)

    override fun setScaleMode(mode: ScaleMode) = target.setScaleMode(mode)

    override fun selectAudioTrack(id: String) = target.selectAudioTrack(id)

    override fun setSleepTimer(durationMs: Long?) = target.setSleepTimer(durationMs)

    override fun setSleepAfterCurrent(enabled: Boolean) = target.setSleepAfterCurrent(enabled)

    override fun refreshOnNext() = local.refreshOnNext()

    override fun reload() = target.reload()

    override fun prepareYoutubeEngine() = local.prepareYoutubeEngine()

    override fun pcmLevels(out: FloatArray): Int = target.pcmLevels(out)

    override fun pcmWave(out: FloatArray): Int = target.pcmWave(out)

    override fun presentedFrames(): Int = target.presentedFrames()

    override fun droppedFrames(): Int = target.droppedFrames()

    override fun videoDecoder(): String? = target.videoDecoder()

    override fun release() = local.release()
}

/** [pick]'s state of whichever of [local] and [remote] is routed to, read and collected through the switch. */
@OptIn(ExperimentalForInheritanceCoroutinesApi::class)
internal class RoutedState<S : Any, T>(
    private val local: S,
    private val remote: StateFlow<S?>,
    private val pick: (S) -> StateFlow<T>,
) : StateFlow<T> {
    override val value: T get() = pick(remote.value ?: local).value

    override val replayCache: List<T> get() = listOf(value)

    @OptIn(ExperimentalCoroutinesApi::class)
    override suspend fun collect(collector: FlowCollector<T>): Nothing {
        remote.flatMapLatest { pick(it ?: local) }.distinctUntilChanged().collect(collector)
        awaitCancellation()
    }
}
