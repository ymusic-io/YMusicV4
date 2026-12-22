package io.ymusic.ios

import io.ymusic.imageloader.ImageLoader
import io.ymusic.player.Player
import io.ymusic.player.isPlaying
import io.ymusic.ui.PlayerTransport
import kmpcommon.log.Logger
import kmpcommon.log.debug
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch
import platform.Foundation.NSDate
import platform.Foundation.NSNumber
import platform.Foundation.timeIntervalSince1970
import platform.MediaPlayer.MPChangePlaybackPositionCommandEvent
import platform.MediaPlayer.MPMediaItemArtwork
import platform.MediaPlayer.MPMediaItemPropertyArtist
import platform.MediaPlayer.MPMediaItemPropertyArtwork
import platform.MediaPlayer.MPMediaItemPropertyPlaybackDuration
import platform.MediaPlayer.MPMediaItemPropertyTitle
import platform.MediaPlayer.MPNowPlayingInfoCenter
import platform.MediaPlayer.MPNowPlayingInfoPropertyElapsedPlaybackTime
import platform.MediaPlayer.MPNowPlayingInfoPropertyPlaybackRate
import platform.MediaPlayer.MPNowPlayingPlaybackStatePaused
import platform.MediaPlayer.MPNowPlayingPlaybackStatePlaying
import platform.MediaPlayer.MPNowPlayingPlaybackStateStopped
import platform.MediaPlayer.MPRemoteCommand
import platform.MediaPlayer.MPRemoteCommandCenter
import platform.MediaPlayer.MPRemoteCommandEvent
import platform.MediaPlayer.MPRemoteCommandHandlerStatusCommandFailed
import platform.MediaPlayer.MPRemoteCommandHandlerStatusSuccess
import platform.UIKit.UIImage
import kotlin.math.abs

/**
 * iOS counterpart of Android MediaSession / desktop [io.ymusic.desktop.media.connectMediaSession]:
 * lock screen, Control Center, headset buttons. Does not touch AVAudioSession — that stays
 * `.playback` so background audio keeps running. Skip and seek go through [transport]; they are disabled
 * while [liveLocked], and one that arrives anyway is refused.
 */
