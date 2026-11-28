package kmphttp

import okio.ByteString

actual interface WebSocket {
    actual fun request(): Request

    actual fun queueSize(): Long

    actual fun send(text: String): Boolean

    actual fun send(bytes: ByteString): Boolean

    actual fun close(code: Int, reason: String?): Boolean

    actual fun cancel()
}

actual abstract class WebSocketListener actual constructor() {
    actual open fun onOpen(webSocket: WebSocket, response: Response) {}

    actual open fun onMessage(webSocket: WebSocket, text: String) {}

    actual open fun onMessage(webSocket: WebSocket, bytes: ByteString) {}

    actual open fun onClosing(webSocket: WebSocket, code: Int, reason: String) {}

    actual open fun onClosed(webSocket: WebSocket, code: Int, reason: String) {}

    actual open fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {}
}
