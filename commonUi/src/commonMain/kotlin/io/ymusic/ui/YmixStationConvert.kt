package io.ymusic.ui

import io.ymusic.dynamicengine.DynamicEngineManager
import io.ymusic.dynamicengine.yt.YtFeedItem
import io.ymusic.dynamicengine.yt.YtFeedPage
import io.ymusic.dynamicengine.yt.YtSection
import io.ymusic.dynamicengine.yt.YtThumb
import io.ymusic.dynamicengine.yt.extractVideoMeta
import io.ymusic.mediastore.model.MediaStoreItem
import io.ymusic.player.PlayableItem
import io.ymusic.player.QueueState
import io.ymusic.ymix.YmixStationVideos
import io.ymusic.ymix.YmixStations
import io.ymusic.ymix.YmixTrack
import io.ymusic.ymix.YmixVideoClaim
import kmpcommon.log.Logger
import kotlinx.coroutines.CoroutineScope

/**
 * The ids of [stationId]'s videos in station order, the videos it skips left out: what saving a station hands to the
 * queue's Save as YouTube playlist ([YtPlaylistActions.saveAsPlaylist]).
 */
internal suspend fun stationVideoIds(stations: YmixStations, stationId: String): List<String> =
    stations.videos(stationId).videos.map { it.videoId }

/**
 * A station's [videos] (from [YmixStations.videos]) as the pager a playlist download page lists
 * ([PlaylistDownloadSession]): one page holding all of them, with no continuation, so the page has no Load more.
 */
internal fun stationDownloadPager(videos: YmixStationVideos, scope: CoroutineScope): Pager {
    val page = YtFeedPage(listOf(YtSection(items = videos.videos.map { it.toFeedItem() })))
    return Pager(scope) { page }.also { it.refresh() }
}

private fun YmixTrack.toFeedItem() = YtFeedItem(
    kind = YtFeedItem.KIND_VIDEO,
    id = videoId,
    title = title,
    subtitleLine1 = channel,
    channelTitle = channel,
    thumbs = listOf(YtThumb(ymixThumbnailUrl(videoId))),
    duration = clockLabel(durationMs),
    durationMs = durationMs,
)

/** Where a new station's videos came from: a playlist by its [name], or the Now Playing queue. */
internal sealed interface StationOrigin {
    class Playlist(val name: String) : StationOrigin

    data object Queue : StationOrigin
}

/**
 * What a station is made from: the first [StationEditor.MAX_VIDEOS] [videos], and what was left out: [live] streams,
 * [notYouTube] songs that are files on the device, and [pastLimit] videos past the station's limit.
 */
internal data class StationVideos(val videos: List<YmixVideoClaim>, val live: Int = 0, val notYouTube: Int = 0, val pastLimit: Int = 0)

/**
 * A new station's start: its [title] (empty for the queue), where its videos came from ([origin]), and the videos. From a
 * YouTube playlist, [read] counts the playlist's videos read so far and [rest] reads its next page.
 */
internal class StationDraft(
    val title: String,
    val origin: StationOrigin,
    val videos: StationVideos,
    val read: Int? = null,
    val rest: PlaylistRest? = null,
) {
    /** This draft with [page] read after it. */
    operator fun plus(page: PlaylistPage) = StationDraft(
        title,
        origin,
        StationVideos(
            videos.videos + page.videos.videos,
            videos.live + page.videos.live,
            videos.notYouTube + page.videos.notYouTube,
            videos.pastLimit + page.videos.pastLimit,
        ),
        (read ?: 0) + page.read,
        page.rest,
    )
}

/** The rest of the YouTube playlist a new station was made from: [next] reads its next page, past the [held] videos. */
internal class PlaylistRest(val next: suspend (held: Set<String>, room: Int) -> PlaylistPage)

/** A playlist page read for a new station: the [videos] it adds, the playlist videos it held ([read]), and the [rest]. */
internal class PlaylistPage(val videos: StationVideos, val read: Int, val rest: PlaylistRest?)

/** One song of a playlist or the queue: its YouTube [videoId] (null for a file on the device), and what is known of it. */
private class StationCandidate(val videoId: String?, val title: String, val channel: String, val durationMs: Long, val live: Boolean)

