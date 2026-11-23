package kmphttp

import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.buffer
import kotlinx.coroutines.flow.callbackFlow
import okio.ByteString

/** What happened to a web socket, as [KmpHttpClient.webSocketEvents] emits it. */
sealed interface WebSocketEvent {
    /** The upgrade was accepted; [webSocket] is the handle to send on and close. */
    class Open(val webSocket: WebSocket, val response: Response) : WebSocketEvent

    class Text(val text: String) : WebSocketEvent

    class Bytes(val bytes: ByteString) : WebSocketEvent

    /** The peer sent its close frame; the flow answers it with a normal closure (1000). */
    class Closing(val code: Int, val reason: String) : WebSocketEvent

    /** The last event of a gracefully closed socket. */
    class Closed(val code: Int, val reason: String) : WebSocketEvent
}

/**
 * Opens a web socket for [request] when collected and emits its events, the coroutine way of
 * [KmpHttpClient.newWebSocket]: [WebSocketEvent.Open] first, messages in order, and the flow
 * completes after [WebSocketEvent.Closed]. A failure is thrown from the collector as
 * [WebSocketFailure] (or the transport's own exception) — with the refused upgrade's response
 * when there was one. Cancelling the collector cancels the socket.
 *
 * Events are buffered without limit: the listener callbacks cannot wait for a slow collector.
 */
fun KmpHttpClient.webSocketEvents(request: Request): Flow<WebSocketEvent> = callbackFlow {
    val socket = newWebSocket(
        request,
        object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) {
                trySend(WebSocketEvent.Open(webSocket, response))
            }

            override fun onMessage(webSocket: WebSocket, text: String) {
                trySend(WebSocketEvent.Text(text))
            }

            override fun onMessage(webSocket: WebSocket, bytes: ByteString) {
                trySend(WebSocketEvent.Bytes(bytes))
            }

            override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                trySend(WebSocketEvent.Closing(code, reason))
                webSocket.close(NORMAL_CLOSURE, null)
            }

            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                trySend(WebSocketEvent.Closed(code, reason))
                channel.close()
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                response?.close()
                channel.close(if (response != null) WebSocketFailure(response.code, t) else t)
            }
        },
    )
    awaitClose { socket.cancel() }
}.buffer(Channel.UNLIMITED)

private const val NORMAL_CLOSURE = 1000

/** The server answered the upgrade with [code] instead of 101 Switching Protocols. */
class WebSocketFailure(val code: Int, cause: Throwable) : Exception("web socket upgrade refused: HTTP $code", cause)
