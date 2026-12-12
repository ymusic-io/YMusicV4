package io.ymusic.ui

import io.ymusic.player.PlayableItem
import io.ymusic.player.PlaybackState
import io.ymusic.player.Player
import io.ymusic.player.QueueOrigin
import io.ymusic.player.SkipSegment
import io.ymusic.ymix.YmixPlay
import io.ymusic.ymix.YmixRoom
import kmpcommon.log.Logger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.transformLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.abs
import kotlin.time.TimeSource

/** Every queue live mode makes is `ymix:<roomId>`; any other queue means the user left live. */
internal const val YMIX_QUEUE_PREFIX = "ymix:"

/**
 * The player's live mode for the watched [room]: while [following], the queue is the room's track at
 * the live position (`serverNow - startsAt`, then its prefetched next).
 *
 * Getting to the live position is an alignment ([align]), aiming within [ALIGN_TOLERANCE_MS] of it: a load
 * starts muted, aimed ahead by how far live moves while a track loads; once it plays, a track still off is
 * seeked ahead by how far such seeks land behind. A target already buffered is seeked at once, audibly (a
 * near-free jump); one beyond the buffer is seeked muted, then the volume fades in. The leads are learned
 * from where each load and seek actually landed, and the position is the last reported one moved on by the
 * time since ([positionNowMs]). While following, every [DRIFT_CHECK_MS] (not in a track's first
 * [TRACK_SETTLE_MS]) a drift past the tolerance is aligned when the live position is buffered, else past
 * [MAX_DRIFT_MS]; and a track other than the room's `now` (a `now` that came mid-transition) is replaced by it.
 *
 * A play's skipped intro and outro ([YmixPlay.skipStartMs], [YmixPlay.skipEndMs], decided by the server) are the
 * player's skip segments for everybody, whatever their own SponsorBlock setting; the live position starts past the
 * intro, and [livePlay] lets the UI show the trimmed length. The volume fades out [FADE_OUT_LEAD_MS] before the
 * player's own copy of a play ends, wherever the room is, and stays down through the switch, the intro skip and the
 * alignment of the next, which fades it back in: the one its `now` starts, or, when that comes [NOW_GRACE_MS] late,
 * the one the player's own switch to it starts.
 * Pausing leaves live ([behind], "Back to live"). Playing anything else ends live mode.
 * A live track the player fails on is reported once.
 *
 * The room is held while a ymix screen is on screen ([holdOnScreen]) or live mode follows it, and left
 * [LEAVE_AFTER_MS] after neither does.
 *
 * Player calls are main-thread only: [scope] must be a main one.
 */
