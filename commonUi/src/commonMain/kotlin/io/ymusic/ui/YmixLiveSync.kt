package io.ymusic.ui

import kotlin.math.abs

/** How long one kind of jump takes this device (ms), from the last few measured. */
internal class JumpLatency(initialMs: Long) {
    private val measured = ArrayDeque<Long>()

    /** What to expect before the first is measured. */
    private var guessMs = initialMs

    val ms: Long get() = if (measured.isEmpty()) guessMs else measured.sorted()[measured.size / 2]

    /** How far apart they are; from four on, without the two extremes. */
    val spreadMs: Long
        get() {
            val sorted = measured.sorted()
            return when {
                sorted.size < 2 -> 0L
                sorted.size < 4 -> sorted.last() - sorted.first()
                else -> sorted[sorted.size - 2] - sorted[1]
            }
        }

    fun guess(ms: Long) {
        guessMs = maxOf(guessMs, ms.coerceAtMost(MAX_GUESS_MS))
    }

    fun measured(ms: Long) {
        measured.addLast(ms.coerceIn(0L, MAX_LATENCY_MS))
        if (measured.size > KEPT) measured.removeFirst()
    }

    private companion object {
        const val KEPT = 5
        const val MAX_LATENCY_MS = 8_000L
        const val MAX_GUESS_MS = 1_500L
    }
}

/** Where live is on the track, where the room's play of it ends, and what of it is buffered. */
internal class LivePoint(val liveMs: Long, val endMs: Long, val bufferedMs: Long, val durationMs: Long)

internal sealed interface LiveCorrection {
    val driftMs: Long

    /** Plays on at its normal speed. */
    class Hold(override val driftMs: Long, val why: Wait?) : LiveCorrection

    /** Plays a little faster or slower: nothing is cut. [why]: the drift is worth a seek that has to wait. */
    class Nudge(override val driftMs: Long, val rate: Float, val forMs: Long, val why: Wait?) : LiveCorrection

    class Seek(override val driftMs: Long, val latency: JumpLatency, val buffered: Boolean) : LiveCorrection
}

/** What a drift is waiting for. */
internal enum class Wait(val text: String) {
    NotBuffered("live is not buffered yet"),
    Backoff("a seek was just made"),
    TrackEnd("the track is about to end"),
    LowBuffer("too little is buffered to speed up"),
}

/** What a jump turned out to be: [errorMs] off its aim, [tookMs] from the call until the sound ran. */
internal class Landing(val errorMs: Long, val tookMs: Long, val latency: JumpLatency)

/**
 * The player against live: how far off it is, read from its position reports; how long its jumps take, measured
 * from each; and what a drift is worth. Times are a monotonic clock's ms, positions are in the media.
 *
 * A report is a position read at some moment before it arrives, never after: of the last [KEPT_READINGS], each moved
 * on to now, the furthest one is the truest. After a jump, a load or a stall the player reports where it will start
 * while its device is not running yet, so a reading counts only once the position moved [MOVING_MS].
 */
internal class YmixLiveSync {
    val loadLatency = JumpLatency(INITIAL_LOAD_MS)

    /** A seek beyond the buffer. */
    val seekLatency = JumpLatency(INITIAL_SEEK_MS)
    val bufferedSeekLatency = JumpLatency(INITIAL_BUFFERED_SEEK_MS)

    var rate = 1f
        private set

    private class Reading(val atMs: Long, val positionMs: Long)

    private class Jump(val atMs: Long, val fromMs: Long?, val toMs: Long, val leadMs: Long, val latency: JumpLatency, val learns: Boolean) {
        var arrived = false
        var strayAtMs: Long? = null
    }

    private val readings = ArrayDeque<Reading>()

    /** Where the player said it starts, before it ran. */
    private var held: Reading? = null
    private var trackId: String? = null
    private var jump: Jump? = null

    /** The first position played without a gap up to the playhead: a seek back as far as here needs no fetch. */
    private var playedFromMs = 0L

    private var seekGapMs = MIN_SEEK_GAP_MS
    private var lastSeekAtMs: Long? = null
    private var nextSeekAtMs = 0L

    /** The gap the next seek of a playing track keeps from the last one. */
    val seekGap: Long get() = seekGapMs

    /** The position is known to move. */
    val reading: Boolean get() = readings.isNotEmpty()

    /** Two readings [AGREE_SPAN_MS] apart say the same. */
    val confirmed: Boolean get() = agreeing() >= 0

    /** The first reading the last one agrees with; -1 when there is none. */
    private fun agreeing(): Int {
        val last = readings.lastOrNull() ?: return -1
        return readings.indexOfFirst { last.atMs - it.atMs >= AGREE_SPAN_MS && abs(projected(it, last.atMs) - last.positionMs) <= AGREE_MS }
    }

