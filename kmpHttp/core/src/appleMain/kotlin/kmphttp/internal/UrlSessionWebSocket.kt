package kmphttp.internal

import kmphttp.Request
import kmphttp.Response
import kmphttp.WebSocket
import kmphttp.WebSocketListener
import kmphttp.toIOException
import kotlinx.atomicfu.locks.SynchronizedObject
import kotlinx.atomicfu.locks.synchronized
import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.UnsafeNumber
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.convert
import kotlinx.cinterop.usePinned
import okio.ByteString
import okio.ByteString.Companion.toByteString
import okio.IOException
import platform.Foundation.NSData
import platform.Foundation.NSError
import platform.Foundation.NSHTTPURLResponse
import platform.Foundation.NSString
import platform.Foundation.NSURLSession
import platform.Foundation.NSURLSessionDataDelegateProtocol
import platform.Foundation.NSURLSessionTask
import platform.Foundation.NSURLSessionWebSocketCloseCode
import platform.Foundation.NSURLSessionWebSocketDelegateProtocol
import platform.Foundation.NSURLSessionWebSocketMessage
import platform.Foundation.NSURLSessionWebSocketMessageTypeString
import platform.Foundation.NSURLSessionWebSocketTask
import platform.Foundation.NSUTF8StringEncoding
import platform.Foundation.create
import platform.Foundation.dataUsingEncoding
import platform.darwin.NSObject
import platform.posix.memcpy

/**
 * [WebSocket] over an `NSURLSessionWebSocketTask` of the client's session, so its TLS config applies.
 * Registered with the session's forwarding delegate under the task's description; [listener] hears
 * the delegate queue's callbacks, which run one at a time.
 *
 * NSURLSession answers the peer's close frame itself, so a server close is [WebSocketListener.onClosing]
 * followed at once by [WebSocketListener.onClosed].
 */
