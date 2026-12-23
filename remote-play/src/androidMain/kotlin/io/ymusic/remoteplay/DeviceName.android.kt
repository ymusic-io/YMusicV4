package io.ymusic.remoteplay

import android.os.Build
import kmpcommon.WorkerThread

@WorkerThread
actual fun defaultRemoteDeviceName(): String {
    val model = Build.MODEL.orEmpty().trim()
    val maker = Build.MANUFACTURER.orEmpty().trim()
    return when {
        model.isEmpty() -> maker.ifEmpty { "Android" }
        maker.isEmpty() || model.startsWith(maker, ignoreCase = true) -> model
        else -> "$maker $model"
    }
}