    /** [trackId] plays from now on; does nothing while it already does. */
    fun track(trackId: String?) {
        if (trackId == this.trackId) return
        this.trackId = trackId
        interrupted()
        jump = null
        playedFromMs = 0L
        rate = 1f
    }

    /** The sound stopped: the readings so far say nothing about where it goes on. */
    fun interrupted() {
        readings.clear()
        held = null
    }

    /**
     * The player was sent to [toMs], [leadMs] ahead of live, by a load ([fromMs] null) or a seek. [learns] false: how
     * long this one takes says nothing about the next, so [latency] is not taught it.
     */
    fun jumped(nowMs: Long, fromMs: Long?, toMs: Long, leadMs: Long, latency: JumpLatency, learns: Boolean = true) {
        interrupted()
        jump = Jump(nowMs, fromMs, toMs, leadMs, latency, learns)
        if (latency !== bufferedSeekLatency) playedFromMs = toMs
        nextSeekAtMs = maxOf(nextSeekAtMs, nowMs + seekGapMs)
    }

    /** A seek that cut into a playing track: the next one waits longer, unless the last is long ago. */
    fun cut(nowMs: Long) {
        val last = lastSeekAtMs
        seekGapMs = if (last == null || nowMs - last > seekGapMs + CALM_MS) MIN_SEEK_GAP_MS else (seekGapMs * 2).coerceAtMost(MAX_SEEK_GAP_MS)
        lastSeekAtMs = nowMs
        nextSeekAtMs = nowMs + seekGapMs
    }

    fun nudged(nowMs: Long, rate: Float) {
        val moved = readings.map { Reading(nowMs, projected(it, nowMs)) }
        readings.clear()
        readings.addAll(moved)
        this.rate = rate
    }

    /** The playing track's position, as reported at [nowMs]. Non-null once, when it tells where the last jump landed. */
    fun reported(nowMs: Long, positionMs: Long): Landing? {
        if (jump?.let { arrived(it, nowMs, positionMs) } == false) return null
        val last = readings.lastOrNull()
        if (last != null && (positionMs < last.positionMs - STRAY_MS || positionMs > projected(last, nowMs) + STRAY_MS)) interrupted()
        val held = this.held?.takeIf { it.positionMs <= positionMs } ?: Reading(nowMs, positionMs).also { this.held = it }
        if (positionMs - held.positionMs < MOVING_MS) return null
        readings.addLast(Reading(nowMs, positionMs))
        if (readings.size > KEPT_READINGS) readings.removeFirst()
        val landed = jump?.takeIf { confirmed } ?: return null
        jump = null
        // Those before it were read while the device was still starting.
        repeat(agreeing()) { readings.removeFirst() }
        val reachedMs = positionMs(nowMs)!!
        val tookMs = nowMs - landed.atMs - (reachedMs - landed.toMs)
        if (landed.learns) landed.latency.measured(tookMs)
        // What the device needed to start its sound is most of a seek that fetches nothing.
        bufferedSeekLatency.guess(nowMs - held.atMs - (reachedMs - held.positionMs))
        return Landing(landed.leadMs - tookMs, tookMs, landed.latency)
    }

    /**
     * Whether a position is past the jump. One from before it can still come, and a load first reports the start of
     * the media; a player that stays elsewhere for [STRAY_WAIT_MS] went there, and that jump teaches nothing.
     */
    private fun arrived(jump: Jump, nowMs: Long, positionMs: Long): Boolean {
        if (jump.arrived) return true
        val tolerance = if (jump.fromMs == null) LOAD_STRAY_MS else SEEK_STRAY_MS
        val onward = jump.toMs + (nowMs - jump.atMs)
        val back = jump.fromMs != null && jump.fromMs > jump.toMs
        jump.arrived = positionMs >= jump.toMs - tolerance && positionMs <= onward + tolerance && (!back || positionMs < jump.fromMs!!)
        if (jump.arrived) return true
        val strayAtMs = jump.strayAtMs ?: nowMs.also { jump.strayAtMs = it }
        if (nowMs - strayAtMs < STRAY_WAIT_MS) return false
        this.jump = null
        return true
    }

    private fun projected(reading: Reading, nowMs: Long): Long = reading.positionMs + ((nowMs - reading.atMs) * rate.toDouble()).toLong()

    /** Where the player is, null until that is known. */
    fun positionMs(nowMs: Long): Long? = readings.maxOfOrNull { projected(it, nowMs) }

