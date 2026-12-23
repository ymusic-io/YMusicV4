package io.ymusic.remoteplay

import kmpcommon.WorkerThread
import okio.IOException
import platform.Foundation.NSProcessInfo

// No local-network transport on Apple platforms yet: a controller there goes through the relay.

@WorkerThread
internal actual fun openLanListener(): LanListener? = null

@WorkerThread
internal actual fun lanAddresses(): List<String> = emptyList()

internal actual suspend fun connectLan(address: String, port: Int, timeoutMs: Int): BytePipe =
    throw IOException("no local-network transport on this platform")

@WorkerThread
actual fun defaultRemoteDeviceName(): String = NSProcessInfo.processInfo.hostName.substringBefore('.').ifBlank { "Apple device" }
