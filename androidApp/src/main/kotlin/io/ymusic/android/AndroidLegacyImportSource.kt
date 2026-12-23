package io.ymusic.android

import android.content.Context
import android.content.pm.PackageManager
import android.database.Cursor
import android.net.Uri
import android.os.Build
import io.ymusic.mediastore.model.MediaStoreBucket
import io.ymusic.mediastore.model.MediaStoreItem
import io.ymusic.ui.LegacyAppState
import io.ymusic.ui.LegacyFile
import io.ymusic.ui.LegacyFileMatcher
import io.ymusic.ui.LegacyImportSource
import io.ymusic.ui.LegacyInfo
import io.ymusic.ui.LegacyPlayedFile
import io.ymusic.ui.LegacyPlaylist
import io.ymusic.ui.LegacyQueue
import io.ymusic.ui.LegacyQueueItem
import io.ymusic.ui.LegacyWatchedVideo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * YMusic V3's data over its export provider (`<applicationId>.export`; the tables are in the module README). YMusic V3
 * itself checks who asks, by package and signing certificate.
 */
internal class AndroidLegacyImportSource(private val context: Context) : LegacyImportSource {
    private val packages = buildList {
        add("com.kapp.youtube.final")
        add("com.kapp.youtube.cast.support.final")
        if (BuildConfig.DEBUG) add("com.kapp.youtube.dev")
    }

    override fun state(): LegacyAppState = when {
        exportAuthority() != null -> LegacyAppState.Ready
        packages.any(::isInstalled) -> LegacyAppState.Outdated
        else -> LegacyAppState.Missing
    }

    override suspend fun info(): LegacyInfo = query("info") { row ->
        LegacyInfo(
            storageGranted = row.long("storage_granted") != 0L,
            watchedVideos = row.count("yt_history"),
            playedFiles = row.count("local_history"),
            playlists = row.count("playlists"),
            queues = row.count("queues"),
            searches = row.count("search_history"),
            sponsorBlockExceptions = row.count("sponsorblock_whitelist"),
            settings = row.count("settings"),
        )
    }.firstOrNull() ?: error("YMusic V3 answered no info row")

    override suspend fun watchedVideos(): List<LegacyWatchedVideo> = query("yt_history") { row ->
        LegacyWatchedVideo(
            videoId = row.text("video_id") ?: return@query null,
            watchTimeMs = row.long("watch_time_ms") ?: return@query null,
            lastPlayedAt = row.long("last_played_at") ?: 0L,
            title = row.text("title"),
            channelTitle = row.text("channel_title"),
            durationMs = row.long("duration_ms"),
        )
    }

    override suspend fun playedFiles(): List<LegacyPlayedFile> = query("local_history") { row ->
        LegacyPlayedFile(row.file(), row.long("watch_time_ms") ?: return@query null, row.long("last_played_at") ?: 0L)
    }

    override suspend fun playlists(): List<LegacyPlaylist> {
        val files = query("playlist_items") { row -> (row.long("playlist_id") ?: return@query null) to row.file() }
            .groupBy({ it.first }, { it.second })
        return query("playlists") { row ->
            LegacyPlaylist(
                name = row.text("name") ?: return@query null,
                createdAt = row.long("created_at") ?: 0L,
                files = files[row.long("playlist_id")].orEmpty(),
            )
        }
    }

    override suspend fun queues(): List<LegacyQueue> {
        val items = query("queue_items") { row ->
            val item = LegacyQueueItem(youtube = row.text("type") == "yt", file = row.file(), live = row.long("live") == 1L)
            (row.text("queue_id") ?: return@query null) to item
        }.groupBy({ it.first }, { it.second })
        return query("queues") { row ->
            val id = row.text("queue_id") ?: return@query null
            LegacyQueue(
                id = id,
                index = row.long("queue_index")?.toInt() ?: 0,
                positionMs = row.long("position_ms") ?: 0L,
                durationMs = row.long("duration_ms") ?: 0L,
                updatedAt = row.long("updated_at") ?: 0L,
                items = items[id].orEmpty(),
            )
        }
    }

    override suspend fun searches(): List<String> = query("search_history") { it.text("query") }