@OptIn(ExperimentalForeignApi::class)
fun connectIosMediaSession(
    player: Player,
    transport: PlayerTransport,
    scope: CoroutineScope,
    liveLocked: StateFlow<Boolean>,
    logger: Logger? = null,
    imageLoader: ImageLoader? = null,
) {
    val commands = MPRemoteCommandCenter.sharedCommandCenter()
    commands.playCommand.setEnabled(true)
    commands.pauseCommand.setEnabled(true)
    commands.togglePlayPauseCommand.setEnabled(true)
    val transportCommands = listOf(
        commands.nextTrackCommand,
        commands.previousTrackCommand,
        commands.changePlaybackPositionCommand,
    )
    scope.launch(start = CoroutineStart.UNDISPATCHED) {
        liveLocked.collect { locked -> transportCommands.forEach { it.setEnabled(!locked) } }
    }
    fun MPRemoteCommand.addTransportHandler(action: (MPRemoteCommandEvent?) -> Unit) {
        addTargetWithHandler { event ->
            if (liveLocked.value) {
                MPRemoteCommandHandlerStatusCommandFailed
            } else {
                action(event)
                MPRemoteCommandHandlerStatusSuccess
            }
        }
    }
    commands.playCommand.addTargetWithHandler { _ ->
        scope.launch { player.play() }
        MPRemoteCommandHandlerStatusSuccess
    }
    commands.pauseCommand.addTargetWithHandler { _ ->
        scope.launch { player.pause() }
        MPRemoteCommandHandlerStatusSuccess
    }
    commands.togglePlayPauseCommand.addTargetWithHandler { _ ->
        scope.launch { player.togglePlay() }
        MPRemoteCommandHandlerStatusSuccess
    }
    commands.nextTrackCommand.addTransportHandler { _ ->
        scope.launch { transport.skipNext() }
    }
    commands.previousTrackCommand.addTransportHandler { _ ->
        scope.launch { transport.skipPrev() }
    }
    commands.changePlaybackPositionCommand.addTransportHandler { event ->
        val seconds = (event as? MPChangePlaybackPositionCommandEvent)?.positionTime ?: 0.0
        scope.launch { transport.seekTo((seconds * 1000.0).toLong()) }
    }
    logger?.log(Logger.Level.INFO, "MPRemoteCommandCenter hooked")

    scope.launch {
        var last: NowPlayingSnap? = null
        var lastAtMs = 0L
        var artUrl: String? = null
        var art: MPMediaItemArtwork? = null
        val engineSpeed = combine(player.config, player.rateLocked) { config, locked -> if (locked) 1f else config.speed }
        combine(player.status, player.queue, player.progress, engineSpeed) { status, queue, progress, speed ->
            NowPlayingSnap(
                title = queue.currentItem?.displayTitle,
                artist = queue.currentItem?.displaySubtitle,
                artworkUrl = queue.currentItem?.displayThumbnailUrl,
                playing = status.state.isPlaying(),
                positionMs = progress.positionMs,
                durationMs = progress.durationMs.takeIf { it > 0 },
                speed = speed,
                hasItem = queue.currentItem != null,
            )
        }.collect { state ->
            val now = (NSDate().timeIntervalSince1970 * 1000.0).toLong()
            val prev = last
            val expectedMs = when {
                prev == null -> null
                prev.playing -> prev.positionMs + ((now - lastAtMs) * prev.speed.toDouble()).toLong()
                else -> prev.positionMs
            }
            val urlChanged = state.artworkUrl != artUrl
            if (urlChanged) {
                artUrl = state.artworkUrl
                art = null
            }
            val identityChanged = prev == null || prev.copy(positionMs = 0) != state.copy(positionMs = 0)
            val jumped = expectedMs != null && abs(state.positionMs - expectedMs) > 2_000L
            if (identityChanged || jumped || urlChanged) {
                publish(state, art)
                last = state
                lastAtMs = now
            }
            val url = state.artworkUrl
            if (urlChanged && url != null && imageLoader != null) {
                launch {
                    val loaded = loadArtwork(imageLoader, url, logger)
                    if (artUrl == url && loaded != null) {
                        art = loaded
                        publish(state, loaded)
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalForeignApi::class)
private suspend fun loadArtwork(loader: ImageLoader, url: String, logger: Logger?): MPMediaItemArtwork? {
    return try {
        val path = loader.loadFile(url, ARTWORK_MAX_PX, ARTWORK_MAX_PX)
            ?: return null
        val image = UIImage.imageWithContentsOfFile(path.toString()) ?: return null
        val size = image.size
        MPMediaItemArtwork(boundsSize = size) { _ -> image }
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        logger?.debug { "now-playing artwork failed for $url: $e" }
        null
    }
}

@OptIn(ExperimentalForeignApi::class)
private fun publish(state: NowPlayingSnap, artwork: MPMediaItemArtwork?) {
    val center = MPNowPlayingInfoCenter.defaultCenter()
    if (!state.hasItem) {
        center.nowPlayingInfo = null
        center.playbackState = MPNowPlayingPlaybackStateStopped
        return
    }
    val info = mutableMapOf<Any?, Any?>()
    state.title?.let { info[MPMediaItemPropertyTitle] = it }
    state.artist?.let { info[MPMediaItemPropertyArtist] = it }
    artwork?.let { info[MPMediaItemPropertyArtwork] = it }
    state.durationMs?.let { info[MPMediaItemPropertyPlaybackDuration] = NSNumber(double = it / 1000.0) }
    info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = NSNumber(double = state.positionMs / 1000.0)
    info[MPNowPlayingInfoPropertyPlaybackRate] =
        NSNumber(double = if (state.playing) state.speed.toDouble() else 0.0)
    center.nowPlayingInfo = info
    center.playbackState =
        if (state.playing) MPNowPlayingPlaybackStatePlaying else MPNowPlayingPlaybackStatePaused
}

private const val ARTWORK_MAX_PX = 640

private data class NowPlayingSnap(
    val title: String?,
    val artist: String?,
    val artworkUrl: String?,
    val playing: Boolean,
    val positionMs: Long,
    val durationMs: Long?,
    val speed: Float,
    val hasItem: Boolean,
)
