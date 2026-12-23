package io.ymusic.android

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import io.ymusic.mediastore.model.MediaStoreItem
import kotlin.math.abs

/**
 * Finds the Library item of a file another app names. The scanner keyed the items by SAF document uri (a file uri on
 * devices without the system's folder picker), so a file is looked up by its document id, then by the same size and a
 * duration within [DURATION_TOLERANCE_MS], since Android's extractor and ffmpeg can round durations differently.
 */
internal class LibraryFileIndex(context: Context, library: List<MediaStoreItem>) {
    private val byDocumentId = HashMap<String, MediaStoreItem>()
    private val bySize = library.groupBy { it.fileSize }

    init {
        for (item in library) {
            documentIdOf(context, Uri.parse(item.uri.toString()))?.let { byDocumentId.putIfAbsent(it.lowercase(), item) }
        }
    }

    fun byDocumentId(documentId: String?): MediaStoreItem? = documentId?.let { byDocumentId[it.lowercase()] }

    fun bySizeAndDuration(size: Long, durationMs: Long): MediaStoreItem? = bySize[size]?.firstOrNull { candidate ->
        candidate.durationMs?.let { abs(it - durationMs) <= DURATION_TOLERANCE_MS } == true
    }

    private companion object {
        const val DURATION_TOLERANCE_MS = 2_000L
    }
}

/** The external-storage document id of a Library [uri]: a SAF document or tree, or a file. */
internal fun documentIdOf(context: Context, uri: Uri): String? = when {
    uri.scheme == ContentResolver.SCHEME_FILE -> uri.path?.let(::documentIdOfPath)
    DocumentsContract.isDocumentUri(context, uri) -> DocumentsContract.getDocumentId(uri)
    DocumentsContract.isTreeUri(uri) -> DocumentsContract.getTreeDocumentId(uri)
    else -> null
}

/** `/storage/emulated/0/Music/a.mp3` → `primary:Music/a.mp3`; `/storage/1A2B-3C4D/x.mp3` → `1A2B-3C4D:x.mp3`. */
internal fun documentIdOfPath(path: String): String? {
    val primary = "/storage/emulated/0/"
    if (path.startsWith(primary)) return "primary:" + path.removePrefix(primary)
    val rest = path.removePrefix("/storage/").takeIf { it != path } ?: return null
    val slash = rest.indexOf('/')
    if (slash <= 0) return null
    return rest.substring(0, slash) + ":" + rest.substring(slash + 1)
}