@OptIn(ExperimentalForeignApi::class, BetaInteropApi::class, UnsafeNumber::class)
internal class UrlSessionWebSocket(
    private val request: Request,
    private val listener: WebSocketListener,
    private val buildOpenResponse: (NSHTTPURLResponse) -> Response,
    private val onFinished: () -> Unit,
) : WebSocket {

    /** What the session's forwarding delegate is handed for this task. */
    val delegate: NSURLSessionDataDelegateProtocol = Delegate(this)

    private val lock = SynchronizedObject()
    private var task: NSURLSessionWebSocketTask? = null
    private val pending = mutableListOf<Pair<NSURLSessionWebSocketMessage, Long>>()
    private var queueBytes = 0L
    private var closeSent: Pair<Int, String>? = null
    private var finished = false

    /** Runs [task] once the upgrade request is ready; what was sent or closed before goes out now. */
    fun start(task: NSURLSessionWebSocketTask) {
        val queued = synchronized(lock) {
            if (finished) return
            this.task = task
            pending.toList().also { pending.clear() }
        }
        task.resume()
        queued.forEach { (message, size) -> transmit(task, message, size) }
        synchronized(lock) { closeSent }?.let { (code, reason) -> sendClose(task, code, reason) }
    }

    fun failToStart(error: Throwable) {
        fail(error, null)
    }

    override fun request(): Request = request

    override fun queueSize(): Long = synchronized(lock) { queueBytes }

    override fun send(text: String): Boolean {
        @Suppress("CAST_NEVER_SUCCEEDS")
        val size = (text as NSString).dataUsingEncoding(NSUTF8StringEncoding)?.length?.toLong() ?: 0L
        return enqueue(NSURLSessionWebSocketMessage(string = text), size)
    }

    override fun send(bytes: ByteString): Boolean = enqueue(NSURLSessionWebSocketMessage(data = bytes.toNSData()), bytes.size.toLong())

    private fun enqueue(message: NSURLSessionWebSocketMessage, size: Long): Boolean {
        val running = synchronized(lock) {
            if (finished || closeSent != null || queueBytes + size > MAX_QUEUE_SIZE) return false
            queueBytes += size
            task ?: run {
                pending += message to size
                null
            }
        }
        if (running != null) transmit(running, message, size)
        return true
    }

    private fun transmit(task: NSURLSessionWebSocketTask, message: NSURLSessionWebSocketMessage, size: Long) {
        task.sendMessage(message) { error ->
            synchronized(lock) { queueBytes -= size }
            if (error != null) fail(error.toIOException(), null)
        }
    }

    override fun close(code: Int, reason: String?): Boolean {
        require(code in 1000..4999) { "invalid close code: $code" }
        val running = synchronized(lock) {
            if (finished || closeSent != null) return false
            closeSent = code to reason.orEmpty()
            task
        }
        if (running != null) sendClose(running, code, reason.orEmpty())
        return true
    }

    private fun sendClose(task: NSURLSessionWebSocketTask, code: Int, reason: String) {
        @Suppress("CAST_NEVER_SUCCEEDS")
        val reasonData = (reason as NSString).dataUsingEncoding(NSUTF8StringEncoding)
        task.cancelWithCloseCode(code.convert<NSURLSessionWebSocketCloseCode>(), reasonData)
    }

    override fun cancel() {
        synchronized(lock) { task }?.cancel()
        fail(IOException("Canceled"), null)
    }

    fun onOpen(webSocketTask: NSURLSessionWebSocketTask) {
        val response = (webSocketTask.response as? NSHTTPURLResponse)?.let(buildOpenResponse)
        if (synchronized(lock) { finished }) return
        if (response != null) listener.onOpen(this, response)
        receiveNext()
    }

    fun onClose(didCloseWithCode: NSURLSessionWebSocketCloseCode, reason: NSData?) {
        val text = reason?.toByteArray()?.decodeToString().orEmpty()
        val code = didCloseWithCode.toInt()
        synchronized(lock) {
            if (finished) return
        }
        listener.onClosing(this, code, text)
        finish { listener.onClosed(this, code, text) }
    }

    fun onComplete(task: NSURLSessionTask, didCompleteWithError: NSError?) {
        val sent = synchronized(lock) { closeSent }
        when {
            sent != null -> finish { listener.onClosed(this, sent.first, sent.second) }
            didCompleteWithError != null -> {
                val refused = (task.response as? NSHTTPURLResponse)?.takeIf { it.statusCode.toInt() != 101 }
                fail(didCompleteWithError.toIOException(), refused?.let(buildOpenResponse))
            }
            else -> finish { listener.onClosed(this, NORMAL_CLOSURE, "") }
        }
    }

    private fun receiveNext() {
        val task = synchronized(lock) { task } ?: return
        // A receive error is not reported here: the close or failure reaches the delegate too, with its details.
        task.receiveMessageWithCompletionHandler { message, _ ->
            if (message == null || synchronized(lock) { finished }) return@receiveMessageWithCompletionHandler
            if (message.type == NSURLSessionWebSocketMessageTypeString) {
                listener.onMessage(this, message.string.orEmpty())
            } else {
                listener.onMessage(this, message.data?.toByteArray()?.toByteString() ?: ByteString.EMPTY)
            }
            receiveNext()
        }
    }

    private fun fail(error: Throwable, response: Response?) {
        finish { listener.onFailure(this, error, response) }
    }

    private inline fun finish(report: () -> Unit) {
        synchronized(lock) {
            if (finished) return
            finished = true
        }
        try {
            report()
        } finally {
            onFinished()
        }
    }
}

@OptIn(UnsafeNumber::class)
private class Delegate(private val socket: UrlSessionWebSocket) :
    NSObject(),
    NSURLSessionDataDelegateProtocol,
    NSURLSessionWebSocketDelegateProtocol {
    override fun URLSession(session: NSURLSession, webSocketTask: NSURLSessionWebSocketTask, didOpenWithProtocol: String?) {
        socket.onOpen(webSocketTask)
    }

    override fun URLSession(
        session: NSURLSession,
        webSocketTask: NSURLSessionWebSocketTask,
        didCloseWithCode: NSURLSessionWebSocketCloseCode,
        reason: NSData?,
    ) {
        socket.onClose(didCloseWithCode, reason)
    }

    override fun URLSession(session: NSURLSession, task: NSURLSessionTask, didCompleteWithError: NSError?) {
        socket.onComplete(task, didCompleteWithError)
    }
}

private const val MAX_QUEUE_SIZE = 16L * 1024 * 1024
private const val NORMAL_CLOSURE = 1000

@OptIn(ExperimentalForeignApi::class, UnsafeNumber::class)
private fun NSData.toByteArray(): ByteArray {
    val size = length.toInt()
    val bytes = ByteArray(size)
    if (size > 0) bytes.usePinned { memcpy(it.addressOf(0), this.bytes, length) }
    return bytes
}

@OptIn(ExperimentalForeignApi::class, BetaInteropApi::class)
private fun ByteString.toNSData(): NSData {
    val bytes = toByteArray()
    if (bytes.isEmpty()) return NSData()
    return bytes.usePinned { NSData.create(bytes = it.addressOf(0), length = bytes.size.convert()) }
}