class YmixLive(
    private val player: Player,
    private val room: YmixRoom,
    private val scope: CoroutineScope,
    logger: Logger?,
) {
    private val log = logger?.fork("ymix-live")
    private val mutableFollowing = MutableStateFlow(false)
    private val mutableBehind = MutableStateFlow(false)

    /** The player plays the room. Seeking and skipping are off while true. */
    val following: StateFlow<Boolean> = mutableFollowing.asStateFlow()

    private val screensShown = MutableStateFlow(0)

    /** Following, but paused off the live position. */
    val behind: StateFlow<Boolean> = mutableBehind.asStateFlow()

    private val mutableLivePlay = MutableStateFlow<YmixPlay?>(null)

    /** The room's play the player is on while following: its trim is what the UI's progress leaves out. */
    val livePlay: StateFlow<YmixPlay?> = mutableLivePlay.asStateFlow()
    private var fadeOutJob: Job? = null

    private var loadedSeq: Long? = null
    private var loadedAt = TimeSource.Monotonic.markNow()
    private var reportedSeq: Long? = null
    private var alignJob: Job? = null

    /** The volume is faded out for an alignment; whichever alignment runs next fades it back in. */
    private var silenced = false

    /** How far live moves while a track loads (ms), learned from where each load landed. */
    private var loadLeadMs = INITIAL_LOAD_LEAD_MS

    /** How far a seek beyond the buffer lands behind its target (ms), learned from each such seek. */
    private var seekLeadMs = INITIAL_SEEK_LEAD_MS

    /** How far a seek within the buffer lands behind its target (ms), learned from each such seek. */
    private var bufferedSeekLeadMs = INITIAL_BUFFERED_SEEK_LEAD_MS

    /** When the player last reported a new position: [positionNowMs] moves it on from there. */
    private var progressAt = TimeSource.Monotonic.markNow()

    init {
        scope.launch {
            combine(screensShown, mutableFollowing) { screens, following -> screens > 0 || following }.distinctUntilChanged().collectLatest { held ->
                if (!held) {
                    delay(LEAVE_AFTER_MS)
                    room.leave()
                }
            }
        }
        scope.launch {
            room.state.map { it.roomId to it.now }.distinctUntilChanged().collect { (_, now) ->
                if (mutableFollowing.value && !mutableBehind.value) now?.let { load(it, force = false) }
            }
        }
        scope.launch {
            room.state.map { it.next }.distinctUntilChanged().collect { next -> if (mutableFollowing.value && next != null) queueNext(next) }
        }
        scope.launch {
            // The prefetched next becomes current before its `now` comes: its trim applies from its first moment.
            player.queue.map { (it.currentItem as? PlayableItem.YtMedia)?.videoId }.distinctUntilChanged().collect { videoId ->
                if (!mutableFollowing.value || !currentIsLive() || videoId == null) return@collect
                val state = room.state.value
                val play = listOfNotNull(state.now, state.next).firstOrNull { it.videoId == videoId } ?: return@collect
                armTrim(play)
                // Down from the outro's fade: its `now` aligns it, else this, once `now` is late.
                if (silenced && alignJob?.isActive != true) {
                    align(play, muted = false, afterLoad = false, notBefore = play.startsAt + NOW_GRACE_MS)
                }
            }
        }
        scope.launch {
            var previous: String? = null
            player.queue.map { it.queueId }.distinctUntilChanged().collect { queueId ->
                val left = previous?.startsWith(YMIX_QUEUE_PREFIX) == true && queueId?.startsWith(YMIX_QUEUE_PREFIX) != true
                previous = queueId
                if (mutableFollowing.value && left) stopFollowing()
            }
        }
        scope.launch {
            player.status.collect { status ->
                if (!mutableFollowing.value) return@collect
                val prepared = status.state as? PlaybackState.Prepared
                if (prepared != null && !prepared.ended && !prepared.buffering) mutableBehind.value = !prepared.playWhenReady
                val error = status.error ?: return@collect
                if (!currentIsLive()) return@collect
                // The prefetched next can fail before its `now` comes: the seq is the failing item's own.
                val failed = (player.queue.value.currentItem as? PlayableItem.YtMedia)?.videoId ?: return@collect
                val state = room.state.value
                val seq = (state.now?.takeIf { it.videoId == failed } ?: state.next?.takeIf { it.videoId == failed })?.seq
                if (seq != null && seq != reportedSeq) {
                    reportedSeq = seq
                    log?.log(Logger.Level.WARN, "ymix: live track seq=$seq failed to play: ${error.code}")
                    scope.launch { room.reportUnplayable(seq) }
                }
            }
        }
        scope.launch {
            player.progress.map { it.positionMs }.distinctUntilChanged().collect { progressAt = TimeSource.Monotonic.markNow() }
        }
        scope.launch {
            mutableFollowing.collectLatest { following ->
                while (following) {
                    delay(DRIFT_CHECK_MS)
                    correctDrift()
                }
            }
        }
    }

    /** Holds the room for a ymix screen on screen (the app started) until cancelled. */
    suspend fun holdOnScreen(): Nothing {
        screensShown.update { it + 1 }
        try {
            awaitCancellation()
        } finally {
            screensShown.update { it - 1 }
        }
    }

    /** Plays the room from its live position. */
    fun start() {
        mutableFollowing.value = true
        mutableBehind.value = false
        room.state.value.now?.let { load(it, force = true) }
    }

    /** Back to the live position after a pause. */
    fun backToLive() {
        if (!mutableFollowing.value) return start()
        mutableBehind.value = false
        val now = room.state.value.now ?: return
        if (currentIsLive() && loadedSeq == now.seq) {
            player.play()
            align(now, muted = true, afterLoad = false)
        } else {
            load(now, force = true)
        }
    }

    /** Ends live mode, the player keeping its track: the room is going away. */
    fun stop() {
        if (mutableFollowing.value) stopFollowing()
    }

    private fun stopFollowing() {
        mutableFollowing.value = false
        mutableBehind.value = false
        loadedSeq = null
        alignJob?.cancel()
        alignJob = null
        fadeOutJob?.cancel()
        fadeOutJob = null
        mutableLivePlay.value = null
        silenced = false
        player.setFadeGain(1f)
        player.clearSkipSegments()
    }

    private fun load(play: YmixPlay, force: Boolean) {
        val current = player.queue.value.currentItem as? PlayableItem.YtMedia
        // The prefetched next became current on its own: aligned only if it is off.
        if (!force && current?.videoId == play.videoId && currentIsLive()) {
            loadedSeq = play.seq
            loadedAt = TimeSource.Monotonic.markNow()
            armTrim(play)
            align(play, muted = false, afterLoad = false)
            return
        }
        val roomId = room.state.value.roomId ?: return
        loadedSeq = play.seq
        loadedAt = TimeSource.Monotonic.markNow()
        val items = buildList {
            add(play.toItem())
            room.state.value.next?.takeIf { it.seq > play.seq }?.let { add(it.toItem()) }
        }
        silence()
        player.setQueue(
            items,
            startPositionMs = (livePositionMs(play) + loadLeadMs).coerceAtMost(play.mediaEndMs),
            queueId = "$YMIX_QUEUE_PREFIX$roomId",
            origin = QueueOrigin.Single,
        )
        if (items.size > 1) player.preloadNext()
        armTrim(play)
        align(play, muted = true, afterLoad = true)
    }

    /**
     * [play] is the player's current track: its skipped intro and outro become the player's skip segments, [livePlay]
     * shows its trim, and the volume is set to fade out [FADE_OUT_LEAD_MS] before the player's own copy of it ends.
     */
    private fun armTrim(play: YmixPlay) {
        val item = player.queue.value.currentItem as? PlayableItem.YtMedia ?: return
        if (item.videoId != play.videoId) return
        mutableLivePlay.value = play
        val segments = listOfNotNull(
            SkipSegment(0, play.skipStartMs).takeIf { play.skipStartMs > 0 },
            SkipSegment(play.mediaEndMs, play.skipEndMs).takeIf { play.skipEndMs > 0 },
        )
        if (segments.isEmpty()) player.clearSkipSegments() else player.setSkipSegments(item, segments)
        fadeOutJob?.cancel()
        fadeOutJob = scope.launch {
            awaitOutro(play)
            val playing = (player.queue.value.currentItem as? PlayableItem.YtMedia)?.videoId
            if (!mutableFollowing.value || playing != play.videoId || alignJob?.isActive == true) return@launch
            silenced = true
            for (step in FADE_STEPS - 1 downTo 0) {
                player.setFadeGain(step.toFloat() / FADE_STEPS)
                delay(FADE_OUT_MS / FADE_STEPS)
            }
        }
    }

    /**
     * Until the player's own copy of [play] plays [FADE_OUT_LEAD_MS] before its trimmed end, where its outro skip fires:
     * a listener behind the room hears theirs out. Counted from each position reported while it plays.
     */
    @OptIn(ExperimentalCoroutinesApi::class)
    private suspend fun awaitOutro(play: YmixPlay) {
        combine(
            player.status.map { status ->
                val prepared = status.state as? PlaybackState.Prepared
                prepared != null && prepared.playWhenReady && !prepared.buffering && !prepared.ended
            }.distinctUntilChanged(),
            // A position from before the call can still be the previous track's.
            player.progress.map { it.positionMs }.distinctUntilChanged().drop(1),
        ) { playing, positionMs ->
            val current = (player.queue.value.currentItem as? PlayableItem.YtMedia)?.videoId
            positionMs.takeIf { playing && current == play.videoId }
        }.transformLatest { positionMs ->
            if (positionMs != null) {
                delay(play.mediaEndMs - FADE_OUT_LEAD_MS - positionMs)
                emit(Unit)
            }
        }.first()
    }

    /**
     * Brings [play] to the live position: waits until it plays, seeks it (muted) when more than
     * [ALIGN_TOLERANCE_MS] off, learning the leads from where it lands, then fades the volume in. [muted]:
     * the volume is already down (a load); [afterLoad]: the first landing teaches [loadLeadMs]; [notBefore]: the
     * server time it waits for first.
     */
    private fun align(play: YmixPlay, muted: Boolean, afterLoad: Boolean, notBefore: Long? = null) {
        alignJob?.cancel()
        if (muted) silence()
        alignJob = scope.launch {
            try {
                notBefore?.let { delay(it - room.serverNow()) }
                if (!awaitPlaying(play)) return@launch
                var landed = offLive(play)
                if (afterLoad) loadLeadMs = learn(loadLeadMs, landed)
                var seeks = 0
                while (abs(landed) > ALIGN_TOLERANCE_MS && seeks < MAX_ALIGN_SEEKS) {
                    val buffered = buffered(livePositionMs(play) + bufferedSeekLeadMs)
                    val lead = if (buffered) bufferedSeekLeadMs else seekLeadMs
                    if (!buffered) silence()
                    log?.log(Logger.Level.INFO, "ymix: ${landed}ms off live, seeking ahead by ${lead}ms (buffered=$buffered)")
                    player.seekTo((livePositionMs(play) + lead).coerceAtMost(play.mediaEndMs))
                    seeks++
                    delay(if (buffered) BUFFERED_SEEK_SETTLE_MS else SEEK_SETTLE_MS)
                    if (!awaitPlaying(play)) return@launch
                    landed = offLive(play)
                    if (buffered) bufferedSeekLeadMs = learn(bufferedSeekLeadMs, landed) else seekLeadMs = learn(seekLeadMs, landed)
                }
            } finally {
                if (silenced && isActive) fadeIn()
            }
        }
    }

    /** Until [play] is the current track, playing and not buffering, with a fresh position; false on timeout. */
    private suspend fun awaitPlaying(play: YmixPlay): Boolean = withTimeoutOrNull(ALIGN_TIMEOUT_MS) {
        player.status.first { status ->
            val prepared = status.state as? PlaybackState.Prepared
            prepared != null && prepared.playWhenReady && !prepared.buffering && !prepared.ended &&
                (player.queue.value.currentItem as? PlayableItem.YtMedia)?.videoId == play.videoId
        }
        val before = player.progress.value.positionMs
        withTimeoutOrNull(PROGRESS_WAIT_MS) { player.progress.first { it.positionMs != before } }
        true
    } ?: false

    /** The player's position less the live one: negative behind, positive ahead. */
    private fun offLive(play: YmixPlay): Long = positionNowMs() - livePositionMs(play)

    /** The last reported position, moved on by the time since while playing: reports come only so often. */
    private fun positionNowMs(): Long {
        val reported = player.progress.value.positionMs
        val prepared = player.status.value.state as? PlaybackState.Prepared
        val playing = prepared != null && prepared.playWhenReady && !prepared.buffering && !prepared.ended
        return if (playing) reported + progressAt.elapsedNow().inWholeMilliseconds.coerceAtMost(MAX_REPORT_GAP_MS) else reported
    }

    /** [positionMs] is ahead of the playhead and within what is buffered: a seek there needs no fetch. */
    private fun buffered(positionMs: Long): Boolean {
        val progress = player.progress.value
        return positionMs >= progress.positionMs && positionMs < progress.bufferedPositionMs
    }

    /** A lead moved halfway toward the one that would have landed on live. */
    private fun learn(lead: Long, landed: Long): Long = (lead - landed / 2).coerceIn(0L, MAX_LEAD_MS)

    private fun silence() {
        silenced = true
        player.setFadeGain(0f)
    }

    /** Cancellable: an alignment that replaces this one silences again and fades in itself. */
    private suspend fun fadeIn() {
        for (step in 1..FADE_STEPS) {
            player.setFadeGain(step.toFloat() / FADE_STEPS)
            delay(FADE_MS / FADE_STEPS)
        }
        silenced = false
    }

    /** `next` comes at lock-in, about 20 s before the end: the player prepares it from then, so the switch is immediate. */
    private fun queueNext(next: YmixPlay) {
        if (!currentIsLive()) return
        val queue = player.queue.value
        if (queue.items.drop(queue.currentIndex + 1).none { (it as? PlayableItem.YtMedia)?.videoId == next.videoId }) {
            player.add(listOf(next.toItem()), owner = true)
        }
        player.preloadNext()
    }

    private fun correctDrift() {
        if (!mutableFollowing.value || mutableBehind.value) return
        val now = room.state.value.now ?: return
        if (!currentIsLive()) return
        val playing = (player.queue.value.currentItem as? PlayableItem.YtMedia)?.videoId
        if (alignJob?.isActive == true) return
        if (playing != now.videoId) {
            // Up to MAX_DRIFT_MS ahead, the player reaches the locked-in next a moment before its `now` comes.
            if (playing == room.state.value.next?.videoId && now.endsAt - room.serverNow() <= MAX_DRIFT_MS) return
            if (loadedAt.elapsedNow().inWholeMilliseconds < TRACK_SETTLE_MS) return
            log?.log(Logger.Level.INFO, "ymix: playing $playing while the room plays ${now.videoId}, loading it")
            load(now, force = true)
            return
        }
        val prepared = player.status.value.state as? PlaybackState.Prepared ?: return
        if (!prepared.playWhenReady || prepared.buffering || prepared.ended) return
        val live = livePositionMs(now)
        if (live < TRACK_SETTLE_MS || loadedAt.elapsedNow().inWholeMilliseconds < TRACK_SETTLE_MS) return
        val drift = positionNowMs() - live
        if (abs(drift) > MAX_DRIFT_MS || (abs(drift) > ALIGN_TOLERANCE_MS && buffered(live + bufferedSeekLeadMs))) {
            log?.log(Logger.Level.INFO, "ymix: drift ${drift}ms, back to live")
            align(now, muted = false, afterLoad = false)
        }
    }

    private fun currentIsLive(): Boolean = player.queue.value.queueId?.startsWith(YMIX_QUEUE_PREFIX) == true

    /** The media position the room is at: its time on the trimmed track, past the skipped intro. */
    private fun livePositionMs(play: YmixPlay): Long =
        (room.serverNow() - play.startsAt + play.skipStartMs).coerceIn(play.skipStartMs, play.mediaEndMs.coerceAtLeast(play.skipStartMs))

    private companion object {
        const val DRIFT_CHECK_MS = 2_000L
        const val MAX_DRIFT_MS = 1_000L
        const val TRACK_SETTLE_MS = 3_000L
        const val ALIGN_TOLERANCE_MS = 100L
        const val MAX_ALIGN_SEEKS = 3
        const val ALIGN_TIMEOUT_MS = 15_000L
        const val SEEK_SETTLE_MS = 300L
        const val BUFFERED_SEEK_SETTLE_MS = 100L
        const val MAX_REPORT_GAP_MS = 1_500L
        const val INITIAL_BUFFERED_SEEK_LEAD_MS = 50L
        const val PROGRESS_WAIT_MS = 1_000L
        const val INITIAL_LOAD_LEAD_MS = 1_500L
        const val INITIAL_SEEK_LEAD_MS = 300L
        const val MAX_LEAD_MS = 6_000L
        const val FADE_MS = 600L
        const val FADE_OUT_MS = 800L
        const val FADE_OUT_LEAD_MS = 1_000L
        const val FADE_STEPS = 12

        /** How long past a play's start the room's `now` for it may come before the player's own switch to it aligns it. */
        const val NOW_GRACE_MS = 2_000L

        /** Long enough that a quick trip away keeps the room's socket and state. */
        const val LEAVE_AFTER_MS = 60_000L
    }
}

internal fun YmixPlay.toItem(): PlayableItem.YtMedia = PlayableItem.YtMedia(
    videoId = videoId,
    title = title,
    artist = channel,
    thumbnailUrl = ymixThumbnailUrl(videoId),
    duration = clockLabel(playableMs),
    durationMs = durationMs,
)

internal fun ymixThumbnailUrl(videoId: String): String = "https://i.ytimg.com/vi/$videoId/hqdefault.jpg"

/** m:ss, or h:mm:ss from an hour. */
internal fun clockLabel(ms: Long): String {
    val total = (ms / 1000).coerceAtLeast(0)
    val hours = total / 3600
    val minutes = (total % 3600) / 60
    val seconds = total % 60
    return if (hours > 0) {
        "$hours:${minutes.toString().padStart(2, '0')}:${seconds.toString().padStart(2, '0')}"
    } else {
        "$minutes:${seconds.toString().padStart(2, '0')}"
    }
}
