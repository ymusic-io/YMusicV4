package io.ymusic.ui

import io.ymusic.mediastore.BetterMediaStore
import io.ymusic.mediastore.model.MediaStoreBucket
import io.ymusic.mediastore.model.MediaStoreItem
import io.ymusic.mediastore.model.PlaylistSnapshot
import io.ymusic.player.PlayableItem
import io.ymusic.settings.AppSettings
import io.ymusic.settings.SettingsStore
import io.ymusic.settings.flow
import io.ymusic.settings.put
import io.ymusic.ui.playhistory.PlayAgainSession
import io.ymusic.ui.playhistory.PlayHistoryStore
import io.ymusic.ui.playhistory.VideoCard
import io.ymusic.ui.playhistory.WatchRecord
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.legacy_import_done
import io.ymusic.ui.sponsorblock.SponsorBlockService
import io.ymusic.ui.strings.getString
import kmpcommon.WorkerThread
import kmpcommon.log.Logger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import projectcommon.error.TechnicalException
import projectcommon.error.codedError
import projectcommon.error.runSuspendCatching
import kotlin.math.abs
import kotlin.time.Clock

/** Whether YMusic V3 is on this device, and new enough to hand over its data. */
enum class LegacyAppState { Missing, Outdated, Ready }

/** What YMusic V3 has to import, as row counts; [storageGranted] false leaves its local files out of every table. */
data class LegacyInfo(
    val storageGranted: Boolean,
    val watchedVideos: Int,
    val playedFiles: Int,
    val playlists: Int,
    val queues: Int,
    val searches: Int,
    val sponsorBlockExceptions: Int,
    val settings: Int,
)

/** A media file as YMusic V3 knows it; [size] is null once the file is gone. */
data class LegacyFile(
    val path: String?,
    val size: Long?,
    val durationMs: Long?,
    val title: String?,
    val artist: String?,
    val album: String?,
    val videoId: String?,
)

data class LegacyWatchedVideo(
    val videoId: String,
    val watchTimeMs: Long,
    val lastPlayedAt: Long,
    val title: String?,
    val channelTitle: String?,
    val durationMs: Long?,
)

data class LegacyPlayedFile(val file: LegacyFile, val watchTimeMs: Long, val lastPlayedAt: Long)

data class LegacyPlaylist(val name: String, val createdAt: Long, val files: List<LegacyFile>)

data class LegacyQueue(
    val id: String,
    val index: Int,
    val positionMs: Long,
    val durationMs: Long,
    val updatedAt: Long,
    val items: List<LegacyQueueItem>,
)

data class LegacyQueueItem(val youtube: Boolean, val file: LegacyFile, val live: Boolean)

/** The Library as YMusic V3's paths see it. */
interface LegacyFileMatcher {
    fun find(file: LegacyFile): MediaStoreItem?

    /** The outermost of [folders] that are in no Library folder and that the system's picker can add. */
    fun missingFolders(folders: Collection<String>): List<String>
}

/** YMusic V3's data, read from the installed app. Another app answers these reads: every value is unverified. */
interface LegacyImportSource {
    @WorkerThread
    fun state(): LegacyAppState

    suspend fun info(): LegacyInfo

    suspend fun watchedVideos(): List<LegacyWatchedVideo>

    suspend fun playedFiles(): List<LegacyPlayedFile>

    suspend fun playlists(): List<LegacyPlaylist>

    suspend fun queues(): List<LegacyQueue>

    /** Newest first. */
    suspend fun searches(): List<String>

    suspend fun sponsorBlockExceptions(): List<String>

    /** The folders YMusic V3 downloads to and reads music from. */
    suspend fun musicFolders(): List<String>

    /** The settings the user set there, by their name in the export. */
    suspend fun settings(): Map<String, String>

    suspend fun matcher(items: List<MediaStoreItem>, buckets: List<MediaStoreBucket>): LegacyFileMatcher
}