    override suspend fun sponsorBlockExceptions(): List<String> = query("sponsorblock_whitelist") { it.text("video_id") }

    override suspend fun musicFolders(): List<String> =
        query("folders") { row -> row.text("path")?.takeIf { row.text("kind") in listOf("download", "included") } }

    override suspend fun settings(): Map<String, String> =
        query("settings") { row -> (row.text("key") ?: return@query null) to (row.text("value") ?: return@query null) }.toMap()

    override suspend fun matcher(items: List<MediaStoreItem>, buckets: List<MediaStoreBucket>): LegacyFileMatcher =
        withContext(Dispatchers.Default) { Matcher(items, buckets) }

    private fun exportAuthority(): String? = packages.map { it to "$it.export" }.firstOrNull { (packageName, authority) ->
        context.packageManager.resolveContentProvider(authority, 0)?.packageName == packageName
    }?.second

    private fun isInstalled(packageName: String): Boolean = try {
        context.packageManager.getApplicationInfo(packageName, 0).enabled
    } catch (e: PackageManager.NameNotFoundException) {
        false
    }

    /** Every row of [table] that [read] takes. */
    private suspend fun <T : Any> query(table: String, read: (Cursor) -> T?): List<T> = withContext(Dispatchers.IO) {
        val authority = exportAuthority() ?: error("YMusic V3 has no export provider")
        val cursor = context.contentResolver.query(Uri.parse("content://$authority/$table"), null, null, null, null)
            ?: error("YMusic V3 answered no cursor for $table")
        cursor.use {
            buildList { while (it.moveToNext()) read(it)?.let(::add) }
        }
    }

    private inner class Matcher(items: List<MediaStoreItem>, buckets: List<MediaStoreBucket>) : LegacyFileMatcher {
        private val index = LibraryFileIndex(context, items)
        private val libraryFolders = buckets.mapNotNull { documentIdOf(context, Uri.parse(it.uri.toString())) }

        override fun find(file: LegacyFile): MediaStoreItem? {
            index.byDocumentId(file.path?.let(::documentIdOfPath))?.let { return it }
            return index.bySizeAndDuration(file.size ?: return null, file.durationMs ?: return null)
        }

        override fun missingFolders(folders: Collection<String>): List<String> {
            val missing = folders.mapNotNull { folder ->
                val path = folder.trimEnd('/')
                documentIdOfPath("$path/")?.trimEnd('/')?.takeIf(::pickable)?.let { it to path }
            }.distinctBy { it.first.lowercase() }
                .filter { (id) -> libraryFolders.none { holds(it, id) } }
            return missing.filter { (id) -> missing.none { (other) -> other != id && holds(other, id) } }
                .map { it.second }
                .sorted()
        }

        /** Android 11's folder picker refuses a storage's root and its Download and Android/data folders. */
        private fun pickable(documentId: String): Boolean {
            if (Build.VERSION.SDK_INT < 30) return true
            val folder = documentId.substringAfter(':').lowercase()
            return folder.isNotEmpty() && folder != "download" && !"$folder/".startsWith("android/data/") && !"$folder/".startsWith("android/obb/")
        }

        private fun holds(folder: String, documentId: String): Boolean {
            val prefix = if (folder.endsWith(':')) folder else "$folder/"
            return documentId.equals(folder, ignoreCase = true) || documentId.startsWith(prefix, ignoreCase = true)
        }
    }
}

private fun Cursor.text(column: String): String? =
    getColumnIndex(column).takeIf { it >= 0 && !isNull(it) }?.let(::getString)?.trim()?.ifEmpty { null }

private fun Cursor.long(column: String): Long? = getColumnIndex(column).takeIf { it >= 0 && !isNull(it) }?.let(::getLong)

private fun Cursor.count(table: String): Int = (long(table) ?: 0L).coerceIn(0, Int.MAX_VALUE.toLong()).toInt()

private fun Cursor.file() = LegacyFile(
    path = text("path"),
    size = long("size"),
    durationMs = long("duration_ms"),
    title = text("title"),
    artist = text("artist"),
    album = text("album"),
    videoId = text("video_id"),
)