    /** What a playing track gets: the smallest correction that brings it back, or keeps it close until one can. */
    fun correction(nowMs: Long, live: LivePoint): LiveCorrection {
        val drift = (positionMs(nowMs) ?: return LiveCorrection.Hold(0L, null)) - live.liveMs
        val off = abs(drift)
        val nudging = rate != 1f
        if (off <= (if (nudging) NUDGED_MS else TOLERANCE_MS) || (nudging && (rate > 1f) == (drift > 0))) return LiveCorrection.Hold(drift, null)
        var why: Wait? = null
        val threshold = worthSeeking(SEEK_MS, bufferedSeekLatency)
        if (readings.size >= SURE_READINGS && readings.all { abs(projected(it, nowMs) - live.liveMs) > threshold }) {
            val seek = seek(drift, live)
            why = when {
                atEnd(seek, live) -> Wait.TrackEnd
                !seek.buffered && off <= FAR_MS -> Wait.NotBuffered
                nowMs < nextSeekAtMs -> Wait.Backoff
                else -> return seek
            }
        }
        if (drift < 0 && live.bufferedMs - (drift + live.liveMs) < NUDGE_BUFFER_MS && !bufferedToEnd(live)) return LiveCorrection.Hold(drift, why ?: Wait.LowBuffer)
        val nudge = if (off > SEEK_MS) FAST_NUDGE else NUDGE
        return LiveCorrection.Nudge(drift, if (drift < 0) 1f + nudge else 1f - nudge, (off / nudge).toLong(), why)
    }

    /** The seek a player that is silent anyway is worth, [positionMs] being where it is: nothing audible is cut. */
    fun silentSeek(positionMs: Long, live: LivePoint): LiveCorrection.Seek? {
        val seek = seek(positionMs - live.liveMs, live)
        return seek.takeIf { abs(it.driftMs) > worthSeeking(SILENT_SEEK_MS, it.latency) && !atEnd(it, live) }
    }

    /** The seek of a track stalled at [positionMs]: it has nothing to play there, so past [FAR_MS] it may as well wait at live. */
    fun stalledSeek(nowMs: Long, positionMs: Long, live: LivePoint): LiveCorrection.Seek? =
        seek(positionMs - live.liveMs, live).takeIf { it.driftMs < -FAR_MS && !atEnd(it, live) && nowMs >= nextSeekAtMs }

    /** A seek costs its latency in silence and lands within its spread: a drift near either is better played out. */
    private fun worthSeeking(leastMs: Long, latency: JumpLatency): Long = maxOf(leastMs, latency.ms, latency.spreadMs).coerceAtMost(FAR_MS)

    private fun seek(driftMs: Long, live: LivePoint): LiveCorrection.Seek {
        val target = live.liveMs + bufferedSeekLatency.ms
        val buffered = target >= playedFromMs && (target + BUFFER_SPARE_MS < live.bufferedMs || bufferedToEnd(live))
        return LiveCorrection.Seek(driftMs, if (buffered) bufferedSeekLatency else seekLatency, buffered)
    }

    private fun bufferedToEnd(live: LivePoint): Boolean = live.durationMs > 0 && live.bufferedMs >= live.durationMs - BUFFER_SPARE_MS

    /** Too little of the track is left after [seek] to be worth it; the next one starts at live anyway. */
    private fun atEnd(seek: LiveCorrection.Seek, live: LivePoint): Boolean =
        live.endMs - live.liveMs - seek.latency.ms < (if (abs(seek.driftMs) > FAR_MS) MIN_LEFT_FAR_MS else MIN_LEFT_MS)

    companion object {
        /** Past this, a track is out of step whatever it costs to bring it back. */
        const val FAR_MS = 5_000L
        private const val INITIAL_LOAD_MS = 1_500L
        private const val INITIAL_SEEK_MS = 800L
        private const val INITIAL_BUFFERED_SEEK_MS = 250L
        private const val KEPT_READINGS = 8
        private const val SURE_READINGS = 4
        private const val MOVING_MS = 100L
        private const val AGREE_MS = 100L
        private const val AGREE_SPAN_MS = 200L
        private const val STRAY_MS = 1_000L
        private const val LOAD_STRAY_MS = 1_000L
        private const val SEEK_STRAY_MS = 100L
        private const val STRAY_WAIT_MS = 2_500L
        private const val TOLERANCE_MS = 100L
        private const val NUDGED_MS = 30L
        private const val SEEK_MS = 1_000L
        private const val SILENT_SEEK_MS = 500L
        private const val BUFFER_SPARE_MS = 2_000L

        /** The pitch is kept, and a tempo this close to the track's own goes unnoticed. */
        private const val NUDGE = 0.03f
        private const val FAST_NUDGE = 0.05f
        private const val NUDGE_BUFFER_MS = 3_000L
        private const val MIN_LEFT_MS = 10_000L
        private const val MIN_LEFT_FAR_MS = 3_000L
        private const val MIN_SEEK_GAP_MS = 8_000L
        private const val MAX_SEEK_GAP_MS = 120_000L
        private const val CALM_MS = 60_000L
    }
}
