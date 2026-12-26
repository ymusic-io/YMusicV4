package io.ymusic.ui

import io.ymusic.dynamicengine.yt.YtFeedItem
import io.ymusic.dynamicengine.yt.removeFromWatchHistory
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.yt_history_removed_video
import io.ymusic.ui.strings.getString
import kotlinx.coroutines.CancellationException
import projectcommon.error.errorCode
import projectcommon.log.captureUnlessEnvironmental

/**
 * Takes [video], with every view of it, out of the account's watch history, then off each of the [openFeeds] that
 * lists it there. Returns the message for the user.
 */
internal suspend fun AppGraph.removeFromWatchHistory(video: YtFeedItem, openFeeds: () -> List<FeedSession>): String {
    val log = logger?.fork("watch-history", mapOf("videoId" to video.id))
    return try {
        engines.removeFromWatchHistory(checkNotNull(video.historyRemoveToken), log)
        openFeeds().forEach { feed -> feed.pager.removeItems { it.id == video.id && it.historyRemoveToken != null } }
        getString(Res.string.yt_history_removed_video, video.title)
    } catch (error: CancellationException) {
        throw error
    } catch (error: Throwable) {
        log?.captureUnlessEnvironmental(error, "remove from watch history failed")
        errorText(error.errorCode() ?: "E20173").load()
    }
}
