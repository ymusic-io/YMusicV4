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
import kotlin.time.TimeSource

/** Every queue live mode makes is `ymix:<roomId>`; any other queue means the user left live. */
internal const val YMIX_QUEUE_PREFIX = "ymix:"

/**
 * The player's live mode for the watched [room]: while [following], the queue is the room's track at
 * the live position (`serverNow - startsAt`, then its prefetched next).
 *
 * [YmixLiveSync] reads how far off live the player is and decides what that is worth; a steady song a little off
 * beats one that keeps cutting out. Every jump is aimed ahead of live by how long such jumps take this device.
 *  - While the player is silent anyway (a load, the start of a track, back from a pause) a seek costs little: the
 *    track is seeked to live ([align], at most [MAX_ALIGN_SEEKS] times), then the volume fades in.
 *  - While it plays ([correctDrift]), a small drift is played out at a slightly different speed. A larger one is
 *    seeked, once live is buffered, or past [YmixLiveSync.FAR_MS] even when it is not, muted until it plays again.
 *    Each such seek makes the next one wait longer, so a device that cannot keep up settles for being a bit off.
 *  - Close to its end a track is left alone: the next one starts at live. When the room moves on while the player
 *    plays its own last [YmixLiveSync.FAR_MS], it plays them out.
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

    private val startedAt = TimeSource.Monotonic.markNow()
    private val sync = YmixLiveSync()
    private var loadedSeq: Long? = null
    private var loadedAtMs = 0L
    private var reportedSeq: Long? = null
    private var alignJob: Job? = null

    /** The volume is faded out for an alignment; whichever alignment runs next fades it back in. */
    private var silenced = false

    /** The last reason a drift was left as it is, logged once. */
    private var waiting: Wait? = null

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
                track(videoId)
                armTrim(play)
                if (play.seq == state.now?.seq) loadedSeq = play.seq
                // Down from the outro's fade: its `now` aligns it, else this, once `now` is late.
                if (silenced && alignJob?.isActive != true) {
                    align(play, notBefore = if (play.seq == state.now?.seq) null else play.startsAt + NOW_GRACE_MS)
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
                if (prepared == null || prepared.buffering || prepared.ended || !prepared.playWhenReady) sync.interrupted()
                if (prepared != null && !prepared.ended && !prepared.buffering) {
                    val resumed = mutableBehind.value && prepared.playWhenReady
                    mutableBehind.value = !prepared.playWhenReady
                    if (resumed) resumeLive()
                }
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
            player.progress.map { it.positionMs }.distinctUntilChanged().collect(::reported)
        }
        scope.launch {
            mutableFollowing.collectLatest { following ->
                while (following) delay(correctDrift())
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
        if (currentIsLive() && loadedSeq == room.state.value.now?.seq) player.play()
        resumeLive()
    }

    /** From a paused position, which is known exactly: a seek need not wait for the track to play. */
    private fun resumeLive() {
        val now = room.state.value.now ?: return
        if (!currentIsLive() || loadedSeq != now.seq) return load(now, force = true)
        if (alignJob?.isActive == true) return
        silence()
        sync.silentSeek(player.progress.value.positionMs, livePoint(now))?.let { seek(now, it, player.progress.value.positionMs) }
        align(now)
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
        track(null)
        player.setFadeGain(1f)
        player.clearSkipSegments()
    }

    private fun load(play: YmixPlay, force: Boolean) {
        if (!force && currentIsLive()) {
            // The prefetched next became current on its own: aligned while it is still silent, else by [correctDrift].
            if (currentVideoId() == play.videoId) {
                loadedSeq = play.seq
                loadedAtMs = nowMs()
                armTrim(play)
                if (silenced) align(play)
                return
            }
            if (playingOut(play)) return
        }
        val roomId = room.state.value.roomId ?: return
        loadedSeq = play.seq
        loadedAtMs = nowMs()
        val items = buildList {
            add(play.toItem())
            room.state.value.next?.takeIf { it.seq > play.seq }?.let { add(it.toItem()) }
        }
        silence()
        val live = livePositionMs(play)
        val target = (live + sync.loadLatency.ms).coerceAtMost(play.mediaEndMs).coerceAtLeast(play.skipStartMs)
        log?.log(Logger.Level.INFO, "ymix sync: seq=${play.seq} load at ${target}ms, live $live + ${target - live}")
        track(play.videoId)
        player.setQueue(
            items,
            startPositionMs = target,
            queueId = "$YMIX_QUEUE_PREFIX$roomId",
            origin = QueueOrigin.Single,
        )
        sync.jumped(nowMs(), fromMs = null, toMs = target, leadMs = target - live, latency = sync.loadLatency)
        if (items.size > 1) player.preloadNext()
        armTrim(play)
        align(play)
    }

    /** The room is on [play] and the player, a little late, on the last seconds before it, with [play] queued next. */
    private fun playingOut(play: YmixPlay): Boolean {
        val queue = player.queue.value
        val next = queue.items.getOrNull(queue.currentIndex + 1) as? PlayableItem.YtMedia
        val endMs = mutableLivePlay.value?.takeIf { it.videoId == currentVideoId() }?.mediaEndMs ?: return false
        val leftMs = endMs - (sync.positionMs(nowMs()) ?: return false)
        return next?.videoId == play.videoId && leftMs <= YmixLiveSync.FAR_MS && room.serverNow() - play.startsAt <= 2 * YmixLiveSync.FAR_MS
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
     * Brings a silent [play] to the live position, then fades the volume in: waits until it plays and its position is
     * known, and seeks it while that is worth a little more silence. [notBefore]: the server time it waits for first.
     */
    private fun align(play: YmixPlay, notBefore: Long? = null) {
        alignJob?.cancel()
        alignJob = scope.launch {
            try {
                notBefore?.let { delay(it - room.serverNow()) }
                repeat(MAX_ALIGN_SEEKS) {
                    silentSeek(play) ?: return@launch
                    // Read again: one reading can be off, and the latency of the last jump is known once two agree.
                    withTimeoutOrNull(CONFIRM_TIMEOUT_MS) { while (!sync.confirmed) delay(POLL_MS) }
                    val seek = silentSeek(play) ?: return@launch
                    silence()
                    val early = play.skipStartMs - livePositionMs(play) - seek.latency.ms
                    if (early > 0) delay(early)
                    seek(play, seek, sync.positionMs(nowMs()))
                }
                awaitReading(play)
            } finally {
                if (silenced && isActive) fadeIn()
            }
        }
    }

    /** The seek a silent [play] is worth once its position is known; null also when it does not play in time. */
    private suspend fun silentSeek(play: YmixPlay): LiveCorrection.Seek? {
        if (!awaitReading(play)) return null
        return sync.silentSeek(sync.positionMs(nowMs()) ?: return null, livePoint(play))
    }

    /** Until [play] is the current track, playing, and [sync] knows its position; false on timeout. */
    private suspend fun awaitReading(play: YmixPlay): Boolean = withTimeoutOrNull(ALIGN_TIMEOUT_MS) {
        while (!sync.reading || !playing() || currentVideoId() != play.videoId) delay(POLL_MS)
        true
    } ?: false

    /** Seeks [play] to where live will be once the seek is done. */
    private fun seek(play: YmixPlay, seek: LiveCorrection.Seek, fromMs: Long?) {
        val live = livePositionMs(play)
        val target = (live + seek.latency.ms).coerceAtMost(play.mediaEndMs).coerceAtLeast(play.skipStartMs)
        val aheadMs = player.progress.value.let { it.bufferedPositionMs - it.positionMs }
        nudge(1f)
        player.seekTo(target)
        sync.jumped(nowMs(), fromMs, target, target - live, seek.latency)
        log?.log(
            Logger.Level.INFO,
            "ymix sync: seq=${play.seq} ${seek.driftMs}ms off, seek to live + ${target - live} " +
                "(live buffered=${seek.buffered}, ahead=$aheadMs, silent=$silenced, next seek in ${sync.seekGap})",
        )
    }

    private fun nudge(rate: Float) {
        if (sync.rate == rate) return
        sync.nudged(nowMs(), rate)
        player.setRateNudge(rate)
    }

    /** [videoId] is what the player is on from now; what was read about another track is dropped. */
    private fun track(videoId: String?) {
        sync.track(videoId)
        waiting = null
        player.setRateNudge(sync.rate)
    }

    private fun reported(positionMs: Long) {
        val play = mutableLivePlay.value ?: return
        // Before the intro's skip is done the position says nothing.
        if (!playing() || currentVideoId() != play.videoId || positionMs < play.skipStartMs) return
        val landing = sync.reported(nowMs(), positionMs) ?: return
        val kind = when {
            landing.latency === sync.loadLatency -> "load"
            landing.latency === sync.seekLatency -> "seek"
            else -> "buffered seek"
        }
        log?.log(
            Logger.Level.INFO,
            "ymix sync: seq=${play.seq} $kind took ${landing.tookMs}ms, ${landing.errorMs}ms off its aim " +
                "(now expects ${landing.latency.ms}, spread ${landing.latency.spreadMs})",
        )
    }

    private fun playing(): Boolean {
        val prepared = player.status.value.state as? PlaybackState.Prepared ?: return false
        return prepared.playWhenReady && !prepared.buffering && !prepared.ended
    }

    private fun currentVideoId(): String? = (player.queue.value.currentItem as? PlayableItem.YtMedia)?.videoId

    private fun nowMs(): Long = startedAt.elapsedNow().inWholeMilliseconds

    private fun livePoint(play: YmixPlay): LivePoint {
        val progress = player.progress.value
        return LivePoint(livePositionMs(play), play.mediaEndMs, progress.bufferedPositionMs, progress.durationMs)
    }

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

    /** Brings a playing track back to live with what [sync] finds it worth; returns when to look again. */
    private fun correctDrift(): Long {
        if (!mutableFollowing.value || mutableBehind.value || !currentIsLive() || alignJob?.isActive == true) return DRIFT_CHECK_MS
        val state = room.state.value
        val now = state.now ?: return DRIFT_CHECK_MS
        val current = currentVideoId()
        if (current != now.videoId) {
            // A player ahead of the room reaches the locked-in next before its `now` comes; one behind it ends the last track.
            val early = current == state.next?.videoId && now.endsAt - room.serverNow() <= YmixLiveSync.FAR_MS
            if (early || playingOut(now) || nowMs() - loadedAtMs < TRACK_SETTLE_MS) return DRIFT_CHECK_MS
            log?.log(Logger.Level.INFO, "ymix sync: seq=${now.seq} playing $current while the room plays ${now.videoId}, loading it")
            load(now, force = true)
            return DRIFT_CHECK_MS
        }
        val prepared = player.status.value.state as? PlaybackState.Prepared
        if (prepared == null || !prepared.playWhenReady || prepared.ended) return DRIFT_CHECK_MS
        if (prepared.buffering) {
            val positionMs = player.progress.value.positionMs
            sync.stalledSeek(nowMs(), positionMs, livePoint(now))?.let { cutTo(now, it, positionMs) }
            return DRIFT_CHECK_MS
        }
        when (val correction = sync.correction(nowMs(), livePoint(now))) {
            is LiveCorrection.Hold -> {
                if (sync.rate != 1f) log?.log(Logger.Level.INFO, "ymix sync: seq=${now.seq} ${correction.driftMs}ms off, normal speed")
                nudge(1f)
                held(now, correction.driftMs, correction.why)
            }
            is LiveCorrection.Nudge -> {
                if (sync.rate != correction.rate) {
                    log?.log(Logger.Level.INFO, "ymix sync: seq=${now.seq} ${correction.driftMs}ms off, speed ${correction.rate} for ${correction.forMs}ms")
                }
                nudge(correction.rate)
                held(now, correction.driftMs, correction.why)
                return correction.forMs.coerceAtMost(DRIFT_CHECK_MS)
            }
            is LiveCorrection.Seek -> cutTo(now, correction, sync.positionMs(nowMs()))
        }
        return DRIFT_CHECK_MS
    }

    /** A seek into a playing track: within the buffer it is a short gap, beyond it the track is down until it plays. */
    private fun cutTo(play: YmixPlay, seek: LiveCorrection.Seek, fromMs: Long?) {
        sync.cut(nowMs())
        waiting = null
        if (!seek.buffered) silence()
        seek(play, seek, fromMs)
        if (!seek.buffered) align(play)
    }

    private fun held(play: YmixPlay, driftMs: Long, why: Wait?) {
        if (why != null && why != waiting) {
            val aheadMs = player.progress.value.let { it.bufferedPositionMs - it.positionMs }
            log?.log(Logger.Level.INFO, "ymix sync: seq=${play.seq} ${driftMs}ms off, waiting: ${why.text} (ahead=$aheadMs, seek gap ${sync.seekGap})")
        }
        waiting = why
    }

    private fun currentIsLive(): Boolean = player.queue.value.queueId?.startsWith(YMIX_QUEUE_PREFIX) == true

    /** The media position the room is at, past the skipped intro; before it while [play] has not started. */
    private fun livePositionMs(play: YmixPlay): Long = room.serverNow() - play.startsAt + play.skipStartMs

    private companion object {
        const val DRIFT_CHECK_MS = 2_000L
        const val TRACK_SETTLE_MS = 3_000L
        const val MAX_ALIGN_SEEKS = 2
        const val ALIGN_TIMEOUT_MS = 15_000L
        const val CONFIRM_TIMEOUT_MS = 1_500L
        const val POLL_MS = 50L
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
