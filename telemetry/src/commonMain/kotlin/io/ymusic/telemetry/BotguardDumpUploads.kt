package io.ymusic.telemetry

import io.ymusic.remoteconfig.ApiService
import io.ymusic.remoteconfig.BOTGUARD_DUMP_MAX_BYTES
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
import okio.FileSystem
import okio.Path
import okio.buffer
import okio.gzip
import okio.use

/**
 * Sends the BotGuard session behind a rejected PO token to the config service
 * ([ApiService.uploadBotguardDump]): at most one a day, only while anonymous reports are on and the service
 * takes this device's dumps. Best effort: a dump that does not go is a log line, never a crash record.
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
    private val running = Mutex()

    /** Returns at once. [open] is called right after, on [Dispatchers.IO]: the engine's cache may trim the dump later. */
    fun offer(open: () -> AsyncSource) {
        if (api == null || !running.tryLock()) return
        scope.launch(Dispatchers.IO) {
            try {
                if (isWanted()) upload(api, open)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                log.log(Logger.Level.WARN, "BotGuard dump not uploaded", e)
            } finally {
                running.unlock()
            }
        }
    }

    private suspend fun isWanted(): Boolean {
        if (!settings.flow(AppSettings.crashReports).value) return false
        if (!remoteConfig.awaitLoaded().features.acceptBotguardLogs) return false
        val uploadedAt = settings.flow(AppSettings.botguardDumpUploadedAt).value.toLongOrNull() ?: return true
        return now() - uploadedAt !in 0 until UPLOAD_INTERVAL_MS
    }

    private suspend fun upload(api: ApiService, open: () -> AsyncSource) {
        try {
            stagedFile.parent?.let { fileSystem.createDirectories(it) }
            open().use { dump -> fileSystem.sink(stagedFile).gzip().buffer().use { it.writeAll(dump) } }
            val size = fileSystem.metadata(stagedFile).size ?: 0L
            if (size > BOTGUARD_DUMP_MAX_BYTES) {
                log.log(Logger.Level.WARN, "BotGuard dump not uploaded: $size bytes gzipped")
                return
            }
            retryingUpload(log) { api.uploadBotguardDump(stagedFile, fileSystem) }
            settings.put(AppSettings.botguardDumpUploadedAt, now().toString())
            log.info("BotGuard dump uploaded: $size bytes gzipped")
        } finally {
            fileSystem.deleteStaged(stagedFile, log)
        }
    }

    private companion object {
        const val UPLOAD_INTERVAL_MS = 24 * 60 * 60 * 1000L
    }
}
