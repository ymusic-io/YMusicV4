package io.ymusic.ui.sponsorblock

import io.ymusic.player.SkipSegment
import io.ymusic.settings.AppSettings
import io.ymusic.settings.flow
import io.ymusic.ui.AppGraph
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/**
 * Watches the current queue item and arms [io.ymusic.player.Player.setSkipSegments] from
 * [AppGraph.sponsorBlock], keyed by [io.ymusic.player.PlayableItem.videoId] so downloaded files skip too.
 * Reloads when the enable setting or per-video whitelist changes. A track that is a ymix room's play
 * ([AppGraph.ymixPlayVideoId]) is left alone: [io.ymusic.ui.YmixLive] arms the room's own intro/outro skips on it.
 */
class SponsorBlockCoordinator(
    private val graph: AppGraph,
    scope: CoroutineScope,
) {
    private val log = graph.logger?.fork("sponsor-block")

    init {
        scope.launch {
            var fetchJob: Job? = null
            combine(
                graph.localPlayer.queue.map { it.currentItem }.distinctUntilChanged(),
                graph.sponsorBlock.changes,
                graph.settings.flow(AppSettings.sponsorBlockEnabled),
                graph.ymixPlayVideoId,
            ) { item, _, _, roomVideoId -> item to roomVideoId }
                .collect { (item, roomVideoId) ->
                    fetchJob?.cancel()
                    if (item != null && item.videoId == roomVideoId) return@collect
                    if (item == null) {
                        graph.localPlayer.clearSkipSegments()
                        return@collect
                    }
                    fetchJob = launch {
                        val segments = try {
                            item.videoId?.let { graph.sponsorBlock.load(it).segments }.orEmpty()
                        } catch (c: CancellationException) {
                            throw c
                        } catch (e: Exception) {
                            log?.log(Logger.Level.WARN, "getSkipSegments failed", e)
                            emptyList()
                        }
                        // Read at the source: the room's play may have been armed since this load began.
                        val roomVideoId = graph.ymix.value?.localLive?.livePlay?.value?.videoId
                        if (graph.localPlayer.queue.value.currentItem == item && item.videoId != roomVideoId) {
                            graph.localPlayer.setSkipSegments(item, segments.toPlayerSkipSegments())
                        }
                    }
                }
        }
    }
}

internal fun List<SponsorBlockSegment>.toPlayerSkipSegments(): List<SkipSegment> =
    mapNotNull { seg ->
        val lengthMs = ((seg.endTime - seg.startTime) * 1_000.0).toLong()
        if (lengthMs < 1_000L) {
            null
        } else {
            SkipSegment(
                startMs = (seg.startTime * 1_000.0).toLong(),
                lengthMs = lengthMs,
            )
        }
    }