/**
 * [candidates] as a station's videos: in order, each once and none of the [held] ones, as many as there is [room] for. A
 * song with no title or length is read from YouTube, and left out when YouTube has no such video or it turns out live.
 */
private suspend fun stationVideos(
    candidates: List<StationCandidate>,
    engines: DynamicEngineManager,
    log: Logger?,
    held: Set<String> = emptySet(),
    room: Int = StationEditor.MAX_VIDEOS,
): StationVideos {
    val seen = HashSet(held)
    val claims = ArrayList<YmixVideoClaim>()
    var live = 0
    var notYouTube = 0
    var pastLimit = 0
    for (candidate in candidates) {
        val videoId = candidate.videoId
        when {
            videoId == null -> notYouTube++
            candidate.live -> live++
            !seen.add(videoId) -> {}
            claims.size >= room -> pastLimit++
            candidate.durationMs > 0 && candidate.title.isNotEmpty() ->
                claims += YmixVideoClaim(videoId, candidate.title, candidate.channel, candidate.durationMs, live = false)
            else -> {
                val meta = engines.extractVideoMeta(videoId, log)
                when {
                    meta.live -> live++
                    meta.notFound || meta.durationMs <= 0 -> {}
                    else -> claims += YmixVideoClaim(videoId, meta.title.ifEmpty { candidate.title }, meta.channel.ifEmpty { candidate.channel }, meta.durationMs, live = false)
                }
            }
        }
    }
    return StationVideos(claims, live, notYouTube, pastLimit)
}

/** The Now Playing [queue] made into a station: no title, the songs with a YouTube video. */
internal suspend fun queueStationDraft(queue: QueueState, engines: DynamicEngineManager, log: Logger?): StationDraft {
    val candidates = queue.items.map { item ->
        when (item) {
            is PlayableItem.YtMedia -> StationCandidate(item.videoId, item.title.orEmpty(), item.artist.orEmpty(), item.durationMs ?: 0, item.live)
            is PlayableItem.LocalMedia -> StationCandidate(item.videoId, item.title.orEmpty(), item.artist.orEmpty(), item.durationMs ?: 0, live = false)
        }
    }
    return StationDraft("", StationOrigin.Queue, stationVideos(candidates, engines, log))
}

/**
 * A YouTube playlist page made into a station, titled [name]: the videos it shows ([first]); the pages after
 * [continuation] are read with [fetch] one at a time, when the creator asks for more.
 */
internal suspend fun youtubeStationDraft(
    name: String,
    first: List<YtFeedItem>,
    continuation: String?,
    fetch: suspend (continuation: String) -> YtFeedPage,
    engines: DynamicEngineManager,
    log: Logger?,
): StationDraft {
    val videos = first.filter { it.kind == YtFeedItem.KIND_VIDEO }
    return StationDraft(
        name,
        StationOrigin.Playlist(name),
        stationVideos(videos.map { it.candidate() }, engines, log),
        read = videos.size,
        rest = playlistRest(continuation, fetch, engines, log),
    )
}

private fun playlistRest(continuation: String?, fetch: suspend (continuation: String) -> YtFeedPage, engines: DynamicEngineManager, log: Logger?): PlaylistRest? =
    continuation?.let { token ->
        PlaylistRest { held, room ->
            val page = fetch(token)
            val videos = page.sections.flatMap { it.items }.filter { it.kind == YtFeedItem.KIND_VIDEO }
            PlaylistPage(
                stationVideos(videos.map { it.candidate() }, engines, log, held, room),
                videos.size,
                playlistRest(page.continuation?.takeIf { it != token }, fetch, engines, log),
            )
        }
    }

private fun YtFeedItem.candidate() = StationCandidate(id, title, channelTitle ?: subtitleLine1.orEmpty(), durationMs ?: 0, live)

/** A Library playlist ([songs], in its order) made into a station, titled [name]: the songs downloaded from YouTube. */
internal suspend fun libraryStationDraft(name: String, songs: List<MediaStoreItem>, engines: DynamicEngineManager, log: Logger?): StationDraft {
    val candidates = songs.map { StationCandidate(it.youtubeVid, it.title, it.artist.orEmpty(), it.durationMs ?: 0, live = false) }
    return StationDraft(name, StationOrigin.Playlist(name), stationVideos(candidates, engines, log))
}
