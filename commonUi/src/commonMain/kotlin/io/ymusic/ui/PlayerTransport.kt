package io.ymusic.ui

import io.ymusic.player.Player

/**
 * Seeks, skips and queue jumps from every control (the app's, the shortcuts', the OS media sessions'): [LiveMode] takes
 * them while this device follows a room, the [player] otherwise. Main thread.
 */
class PlayerTransport internal constructor(val player: Player, private val live: () -> LiveMode?) {
    fun seekTo(positionMs: Long) {
        if (live()?.seekTo(positionMs) != true) player.seekTo(positionMs)
    }

    fun skipNext() {
        if (live()?.skipNext() != true) player.skipNext()
    }

    fun skipPrev() {
        if (live()?.skipPrev() != true) player.skipPrev()
    }

    fun playAt(index: Int) {
        if (live()?.playAt(index) != true) player.playAt(index)
    }

    fun fastForward(ms: Long = 10_000L) = seekTo(player.progress.value.positionMs + ms)

    fun rewind(ms: Long = 10_000L) = seekTo((player.progress.value.positionMs - ms).coerceAtLeast(0L))

    /** [player] with its seeks, skips and jumps going through here, for a bridge that drives a [Player]. */
    fun asPlayer(): Player = object : Player by player {
        override fun seekTo(positionMs: Long) = this@PlayerTransport.seekTo(positionMs)

        override fun skipNext() = this@PlayerTransport.skipNext()

        override fun skipPrev() = this@PlayerTransport.skipPrev()

        override fun playAt(index: Int) = this@PlayerTransport.playAt(index)

        override fun fastForward(ms: Long) = this@PlayerTransport.fastForward(ms)

        override fun rewind(ms: Long) = this@PlayerTransport.rewind(ms)
    }
}
