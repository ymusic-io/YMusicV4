package kmphttp

import okio.ByteString

/**
 * A non-blocking interface to a web socket, OkHttp's `WebSocket`. Create one with
 * [KmpHttpClient.newWebSocket]; the [WebSocketListener] hears everything that happens to it, or use
 * [KmpHttpClient.webSocketEvents] to consume it as a flow.
 *
 * Messages are queued and sent in order; [send] returns false once the socket is closing, closed,
 * failed or cancelled, or when the outgoing queue would exceed 16 MiB.
 */
expect interface WebSocket {
    /** The original request that initiated this web socket. */
    fun request(): Request

    /** Bytes of messages enqueued but not yet transmitted. */
    fun queueSize(): Long

    /** Enqueues [text] as a UTF-8 text frame. */
    fun send(text: String): Boolean

    /** Enqueues [bytes] as a binary frame. */
    fun send(bytes: ByteString): Boolean

    /**
     * Starts a graceful shutdown: already-enqueued messages are sent first, then the close frame
     * with [code] (RFC 6455 §7.4) and an optional [reason] of at most 123 UTF-8 bytes.
     */
    fun close(code: Int, reason: String?): Boolean

    /** Immediately and violently releases the socket, discarding enqueued messages. */
    fun cancel()
}

/** Callbacks of a [WebSocket], called on a background thread, one at a time, in order. */
expect abstract class WebSocketListener() {
    /** The remote peer accepted the upgrade; [response] is the 101 answer. */
    open fun onOpen(webSocket: WebSocket, response: Response)

    open fun onMessage(webSocket: WebSocket, text: String)

    open fun onMessage(webSocket: WebSocket, bytes: ByteString)

    /** The remote peer will send no more messages. */
    open fun onClosing(webSocket: WebSocket, code: Int, reason: String)

    /** Both peers have sent their close frame; the socket is released. */
    open fun onClosed(webSocket: WebSocket, code: Int, reason: String)

    /**
     * The socket failed (a network error, or the server refused the upgrade, in which case
     * [response] holds its answer). No further callbacks follow.
     */
    open fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?)
}