internal enum class LegacyCategory(val localFiles: Boolean = false) {
    History(localFiles = true),
    Playlists(localFiles = true),
    Queues(localFiles = true),
    Searches,
    SponsorBlock,
    Settings,
    ;

    fun count(info: LegacyInfo): Int = when (this) {
        History -> info.watchedVideos + info.playedFiles
        Playlists -> info.playlists
        Queues -> info.queues
        Searches -> info.searches
        SponsorBlock -> info.sponsorBlockExceptions
        Settings -> info.settings
    }
}

/** Merges YMusic V3's data into this app's. Every step can run again: it adds what is missing and doubles nothing. */
internal class LegacyImporter(
    private val source: LegacyImportSource,
    private val mediaStore: BetterMediaStore?,
    private val history: PlayHistoryStore?,
    private val sponsorBlock: SponsorBlockService,
    private val settings: SettingsStore,
) {
    fun available(info: LegacyInfo): List<LegacyCategory> = LegacyCategory.entries.filter {
        it.count(info) > 0 && when (it) {
            LegacyCategory.History, LegacyCategory.Queues -> history != null
            LegacyCategory.Playlists -> mediaStore != null
            else -> true
        }
    }

    /** Imports each of [categories] even when another fails, then throws the first failure. */
    suspend fun import(categories: Set<LegacyCategory>) = withContext(Dispatchers.Default) {
        val library = if (categories.any { it.localFiles }) mediaStore?.allItems().orEmpty() else emptyList()
        val matcher = source.matcher(library, emptyList())
        var failure: Throwable? = null
        for (category in LegacyCategory.entries.filter { it in categories }) {
            runSuspendCatching {
                when (category) {
                    LegacyCategory.History -> importHistory(matcher)
                    LegacyCategory.Playlists -> importPlaylists(matcher, library)
                    LegacyCategory.Queues -> importQueues(matcher)
                    LegacyCategory.Searches -> importSearches()
                    LegacyCategory.SponsorBlock -> importSponsorBlock()
                    LegacyCategory.Settings -> importSettings()
                }
            }.onFailure { error -> failure?.addSuppressed(error) ?: run { failure = error } }
        }
        failure?.let { throw it }
    }

    /** The folders holding YMusic V3's music that this Library doesn't have. */
    suspend fun missingFolders(): List<String> = withContext(Dispatchers.Default) {
        val store = mediaStore ?: return@withContext emptyList()
        val matcher = source.matcher(store.allItems(), store.allBuckets())
        val played = source.playedFiles().map { it.file }
        val listed = source.playlists().flatMap { it.files }
        val unmatched = (played + listed).filter { it.size != null && matcher.find(it) == null }
        matcher.missingFolders(source.musicFolders() + unmatched.mapNotNull { it.path?.substringBeforeLast('/', "")?.ifEmpty { null } })
    }

    private suspend fun importHistory(matcher: LegacyFileMatcher) {
        val history = history ?: return
        val now = Clock.System.now().toEpochMilliseconds()
        val videos = source.watchedVideos().filter { it.watchTimeMs > 0 && isVideoId(it.videoId) }
        val files = source.playedFiles().filter { it.watchTimeMs > 0 }.mapNotNull { played ->
            matcher.code(played.file)?.let { WatchRecord(it, played.watchTimeMs, played.lastPlayedAt.coerceIn(0, now)) }
        }
        history.merge(
            local = files,
            youtube = videos.map { WatchRecord(it.videoId, it.watchTimeMs, it.lastPlayedAt.coerceIn(0, now)) },
            cards = videos.mapNotNull { video ->
                val title = video.title ?: return@mapNotNull null
                val durationMs = video.durationMs?.takeIf { it > 0 }
                VideoCard(video.videoId, title, video.channelTitle, durationMs?.let(::formatMillis), durationMs)
            },
        )
    }

    private suspend fun importPlaylists(matcher: LegacyFileMatcher, library: List<MediaStoreItem>) {
        val store = mediaStore ?: return
        val now = Clock.System.now().toEpochMilliseconds()
        val playlists = source.playlists()
        val snapshots = playlists.mapNotNull { playlist ->
            val codes = playlist.files.mapNotNull { matcher.code(it) }.distinct()
            if (codes.isEmpty()) return@mapNotNull null
            val createdAt = playlist.createdAt.takeIf { it in 1..now } ?: now
            PlaylistSnapshot(playlist.name, createdAt, codes.map { PlaylistSnapshot.Item(it, createdAt) })
        }
        adoptMatchedCodes(store, playlists, matcher, library.mapTo(HashSet()) { it.playlistCode })
        store.restorePlaylists(snapshots, replaceAll = false)
    }

    /**
     * An earlier import added songs whose file wasn't in the Library yet under a derived code. Now that the file is there
     * with another code (its duration rounded the other way), that code takes the song's place in the playlist.
     */
    private suspend fun adoptMatchedCodes(
        store: BetterMediaStore,
        playlists: List<LegacyPlaylist>,
        matcher: LegacyFileMatcher,
        libraryCodes: Set<String>,
    ) {
        val matched = HashMap<String, String>()
        for (file in playlists.flatMap { it.files }) {
            val derived = derivedCode(file) ?: continue
            val code = matcher.find(file)?.playlistCode ?: continue
            if (derived != code && derived !in libraryCodes) matched[derived] = code
        }
        if (matched.isEmpty()) return
        for (playlist in store.playlists()) {
            val codes = store.playlistItems(playlist.id).map { it.code }
            val stale = codes.filter { it in matched }
            if (stale.isEmpty()) continue
            store.addCodesToPlaylist(playlist.id, stale.map { matched.getValue(it) }.distinct())
            store.reorderPlaylist(playlist.id, codes.map { matched[it] ?: it }.distinct() + stale)
            store.removeCodesFromPlaylist(playlist.id, stale)
        }
    }

    private suspend fun importQueues(matcher: LegacyFileMatcher) {
        val playAgain = history?.playAgain ?: return
        val now = Clock.System.now().toEpochMilliseconds()
        for (queue in source.queues()) {
            if (queue.id.startsWith(YMIX_QUEUE_PREFIX)) continue
            val resolved = queue.items.map { it.toPlayable(matcher) }
            val items = resolved.filterNotNull()
            if (items.isEmpty()) continue
            val index = resolved.take(queue.index.coerceAtLeast(0)).count { it != null }.coerceAtMost(items.lastIndex)
            val current = items[index]
            val currentKept = resolved.getOrNull(queue.index) != null
            val live = (current as? PlayableItem.YtMedia)?.live == true
            val stripStart = PlayAgainSession.stripStart(index, items.size)
            playAgain.import(
                PlayAgainSession(
                    queueId = queue.id,
                    title = current.displayTitle,
                    subtitle = current.displaySubtitle,
                    thumbnailUrl = current.displayThumbnailUrl,
                    queueIndex = index,
                    queueSize = items.size,
                    positionMs = if (currentKept && !live) queue.positionMs.coerceAtLeast(0L) else 0L,
                    durationMs = when {
                        live -> 0L
                        currentKept && queue.durationMs > 0 -> queue.durationMs
                        else -> current.durationMs ?: 0L
                    },
                    stripStart = stripStart,
                    stripThumbs = items.drop(stripStart).take(PlayAgainSession.STRIP_SIZE).map { it.displayThumbnailUrl },
                ),
                items,
                queue.updatedAt.coerceIn(0, now),
            )
        }
    }

    private fun LegacyQueueItem.toPlayable(matcher: LegacyFileMatcher): PlayableItem? {
        if (!youtube) matcher.find(file)?.let { return it.toLocalMedia() }
        val videoId = file.videoId?.takeIf(::isVideoId) ?: return null
        val durationMs = file.durationMs?.takeIf { it > 0 }
        return PlayableItem.YtMedia(
            videoId = videoId,
            title = file.title,
            artist = file.artist,
            thumbnailUrl = youtubeThumbUrl(videoId),
            duration = durationMs?.let(::formatMillis),
            durationMs = durationMs,
            live = live,
        )
    }

    private suspend fun importSearches() {
        val searches = source.searches().map { it.replace('\n', ' ').trim() }.filter { it.isNotEmpty() }
        val own = settings.string(SearchHistoryKey, "").value.split('\n').filter { it.isNotBlank() }
        settings.putString(SearchHistoryKey, (own + searches).distinct().take(HistoryLimit).joinToString("\n"))
    }

    private suspend fun importSponsorBlock() {
        source.sponsorBlockExceptions().filter(::isVideoId).forEach { sponsorBlock.addToWhitelist(it) }
    }

    /** The user's own choice here wins over the one there. */
    private suspend fun importSettings() {
        val values = source.settings()
        fun value(name: String, key: String): String? = values[name]?.takeIf { settings.string(key, UNSET).value == UNSET }
        when (val theme = value("theme", AppSettings.theme.key)) {
            "light", "dark", "amoled" -> settings.put(AppSettings.theme, theme)
            "system" -> settings.put(AppSettings.theme, "")
        }
        value("enable_pip", AppSettings.enablePip.key)?.let(::flag)?.let { settings.put(AppSettings.enablePip, it) }
        value("sponsor_block", AppSettings.sponsorBlockEnabled.key)?.let(::flag)?.let { settings.put(AppSettings.sponsorBlockEnabled, it) }
        value("audio_focus", AppSettings.audioFocus.key)
            ?.takeIf { it == AppSettings.AUDIO_FOCUS_APPS || it == AppSettings.AUDIO_FOCUS_CALLS }
            ?.let { settings.put(AppSettings.audioFocus, it) }
        value("max_cache_mb", AppSettings.playerCacheMaxMb.key)?.toIntOrNull()?.takeIf { it >= 0 }?.let { mb ->
            settings.put(AppSettings.playerCacheMaxMb, PlayerCacheSizesMb.minBy { abs(it.toLong() - mb) })
        }
    }

    private fun flag(value: String): Boolean? = when (value) {
        "1" -> true
        "0" -> false
        else -> null
    }

    private fun LegacyFileMatcher.code(file: LegacyFile): String? = find(file)?.playlistCode ?: derivedCode(file)

    /** What [MediaStoreItem.playlistCode] will be once [file] is scanned into the Library. */
    private fun derivedCode(file: LegacyFile): String? {
        file.videoId?.takeIf(::isVideoId)?.let { return it }
        val size = file.size?.takeIf { it > 0 } ?: return null
        val durationMs = file.durationMs?.takeIf { it > 0 } ?: return null
        return "@$size:${durationMs / 1000}"
    }

    private companion object {
        const val UNSET = "\u0000"
        val VideoId = Regex("[A-Za-z0-9_-]{11}")

        fun isVideoId(value: String): Boolean = VideoId.matches(value)
    }
}

