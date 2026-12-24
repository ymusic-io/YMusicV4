package io.ymusic.telemetry

import io.sentry.kotlin.multiplatform.Sentry
import io.sentry.kotlin.multiplatform.protocol.UserFeedback
import io.ymusic.logstore.LogStore
import io.ymusic.remoteconfig.ApiService
import kmpcommon.log.Logger
import kmphttp.HttpStatusException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.async
import kotlinx.coroutines.supervisorScope
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeoutOrNull
import okio.FileSystem
import okio.Path

/**
 * The Feedback screen's report, which goes two ways that don't depend on each other: an anonymous Sentry
 * event, and the same text with the whole app log to the config service ([ApiService.uploadFeedback]).
 */
class FeedbackReports(
    /** Null when this build has no service: only the Sentry event goes. */
    private val api: ApiService?,
    private val logStore: LogStore,
    /** Where the log is exported for its upload; deleted after it. */
    private val exportFile: Path,
    private val fileSystem: FileSystem,
    private val log: Logger,
) {
    /** One upload at a time: they share [exportFile]. */
    private val uploading = Mutex()

    /** Both go at once, and one failing leaves the other running. Throws the upload's failure, else the event's, after both ended. */
    suspend fun send(subject: String, message: String?) = supervisorScope {
        val reported = async(Dispatchers.IO) { captureFeedbackReport(subject, message) }
        val uploaded = api?.let { async(Dispatchers.IO) { uploading.withLock { upload(it, subject, message) } } }
        try {
            uploaded?.await()
        } catch (uploadFailure: Exception) {
            try {
                reported.await()
            } catch (eventFailure: Exception) {
                uploadFailure.addSuppressed(eventFailure)
            }
            throw uploadFailure
        }
        reported.await()
    }

    private suspend fun upload(api: ApiService, subject: String, message: String?) {
        try {
            val gzippedLog = exportFile.takeIf { exportLog() }
            try {
                retryingUpload(log) { api.uploadFeedback(subject, message, gzippedLog, fileSystem) }
            } catch (e: HttpStatusException) {
                if (e.code != 413 || gzippedLog == null) throw e
                log.log(Logger.Level.WARN, "feedback goes without the log: too large", e)
                retryingUpload(log) { api.uploadFeedback(subject, message, null, fileSystem) }
            }
        } finally {
            fileSystem.deleteStaged(exportFile, log)
        }
    }

    /** False when the report must go without the log: its export failed or the log store is stuck. */
    private suspend fun exportLog(): Boolean {
        try {
            withTimeoutOrNull(EXPORT_TIMEOUT_MS) { logStore.exportGzip(fileSystem, exportFile) }
                ?: return false.also { log.log(Logger.Level.WARN, "log export for feedback timed out") }
            return true
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            log.log(Logger.Level.WARN, "log export for feedback failed", e)
            return false
        }
    }

    private companion object {
        const val EXPORT_TIMEOUT_MS = 15_000L
    }
}

/**
 * One anonymous feedback event titled "Feedback: [subject]"; a user quoting their Device ID finds it by
 * the device_id tag. A [message] is also linked to the event in the feedback inbox. Every report is its
 * own issue. A no-op until Sentry.init ran (the SDK hands back the empty id).
 */
private fun captureFeedbackReport(subject: String, message: String?) {
    val eventId = Sentry.captureMessage("Feedback: $subject") { scope ->
        scope.setTag(REPORT_TYPE_TAG, REPORT_TYPE_FEEDBACK)
    }
    if (message == null || eventId.toString().all { char -> char == '0' || char == '-' }) return
    Sentry.captureUserFeedback(UserFeedback(eventId).also { it.comments = message })
}

internal const val REPORT_TYPE_TAG = "report_type"
internal const val REPORT_TYPE_FEEDBACK = "feedback"
internal const val REPORT_TYPE_ERROR = "error"
