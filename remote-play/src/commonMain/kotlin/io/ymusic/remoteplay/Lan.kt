package io.ymusic.remoteplay

import kmpcommon.WorkerThread
import okio.IOException

/** A device record holds this many addresses at most. */
internal const val MAX_LAN_ADDRESSES = 4

/** A TCP port this device listens on for controllers on its local network. */
internal interface LanListener {
    val port: Int

    /**
     * The next connection. Fails with a [LanConnectionException] when only that connection could not be set up (its
     * socket is closed, the listener goes on), with another `IOException` once the listener is closed or broke.
     * Cancelling the wait closes the listener.
     */
    suspend fun accept(): BytePipe

    fun close()
}

/** An accepted connection failed before it became a pipe, as one whose peer reset it before the accept does. */
internal class LanConnectionException(cause: IOException) : IOException("an accepted connection failed: ${cause.message}", cause)

/** Listens on a free port of every local interface; null where the platform has no listener. Throws an `IOException` when the bind fails. */
@WorkerThread
internal expect fun openLanListener(): LanListener?

/** This device's IPv4 addresses on its local networks as literals, private ones first, at most [MAX_LAN_ADDRESSES]. */
@WorkerThread
internal expect fun lanAddresses(): List<String>

/**
 * Connects to a [LanListener] at the IPv4 literal [address]. Fails with an `IOException` when [address] is not one,
 * when nothing answers within [timeoutMs], and where the platform has no local-network client. Cancelling drops the
 * attempt.
 */
internal expect suspend fun connectLan(address: String, port: Int, timeoutMs: Int): BytePipe

/** A dotted quad of octets 0 to 255 without leading zeros, as the service's `isIPv4` and Rust's `Ipv4Addr` read one. */
internal fun isIpv4Literal(address: String): Boolean {
    val octets = address.split('.')
    return octets.size == 4 && octets.all { octet ->
        octet.length in 1..3 && octet.all { it in '0'..'9' } && (octet.length == 1 || octet[0] != '0') && octet.toInt() <= 255
    }
}

/** What this device calls itself to the others of its account until the user names it. */
@WorkerThread
expect fun defaultRemoteDeviceName(): String