/** What the import dialog shows. */
internal sealed interface LegacyImportStage {
    /** [prompted]: offered at app start, not opened from Settings. [error] is the last try's code. */
    data class Choose(
        val info: LegacyInfo,
        val categories: List<LegacyCategory>,
        val prompted: Boolean,
        val error: String? = null,
    ) : LegacyImportStage

    data object UpdateFirst : LegacyImportStage

    /** Imported; [paths] hold music the Library doesn't have. */
    data class AddFolders(val paths: List<String>) : LegacyImportStage
}

/**
 * "Import from YMusic V3": offered once at app start ([promptOnce]) until answered, and from Settings ([open]).
 * One per process ([AppGraph.legacyImport]), so an import outlives the screen it was started on.
 */
internal class LegacyImportController(private val graph: AppGraph, private val source: LegacyImportSource) {
    private val scope: CoroutineScope = graph.processScope
    private val log = graph.logger?.fork("legacy-import")
    private val importer by lazy { LegacyImporter(source, graph.mediaStore, graph.playHistory, graph.sponsorBlock, graph.settings) }
    private val mutableStage = MutableStateFlow<LegacyImportStage?>(null)
    private val mutableBusy = MutableStateFlow(false)
    private var prompted = false
    private var imported = emptySet<LegacyCategory>()

