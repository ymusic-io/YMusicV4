package io.ymusic.remoteplay

import io.ymusic.player.PlayerError
import kotlinx.coroutines.flow.StateFlow
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import projectcommon.json.boolOrNull
import projectcommon.json.longOrNull
import projectcommon.json.objectOrNull
import projectcommon.json.stringOrNull

/** The live station a host's player follows, as the host reports it. */
data class RemoteLiveState(
    /** The station's id. */
    val room: String,
    /** The host goes its own way through the station's playlist, off everyone's. */
    val outOfSync: Boolean,
    /** The station's play the host's player is on; null on a song that is not one. */
    val play: RemoteLivePlay?,
    /** The station's play the host failed on, until the station plays a later one. */
    val failure: RemoteLiveFailure?,
)

/** A station's play with the trim the host skips: [startsAt] is the station's clock, epoch ms. */
data class RemoteLivePlay(
    val videoId: String,
    val seq: Long,
    val startsAt: Long,
    val durationMs: Long,
    val skipStartMs: Long,
    val skipEndMs: Long,
)

data class RemoteLiveFailure(val seq: Long, val error: PlayerError)

/** A song of a station's playlist. */
data class RemoteLiveTrack(val videoId: String, val title: String, val channel: String, val durationMs: Long)

/**
 * A host's own live mode, as [RemoteHost] reports it and steers it for a controller. Everything is called on the
 * player's thread.
 */
interface RemoteLiveHost {
    /** The station followed; null while none is. */
    val state: StateFlow<RemoteLiveState?>

    /** Follows station [room] from its live position, in sync; false when [room] is not a station. */
    fun join(room: String): Boolean

    /** Back to the followed station's live song, in sync. */
    fun sync()

    /** [track] of station [room] plays here from its start, out of sync; false when [room] is not a station. */
    fun pick(room: String, track: RemoteLiveTrack): Boolean

    /** A seek while a station is followed, which leaves sync; false when live mode did not take it. */
    fun seekTo(positionMs: Long): Boolean

    /** As [seekTo], for the next song. */
    fun skipNext(): Boolean

    /** As [seekTo], for the previous song. */
    fun skipPrev(): Boolean

    /** As [seekTo], for a jump to the queue's item [index]; the live song is back in sync. */
    fun playAt(index: Int): Boolean
}

internal fun RemoteLiveState.toJson(): JsonObject = buildJsonObject {
    put("room", room)
    put("outOfSync", outOfSync)
    play?.let { play ->
        put(
            "play",
            buildJsonObject {
                put("videoId", play.videoId)
                put("seq", play.seq)
                put("startsAt", play.startsAt)
                put("duration", play.durationMs)
                put("skipStart", play.skipStartMs)
                put("skipEnd", play.skipEndMs)
            },
        )
    }
    failure?.let { failure ->
        put(
            "failure",
            buildJsonObject {
                put("seq", failure.seq)
                put("code", failure.error.code)
                put("retry", failure.error.canRetry)
                failure.error.userMessage?.let { put("message", it) }
            },
        )
    }
}

/** Null for no station: an absent or null object, or one without a room. */
internal fun liveOf(json: JsonObject?): RemoteLiveState? {
    val room = json?.stringOrNull("room")?.takeIf { it.isNotEmpty() } ?: return null
    val play = json.objectOrNull("play")?.let { play ->
        RemoteLivePlay(
            videoId = play.stringOrNull("videoId") ?: return@let null,
            seq = play.longOrNull("seq") ?: return@let null,
            startsAt = play.longOrNull("startsAt") ?: 0L,
            durationMs = play.longOrNull("duration") ?: 0L,
            skipStartMs = play.longOrNull("skipStart") ?: 0L,
            skipEndMs = play.longOrNull("skipEnd") ?: 0L,
        )
    }
    val failure = json.objectOrNull("failure")?.let { failure ->
        RemoteLiveFailure(
            seq = failure.longOrNull("seq") ?: return@let null,
            error = PlayerError(
                code = failure.stringOrNull("code") ?: "",
                message = "the remote device failed to play the station's song",
                userMessage = failure.stringOrNull("message"),
                canRetry = failure.boolOrNull("retry") ?: false,
            ),
        )
    }
    return RemoteLiveState(room, json.boolOrNull("outOfSync") ?: false, play, failure)
}
