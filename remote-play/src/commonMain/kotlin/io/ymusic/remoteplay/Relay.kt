package io.ymusic.remoteplay

import kmpcommon.log.Logger
import kmphttp.WebSocket
import kmphttp.WebSocketEvent
import kmphttp.WebSocketFailure
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import okio.ByteString
import okio.IOException
import projectcommon.json.boolOrNull
import projectcommon.json.stringOrNull
import kotlin.concurrent.Volatile
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min

/**
 * The relay closed this socket with a reason: [code] is its close code (4401 the session ended, 4404 no such pair,
 * 4408 the pair went a minute without both sides, 4409 a newer socket of this session took the pair, 4429 too many
 * frames or bytes, 1009 a frame over the limit, 1001 the service restarted) or the HTTP status that refused the
 * upgrade.
 */
class RelayClosedException(val code: Int, detail: String) : IOException("relay closed: $code $detail") {
    val unauthorized: Boolean get() = code == 4401 || code == 401

    /** The pair no longer exists: coming back needs a new one. */
    val pairGone: Boolean get() = code == 4404 || code == 4408 || code == 1001 || code == 404

    val rateLimited: Boolean get() = code == 4429

    /** The service restarted: it holds no record and no pair any more. */
    val restarted: Boolean get() = code == 1001
}

/**
 * What one side of a pair may send now. The relay closes a side (4429) that sends more than 200 frames or 1 MiB in
 * any 10 s it counts, over however many sockets: [take] makes a frame wait for its turn instead, so a burst is
 * slowed, never cut off. One budget lives as long as its pair, through every socket this side opens for it.
 *
 * Two buckets that refill with time: [BURST_FRAMES] at once and [FRAMES_PER_SECOND] after, [BURST_BYTES] at once
 * and [BYTES_PER_SECOND] after, so no 10 s sees more than 180 frames or 944 KiB.
 */
internal class RelayBudget(private val clockMs: () -> Long = ::monotonicMs) {
    private val turn = Mutex()
    private var frames = BURST_FRAMES.toDouble()
    private var bytes = BURST_BYTES.toDouble()
    private var filledAt = clockMs()

    /** Returns once a frame of [size] bytes may go; frames go in the order they asked. */
    suspend fun take(size: Int) = turn.withLock {
        while (true) {
            val now = clockMs()
            val elapsedMs = (now - filledAt).coerceAtLeast(0L)
            filledAt = now
            frames = min(BURST_FRAMES.toDouble(), frames + elapsedMs * FRAMES_PER_SECOND / 1000.0)
            bytes = min(BURST_BYTES.toDouble(), bytes + elapsedMs * BYTES_PER_SECOND / 1000.0)
            if (frames >= 1.0 && bytes >= size) break
            val waitMs = max((1.0 - frames) * 1000.0 / FRAMES_PER_SECOND, (size - bytes) * 1000.0 / BYTES_PER_SECOND)
            delay(ceil(waitMs).toLong().coerceAtLeast(1L))
        }
        frames -= 1.0
        bytes -= size
    }

    companion object {
        const val BURST_FRAMES = 60
        const val FRAMES_PER_SECOND = 12

        /** Room for the largest frame and half again. */
        const val BURST_BYTES = 384 * 1024
        const val BYTES_PER_SECOND = 56 * 1024
    }
}

/**
 * One side's web socket to the relay of a pair. The relay forwards binary messages verbatim and tells presence in
 * text frames (`{"t":"peer","on":true|false}`); this turns that into [nextStay]: one [BytePipe] per stay of the
 * peer, so a handshake and a session run over each exactly as over a TCP connection.
 *
 * A stay begins at `peer on`, and also at a hello frame that arrives when no stay is open or the open one has
 * already had its hello: the peer started over (it rejoined, and the relay said nothing or said it late). It ends at
 * `peer off`, at the next stay's beginning, and when the socket goes.
 */
internal class RelaySocket(scope: CoroutineScope, events: Flow<WebSocketEvent>, private val log: Logger?, private val budget: RelayBudget) {
    private val stays = Channel<Stay>(Channel.UNLIMITED)