    val stage: StateFlow<LegacyImportStage?> = mutableStage.asStateFlow()

    /** Reading from YMusic V3, or importing. */
    val busy: StateFlow<Boolean> = mutableBusy.asStateFlow()

    suspend fun appState(): LegacyAppState = withContext(Dispatchers.IO) { source.state() }

    fun promptOnce() {
        if (prompted || graph.settings.flow(AppSettings.legacyImportAnswered).value) return
        prompted = true
        scope.launch {
            runSuspendCatching {
                if (appState() != LegacyAppState.Ready) return@launch
                val info = source.info()
                val categories = importer.available(info)
                if (categories.isEmpty()) return@launch
                mutableStage.update { it ?: LegacyImportStage.Choose(info, categories, prompted = true) }
            }.onFailure { log?.log(Logger.Level.WARN, "reading YMusic V3 for the prompt failed; the next start tries again", it) }
        }
    }

    fun open() = job {
        runSuspendCatching {
            mutableStage.value = when (appState()) {
                LegacyAppState.Missing -> null
                LegacyAppState.Outdated -> LegacyImportStage.UpdateFirst
                LegacyAppState.Ready -> source.info().let { LegacyImportStage.Choose(it, importer.available(it), prompted = false) }
            }
        }.onFailure { graph.scans.notify(errorText(report(it, "E50016", "reading what YMusic V3 has failed")).load()) }
    }

