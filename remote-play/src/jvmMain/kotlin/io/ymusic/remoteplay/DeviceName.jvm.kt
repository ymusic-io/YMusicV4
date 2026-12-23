package io.ymusic.remoteplay

import kmpcommon.WorkerThread
import java.io.IOException
import java.net.InetAddress

@WorkerThread
actual fun defaultRemoteDeviceName(): String {
    val host = System.getenv("COMPUTERNAME") ?: try {
        InetAddress.getLocalHost().hostName
    } catch (_: IOException) {
        // A machine whose own name does not resolve still has a usable default below.
        null
    }
    return host?.substringBefore('.')?.takeIf { it.isNotBlank() && it != "localhost" } ?: "Desktop"
}
