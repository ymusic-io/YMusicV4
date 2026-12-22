package io.ymusic.player.mse

/**
 * A load's start position, shown as the play-head until the video is there: base.js reports 0 while a load is in
 * flight, and a seek made on that 0 (a skip segment at the track's start) replaces the load's start.
 */
internal class PendingStart {
    private var startMs: Long? = null
    private var lastReportMs = Long.MAX_VALUE

    fun load(startPositionMs: Long) {
        startMs = startPositionMs.takeIf { it > 0L }
        lastReportMs = Long.MAX_VALUE
    }

    fun clear() {
        startMs = null
    }

    /** [reportedMs] once the video is at its start, or [playing] on from elsewhere; the start until then. */
    fun position(reportedMs: Long, playing: Boolean): Long {
        val start = startMs ?: return reportedMs
        val playsOn = playing && reportedMs > lastReportMs
        if (reportedMs >= start - SLACK_MS || playsOn) {
            startMs = null
            return reportedMs
        }
        lastReportMs = reportedMs
        return start
    }

    private companion object {
        const val SLACK_MS = 1_000L
    }
}