    fun import(categories: Set<LegacyCategory>) = job {
        val choose = mutableStage.value as? LegacyImportStage.Choose ?: return@job
        mutableStage.value = choose.copy(error = null)
        runSuspendCatching {
            importer.import(categories)
            imported = categories
            answered()
            val folders = if (graph.scanLibraryFolder == null) emptyList() else importer.missingFolders()
            mutableStage.value = if (folders.isEmpty()) null else LegacyImportStage.AddFolders(folders)
            graph.scans.notify(getString(Res.string.legacy_import_done))
        }.onFailure { mutableStage.value = choose.copy(error = report(it, "E50015", "importing from YMusic V3 failed")) }
    }

    /** Picks and scans a folder, then imports again what names local files, for the songs the scan found. */
    fun addFolder() {
        val scan = graph.scanLibraryFolder ?: return
        graph.scans.start { onProgress ->
            val result = scan(onProgress)
            if (result != null) afterScan()
            result
        }
    }

    fun dismiss() {
        val dismissed = mutableStage.value
        mutableStage.value = null
        if (dismissed is LegacyImportStage.Choose) scope.launch { answered() }
    }

    private suspend fun afterScan() {
        runSuspendCatching {
            importer.import(imported.filterTo(mutableSetOf()) { it.localFiles })
            val folders = importer.missingFolders()
            mutableStage.update { stage ->
                if (stage is LegacyImportStage.AddFolders) LegacyImportStage.AddFolders(folders).takeIf { folders.isNotEmpty() } else stage
            }
        }.onFailure { graph.scans.notify(errorText(report(it, "E50017", "importing again after a folder scan failed")).load()) }
    }

    private suspend fun answered() = graph.settings.put(AppSettings.legacyImportAnswered, true)

    private fun job(block: suspend () -> Unit) {
        if (mutableBusy.value) return
        mutableBusy.value = true
        scope.launch {
            try {
                block()
            } finally {
                mutableBusy.value = false
            }
        }
    }

    private fun report(error: Throwable, code: String, what: String): String {
        val wrapped = TechnicalException(code, what, cause = error)
        log?.captureError(wrapped)
        return wrapped.codedError()?.code ?: code
    }
}