    @Volatile
    private var socket: WebSocket? = null

    /** Only the collector touches it. */
    private var current: Stay? = null

    private val job = scope.launch {
        val failure = try {
            events.collect { event ->
                when (event) {
                    is WebSocketEvent.Open -> socket = event.webSocket
                    is WebSocketEvent.Text -> onText(event.text)
                    is WebSocketEvent.Bytes -> onFrame(event.bytes)
                    is WebSocketEvent.Closing -> Unit
                    is WebSocketEvent.Closed -> if (event.code in FINAL_CLOSE_CODES) throw RelayClosedException(event.code, event.reason)
                }
            }
            null
        } catch (e: CancellationException) {
            end(null)
            throw e
        } catch (e: WebSocketFailure) {
            RelayClosedException(e.code, "upgrade refused")
        } catch (e: IOException) {
            e
        } catch (e: Exception) {
            IOException("the relay socket failed", e)
        }
        end(failure)
    }

    /** The peer's next stay; null once the socket closed. Fails with what ended the socket otherwise. */
    suspend fun nextStay(): Stay? {
        val next = stays.receiveCatching()
        next.exceptionOrNull()?.let { throw it }
        return next.getOrNull()
    }

    fun close() {
        socket?.close(NORMAL_CLOSURE, null)
        job.cancel()
    }

    private fun end(failure: IOException?) {
        current?.end(failure)
        current = null
        stays.close(failure)
    }

    private fun onText(text: String) {
        val message = try {
            Json.parseToJsonElement(text) as? JsonObject
        } catch (e: IllegalArgumentException) {
            log?.log(Logger.Level.WARN, "remote play: a relay text frame is not JSON", e)
            null
        }
        if (message?.stringOrNull("t") != "peer") return
        when (message.boolOrNull("on")) {
            true -> if (current?.open != true) begin()
            false -> {
                current?.end(null)
                current = null
            }
            null -> Unit
        }
    }

    private fun onFrame(frame: ByteString) {
        val hello = frame.size > 0 && frame[0] == SecureChannel.TYPE_HELLO
        var stay = current
        if (hello && (stay == null || stay.helloSeen || !stay.open)) {
            stay?.end(null)
            stay = begin()
        }
        if (stay == null) return
        if (hello) stay.helloSeen = true
        val sent = stay.inbox.trySend(frame)
        if (sent.isFailure && !sent.isClosed) {
            stay.end(IOException("$STAY_INBOX_FRAMES relayed frames unread"))
            current = null
        }
    }

    private fun begin(): Stay = Stay().also {
        current = it
        stays.trySend(it)
    }

    /** One stay of the peer. [close] ends it here only; the socket stays for the peer's next one. */
    inner class Stay : BytePipe {
        val inbox = Channel<ByteString>(STAY_INBOX_FRAMES)
        var helloSeen = false

        @Volatile
        var open = true
            private set

        /** The peer left or the socket went; false when only this side closed the stay. */
        @Volatile
        var left = false
            private set

        fun end(failure: IOException?) {
            left = true
            open = false
            inbox.close(failure)
        }

        override suspend fun read(): ByteString? {
            val next = inbox.receiveCatching()
            next.exceptionOrNull()?.let { throw it }
            return next.getOrNull()
        }

        override suspend fun write(frame: ByteString) {
            if (frame.size > BytePipe.MAX_FRAME_BYTES) throw RemotePlayProtocolException("frame of ${frame.size} bytes")
            if (!open) throw IOException("the peer left the relay")
            budget.take(frame.size)
            if (socket?.send(frame) != true) throw IOException("the relay socket is closed")
        }

        override fun close() {
            open = false
            inbox.close()
        }
    }

    private companion object {
        const val NORMAL_CLOSURE = 1000
        const val STAY_INBOX_FRAMES = 256
        val FINAL_CLOSE_CODES = setOf(4401, 4404, 4408, 4409, 4429, 1001, 1009)
    }
}
