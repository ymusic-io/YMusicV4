package io.ymusic.dynamicengine.yt

import io.ymusic.dynamicengine.DynamicEngineManager
import kmpcommon.log.Logger
import kmphttp.json.JsonReader
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull

/** A video's filter-relevant metadata (`WireVideoMeta`), read from YouTube's player answer. */
data class YtVideoMeta(
    val title: String,
    val channel: String,
    val channelId: String,
    val durationMs: Long,
    /** YouTube's category name, e.g. "Music". */
    val category: String,
    val familySafe: Boolean,
    val live: Boolean,
    /** ISO country codes the video plays in; null = everywhere. */
    val countries: List<String>?,
    val ageGated: Boolean,
    /** YouTube has no video under the id for this viewer (removed, private, unknown); no other field holds. */
    val notFound: Boolean,
)

/** [videoId]'s title, channel, duration, category, family safety, live state and region. */
suspend fun DynamicEngineManager.extractVideoMeta(videoId: String, logger: Logger? = null): YtVideoMeta = use { engine ->
    engine.jsonCommand(
        "yt/videoMeta",
        { w -> w.name("videoId").value(videoId) },
        logger.cmd("extractVideoMeta", "videoId" to videoId),
    ) { readVideoMeta(it) }
}

internal suspend fun readVideoMeta(r: JsonReader): YtVideoMeta {
    val body = r.nextValue() as? JsonObject ?: JsonObject(emptyMap())
    fun text(key: String) = (body[key] as? JsonPrimitive)?.contentOrNull.orEmpty()
    fun flag(key: String) = (body[key] as? JsonPrimitive)?.booleanOrNull ?: false
    return YtVideoMeta(
        title = text("title"),
        channel = text("channel"),
        channelId = text("channelId"),
        durationMs = (body["durationMs"] as? JsonPrimitive)?.longOrNull ?: 0L,
        category = text("category"),
        familySafe = flag("familySafe"),
        live = flag("live"),
        countries = (body["countries"] as? JsonArray)?.mapNotNull { (it as? JsonPrimitive)?.contentOrNull },
        ageGated = flag("ageGated"),
        notFound = flag("notFound"),
    )
}
