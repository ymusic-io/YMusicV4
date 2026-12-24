package io.ymusic.telemetry

import kmpcommon.log.Logger
import kmphttp.HttpStatusException
import kotlinx.coroutines.delay
import okio.FileSystem
import okio.IOException
import okio.Path

private val RETRY_DELAYS_MS = longArrayOf(2_000, 10_000)

/** Runs [upload], again after a pause while the service can't be reached or answers 5xx; any other refusal is final. */
internal suspend fun retryingUpload(log: Logger, upload: suspend () -> Unit) {
    for (delayMs in RETRY_DELAYS_MS) {
        try {
            return upload()
        } catch (e: IOException) {
            log.log(Logger.Level.WARN, "upload failed, retrying in $delayMs ms", e)
        } catch (e: HttpStatusException) {
            if (e.code < 500) throw e
            log.log(Logger.Level.WARN, "upload failed, retrying in $delayMs ms", e)
        }
        delay(delayMs)
    }
    upload()
}

/** A file left behind only takes space until the next upload stages over it. */
internal fun FileSystem.deleteStaged(path: Path, log: Logger) {
    try {
        delete(path, mustExist = false)
    } catch (e: IOException) {
        log.log(Logger.Level.WARN, "staged upload $path not deleted", e)
    }
}
