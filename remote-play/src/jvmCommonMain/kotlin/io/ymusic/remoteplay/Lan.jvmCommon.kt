package io.ymusic.remoteplay

import kmpcommon.WorkerThread
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import okio.ByteString
import okio.buffer
import okio.sink
import okio.source
import java.io.IOException
import java.net.Inet4Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.ServerSocket
import java.net.Socket
import kotlin.coroutines.EmptyCoroutineContext

/**
 * Runs the blocking [block] on the IO pool. A java.net call does not hear an interrupt, so cancelling runs
 * [onCancel], which closes the socket the call waits on.
 */
private suspend fun <T> blockingIo(onCancel: () -> Unit, block: () -> T): T = suspendCancellableCoroutine { continuation ->
    continuation.invokeOnCancellation { onCancel() }
    Dispatchers.IO.dispatch(continuation.context) { continuation.resumeWith(runCatching(block)) }
}

private fun Socket.closeQuietly() {
    try {
        close()
    } catch (_: IOException) {
        // closeQuietly: the socket is being thrown away.
    }
}

/** Off the caller's thread: closing a socket on Android's main thread can trip its network guard. */
private fun closeOffThread(close: () -> Unit) {
    Dispatchers.IO.dispatch(EmptyCoroutineContext) {
        try {
            close()
        } catch (_: IOException) {
            // closeQuietly: the socket is being thrown away.
        }
    }
}

/** A frame on TCP is a 4-byte big-endian length, then that many bytes. */
internal class TcpPipe(private val socket: Socket) : BytePipe {
    private val source = socket.source().buffer()
    private val sink = socket.sink().buffer()

    init {
        socket.tcpNoDelay = true
        socket.soTimeout = READ_TIMEOUT_MS
    }

    override suspend fun read(): ByteString? = blockingIo(::close) {
        if (source.exhausted()) return@blockingIo null
        val length = source.readInt()
        if (length <= 0 || length > BytePipe.MAX_FRAME_BYTES) throw RemotePlayProtocolException("frame of $length bytes")
        source.readByteString(length.toLong())
    }

    override suspend fun write(frame: ByteString) = blockingIo(::close) {
        if (frame.size > BytePipe.MAX_FRAME_BYTES) throw RemotePlayProtocolException("frame of ${frame.size} bytes")
        sink.writeInt(frame.size)
        sink.write(frame)
        sink.flush()
    }

    override fun close() = closeOffThread(socket::close)

    private companion object {
        /** Past a controller's ping interval and a host's answer to it: a peer silent this long is gone. */
        const val READ_TIMEOUT_MS = 35_000
    }
}

private class JvmLanListener(private val server: ServerSocket) : LanListener {
    override val port: Int get() = server.localPort

    // The JDK binds an IPv4 wildcard as the IPv6 one, so an IPv6 peer is refused here.
    override suspend fun accept(): BytePipe = blockingIo(::close) {
        var socket = server.accept()
        while (socket.inetAddress !is Inet4Address) {
            socket.closeQuietly()
            socket = server.accept()
        }
        try {
            TcpPipe(socket)
        } catch (e: IOException) {
            socket.closeQuietly()
            throw LanConnectionException(e)
        }
    }

    override fun close() = closeOffThread(server::close)
}

@WorkerThread
internal actual fun openLanListener(): LanListener? = JvmLanListener(ServerSocket(0, ACCEPT_BACKLOG, InetAddress.getByName("0.0.0.0")))

@WorkerThread
internal actual fun lanAddresses(): List<String> {
    val addresses = NetworkInterface.getNetworkInterfaces()?.toList().orEmpty()
        .filter { it.isUp && !it.isLoopback && !it.isPointToPoint }
        .flatMap { it.inetAddresses.toList() }
        .filterIsInstance<Inet4Address>()
        .filter { !it.isLoopbackAddress && !it.isLinkLocalAddress && !it.isMulticastAddress && !it.isAnyLocalAddress }
    val ordered = addresses.filter { it.isSiteLocalAddress } + addresses.filter { !it.isSiteLocalAddress }
    return ordered.mapNotNull { it.hostAddress }.distinct().take(MAX_LAN_ADDRESSES)
}

internal actual suspend fun connectLan(address: String, port: Int, timeoutMs: Int): BytePipe {
    // Only a literal: a name would be looked up, and a record never holds one.
    if (!isIpv4Literal(address)) throw IOException("not an IPv4 literal")
    val socket = Socket()
    return blockingIo({ closeOffThread(socket::close) }) {
        try {
            socket.connect(InetSocketAddress(InetAddress.getByName(address), port), timeoutMs)
            TcpPipe(socket)
        } catch (e: IOException) {
            socket.close()
            throw e
        }
    }
}

private const val ACCEPT_BACKLOG = 16
