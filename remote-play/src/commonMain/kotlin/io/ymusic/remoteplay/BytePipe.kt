package io.ymusic.remoteplay

import okio.ByteString

/**
 * An ordered, reliable pipe of whole frames between two devices: a TCP connection on the local network
 * (each frame behind a 4-byte length) or one stay of the peer on a relay web socket (each frame one binary
 * message). Everything above it is the same code for both.
 *
 * A frame is a [ByteString], not a stream: it is at most [MAX_FRAME_BYTES], a web socket hands a message over
 * whole, and a sealed frame is only usable once its tag has been checked over all of it. Longer messages are
 * cut into several frames by [SecureChannel].
 *
 * [read] and [write] are main-safe and cancellable; cancelling one that is under way may end the pipe.
 */
interface BytePipe {
    /** The next frame; null once the peer ended the pipe. Fails with an `IOException` when the pipe broke. */
    suspend fun read(): ByteString?

    /** Fails with an `IOException` when the pipe is closed or broke. */
    suspend fun write(frame: ByteString)

    /** Ends the pipe: a [read] or [write] under way fails or ends. Safe from any thread, more than once. */
    fun close()

    companion object {
        /** The longest frame either side sends or accepts, the relay's limit for one binary message. */
        const val MAX_FRAME_BYTES = 256 * 1024
    }
}
