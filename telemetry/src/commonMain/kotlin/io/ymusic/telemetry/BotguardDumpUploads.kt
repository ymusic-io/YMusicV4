package io.ymusic.telemetry

import io.ymusic.remoteconfig.ApiService
import io.ymusic.remoteconfig.Features
import io.ymusic.remoteconfig.RemoteConfig
import io.ymusic.settings.AppSettings
import io.ymusic.settings.SettingsStore
import io.ymusic.settings.flow
import io.ymusic.settings.put
import kmpcommon.io.AsyncSource
import kmpcommon.io.writeAll
import kmpcommon.log.Logger
import kmpcommon.log.info
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import okio.FileSystem
import okio.Path
import okio.buffer
import okio.gzip
import okio.use

/**
 * Sends the BotGuard session behind a rejected PO token to the config service
 * ([ApiService.uploadBotguardDump]): only while anonymous reports are on and the service takes this device's
 * dumps, and at most one per [Features.botguardLogsThrottleMs]. Best effort: a dump that does not go is a
 * log line, never a crash record.
 */
class BotguardDumpUploads(
    /** Null when this build has no service: nothing is ever sent. */
    private val api: ApiService?,
    private val remoteConfig: RemoteConfig,
    private val settings: SettingsStore,
    /** Where a dump is gzipped for its upload; deleted after it. */
    private val stagedFile: Path,
    private val fileSystem: FileSystem,
    /** Outlives the player engine that recorded the dump. */
    private val scope: CoroutineScope,
    private val now: () -> Long,
    private val log: Logger,
) {
    /** One upload at a time: they share [stagedFile] and the throttle. */
    private val running = Mutex()

    /** Returns at once. [open] is called on [Dispatchers.IO] when its turn comes: a dump the engine's cache trimmed by then is not sent. */
    fun offer(open: () -> AsyncSource) {
        if (api == null) return
        scope.launch(Dispatchers.IO) {
            try {
                running.withLock { if (isWanted()) upload(api, open) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                log.log(Logger.Level.WARN, "BotGuard dump not uploaded", e)
            }
        }
    }

    private suspend fun isWanted(): Boolean {
        if (!settings.flow(AppSettings.crashReports).value) return false
        val features = remoteConfig.awaitLoaded().features
        if (!features.acceptBotguardLogs) return false
        val uploadedAt = settings.flow(AppSettings.botguardDumpUploadedAt).value.toLongOrNull() ?: return true
        return now() - uploadedAt !in 0 until features.botguardLogsThrottleMs
    }

    private suspend fun upload(api: ApiService, open: () -> AsyncSource) {
        try {
            stagedFile.parent?.let { fileSystem.createDirectories(it) }
            open().use { dump -> fileSystem.sink(stagedFile).gzip().buffer().use { it.writeAll(dump) } }
            retryingUpload(log) { api.uploadBotguardDump(stagedFile, fileSystem) }
            settings.put(AppSettings.botguardDumpUploadedAt, now().toString())
            log.info("BotGuard dump uploaded")
        } finally {
            fileSystem.deleteStaged(stagedFile, log)
        }
    }
}
