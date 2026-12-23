package io.ymusic.remoteplay

import io.ymusic.player.LoopMode
import io.ymusic.player.PlayableItem
import io.ymusic.player.PlaybackConfig
import io.ymusic.player.QueueOrigin
import io.ymusic.player.VideoQualityOption
import io.ymusic.player.VideoQualityState
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import projectcommon.json.arrayOrNull
import projectcommon.json.boolOrNull
import projectcommon.json.doubleOrNull
import projectcommon.json.intOrNull
import projectcommon.json.longOrNull
import projectcommon.json.objectOrNull
import projectcommon.json.objects
import projectcommon.json.stringOrNull

// The messages inside the sealed frames, as remote-play/README.md specifies them. Every message is a JSON
// object with a type "t"; a type or a field this build does not know is skipped.

internal object MessageType {
    const val HI = "hi"
    const val STATE = "state"
    const val QUEUE = "queue"
    const val PLAYBACK = "playback"
    const val PING = "ping"
    const val PONG = "pong"
    const val COMMAND = "cmd"
    const val ACK = "ack"
    const val REFUSAL = "no"
    const val SYNC = "sync"
    const val QUALITY = "quality"
    const val LIVE = "live"
    const val TONE = "tone"
    const val SLEEP = "sleep"

    /**
     * Another device controls the host, or the host plays on another itself (`on`), in place of the first `state`; or
     * a newer connection of this device replaced this one, or the host started playing on another.
     */
    const val TAKEN = "taken"
}

/**
 * What a build can do beyond the first protocol, by stable wire names. Each end lists its own after the handshake (a
 * controller in its `hi`, a host in every `state`), and a feature is used only with a peer that lists it. A name is
 * never renamed or reused; one this build does not know is ignored.
 */
object RemoteCapability {
    /** Reads a document that holds several messages (a JSON array). */
    const val BATCH = "batch"

    /** A host that takes [RemoteCommand.OFFER]. */
    const val OFFER = "offer"

    /** A host that takes a [RemoteCommand.MOVE] of several entries at once. */
    const val MOVE_BLOCK = "move-block"

    /** A host that takes [RemoteCommand.VOLUME] and reports its volume. */
    const val VOLUME = "volume"

    /** A host that reports its own system volume ([RemoteDeviceVolume]) and takes [RemoteCommand.DEVICE_VOLUME]. */
    const val DEVICE_VOLUME = "device-volume"

    /** A host that reports its video qualities and takes [RemoteCommand.QUALITY]. */
    const val QUALITY = "quality"

    /** A host that follows live stations for a controller: it reports [RemoteLiveState] and takes the `live…` commands. */
    const val LIVE = "live"

    /**
     * A host that reports its pitch, tone and sleep timer and takes [RemoteCommand.PITCH], [RemoteCommand.TONE],
     * [RemoteCommand.SLEEP] and [RemoteCommand.SLEEP_AFTER_CURRENT].
     */
    const val SOUND = "sound"

    internal val OF_HOST = setOf(BATCH, OFFER, MOVE_BLOCK, VOLUME, QUALITY, SOUND)
    internal val OF_CONTROLLER = setOf(BATCH)

    /** The capabilities [message] lists; none when it lists none, as a build from before them does. */
    internal fun of(message: JsonObject): Set<String> =
        message.arrayOrNull("caps").orEmpty().mapNotNullTo(HashSet()) { (it as? JsonPrimitive)?.takeIf { name -> name.isString }?.content }

    internal fun toJson(capabilities: Set<String>): JsonArray = JsonArray(capabilities.map { JsonPrimitive(it) })
}

/** The commands a controller sends, by their wire names. */
object RemoteCommand {
    const val PLAY = "play"
    const val PAUSE = "pause"
    const val STOP = "stop"
    const val SEEK = "seek"
    const val NEXT = "next"
    const val PREVIOUS = "prev"
    const val JUMP = "jump"
    const val LOOP = "loop"
    const val SHUFFLE = "shuffle"
    const val ADD = "add"
    const val REMOVE = "remove"
    const val MOVE = "move"
    const val SET_QUEUE = "setQueue"

    /** [SET_QUEUE] that the device takes only while it plays nothing itself. */
    const val OFFER = "offer"
    const val CLEAR = "clear"
    const val LOAD_MORE = "loadMore"
    const val VOLUME = "volume"

    /** The device's own system volume, which the player's volume is a share of. */
    const val DEVICE_VOLUME = "deviceVolume"
    const val SPEED = "speed"
    const val QUALITY = "quality"
    const val PITCH = "pitch"

    /** Any of the equalizer's bands, bass, virtualizer and preamp. */
    const val TONE = "tone"

    /** Pauses after a time, or disarms both sleeps. */
    const val SLEEP = "sleep"

    /** Pauses when the current song ends. */
    const val SLEEP_AFTER_CURRENT = "sleepAfterCurrent"

    /** The device follows a live station, in sync. */
    const val LIVE_JOIN = "liveJoin"

    /** The device goes back in sync with the station it follows. */
    const val LIVE_SYNC = "liveSync"

    /** A song of a station plays on the device, out of sync. */
    const val LIVE_PICK = "livePick"
}

/** Why a command was not carried out, by its wire name. A reason this build does not know is shown as [FAILED]. */
object RemoteRefusalReason {
    /** The device's queue is its owner's (a followed voting room, or a station's for an edit), or its order or speed is. */
    const val LOCKED = "locked"

    /** The entry named is no longer in the device's queue. */
    const val UNKNOWN_ENTRY = "unknown_entry"

    /** The device does not know the command (an older build). */
    const val UNKNOWN_COMMAND = "unknown_command"
    const val BAD_REQUEST = "bad_request"

    /** Nothing the device can play was in the command. */
    const val UNPLAYABLE = "unplayable"
    const val NOT_SEEKABLE = "not_seekable"

    /** The device failed while carrying the command out. */
    const val FAILED = "failed"

    /** The device plays a queue of its own and keeps it: an [RemoteCommand.OFFER] declined. */
    const val BUSY = "busy"

    /** The device follows no station: [RemoteCommand.LIVE_SYNC] came after it left one. */
    const val NOT_LIVE = "not_live"

    /** Never sent: an item that exists only on this device (a local file without a YouTube video). */
    const val LOCAL_ITEM = "local_item"

    /** Never sent: no device is connected. */
    const val NOT_CONNECTED = "not_connected"
}

internal object PlaybackStatusName {
    const val IDLE = "idle"
    const val LOADING = "loading"
    const val BUFFERING = "buffering"
    const val READY = "ready"
    const val ENDED = "ended"
    const val ERROR = "error"
}

internal object AddPlace {
    const val END = "end"
    const val NEXT = "next"
    const val HEAD = "head"
    const val AFTER = "after"
}

/** A host-only entry (a local file there) as the controller holds it: its uri is this prefix and the entry id. */
const val REMOTE_ENTRY_URI_PREFIX = "remote-play:entry/"

/** An entry of the device's queue that only it can play: shown, jumped to, moved or removed, never sent back. */
val PlayableItem.isRemoteOnly: Boolean
    get() = this is PlayableItem.LocalMedia && uri.startsWith(REMOTE_ENTRY_URI_PREFIX) && videoId == null

internal data class WireError(val code: String, val canRetry: Boolean, val userMessage: String?)

/**
 * Playback as it crosses the wire. The play-head is not streamed: it was [positionMs] when the host's clock read
 * [atMs], and moves at [speed] while [advancing].
 */
internal data class WirePlayback(
    val status: String = PlaybackStatusName.IDLE,
    val playing: Boolean = false,
    val positionMs: Long = 0L,
    val atMs: Long = 0L,
    val speed: Float = 1f,
    val durationMs: Long? = null,
    val seekable: Boolean = false,
    val live: Boolean = false,
    val error: WireError? = null,
    val volume: Float = 1f,
    val pitch: Float = 1f,
    val deviceVolume: RemoteDeviceVolume? = null,
) {
    val advancing: Boolean get() = status == PlaybackStatusName.READY && playing

    /** The play-head when the host's clock reads [hostNowMs]. */
    fun positionAt(hostNowMs: Long): Long {
        if (!advancing) return positionMs
        val moved = positionMs + ((hostNowMs - atMs).coerceAtLeast(0L) * speed).toLong()
        return if (durationMs != null) moved.coerceAtMost(durationMs) else moved
    }

    /** Everything but the play-head: a change here is always sent. */
    fun sameFacts(other: WirePlayback): Boolean = copy(positionMs = 0L, atMs = 0L) == other.copy(positionMs = 0L, atMs = 0L)

    fun toJson(): JsonObject = buildJsonObject {
        put("status", status)
        put("playing", playing)
        put("pos", positionMs)
        put("at", atMs)
        put("speed", speed)
        durationMs?.let { put("duration", it) }
        put("seekable", seekable)
        put("live", live)
        error?.let { failure ->
            put(
                "error",
                buildJsonObject {
                    put("code", failure.code)
                    put("retry", failure.canRetry)
                    failure.userMessage?.let { put("message", it) }
                },
            )
        }
        put("volume", volume)
        put("pitch", pitch)
        deviceVolume?.let { device ->
            put(
                "deviceVolume",
                buildJsonObject {
                    put("value", device.value)
                    put("max", device.max)
                },
            )
        }
    }

    companion object {
        fun of(json: JsonObject): WirePlayback = WirePlayback(
            status = json.stringOrNull("status") ?: PlaybackStatusName.IDLE,
            playing = json.boolOrNull("playing") ?: false,
            positionMs = json.longOrNull("pos") ?: 0L,
            atMs = json.longOrNull("at") ?: 0L,
            speed = json.doubleOrNull("speed")?.toFloat() ?: 1f,
            durationMs = json.longOrNull("duration"),
            seekable = json.boolOrNull("seekable") ?: false,
            live = json.boolOrNull("live") ?: false,
            error = json.objectOrNull("error")?.let { failure ->
                WireError(failure.stringOrNull("code") ?: "", failure.boolOrNull("retry") ?: false, failure.stringOrNull("message"))
            },
            volume = json.doubleOrNull("volume")?.toFloat()?.coerceIn(0f, 1f) ?: 1f,
            pitch = json.doubleOrNull("pitch")?.toFloat() ?: 1f,
            deviceVolume = json.objectOrNull("deviceVolume")?.let { device ->
                val max = device.longOrNull("max")?.toInt()?.takeIf { it > 0 } ?: return@let null
                device.longOrNull("value")?.toInt()?.let { RemoteDeviceVolume(it.coerceIn(0, max), max) }
            },
        )
    }
}

/**
 * The equalizer as it crosses the wire: [eq] the ten bands in dB, [bassDb], [virtualizer] and [preampDb]; [inApp]
 * false while the host's system audio effects take over and bypass its own, which it keeps.
 */
internal data class WireTone(
    val eq: List<Float> = List(EQ_BANDS) { 0f },
    val bassDb: Float = 0f,
    val virtualizer: Float = 1f,
    val preampDb: Float = 0f,
    val inApp: Boolean = true,
) {
    fun toJson(): JsonObject = buildJsonObject {
        put("eq", JsonArray(eq.map { JsonPrimitive(it) }))
        put("bass", bassDb)
        put("virtualizer", virtualizer)
        put("preamp", preampDb)
        put("inApp", inApp)
    }

    companion object {
        const val EQ_BANDS = 10
        val GAIN_DB = -12.0..12.0
        val VIRTUALIZER = 0.0..2.0

        fun of(config: PlaybackConfig) = WireTone(
            eq = List(EQ_BANDS) { config.eqBands.getOrElse(it) { 0f } },
            bassDb = config.bassBoostDb,
            virtualizer = config.virtualizer,
            preampDb = config.preampDb,
            inApp = config.inAppAudioFx,
        )

        fun of(json: JsonObject?): WireTone {
            json ?: return WireTone()
            val bands = json.arrayOrNull("eq").orEmpty()
            return WireTone(
                eq = List(EQ_BANDS) { (bands.getOrNull(it) as? JsonPrimitive)?.doubleOrNull?.toFloat() ?: 0f },
                bassDb = json.doubleOrNull("bass")?.toFloat() ?: 0f,
                virtualizer = json.doubleOrNull("virtualizer")?.toFloat() ?: 1f,
                preampDb = json.doubleOrNull("preamp")?.toFloat() ?: 0f,
                inApp = json.boolOrNull("inApp") ?: true,
            )
        }
    }
}

/**
 * An armed sleep as it crosses the wire: a timer with [remainingMs] left when the host's clock read [atMs], or, with
 * [afterCurrent], the end of the current song. Not streamed: the time left counts down from those facts.
 */
internal data class WireSleep(val remainingMs: Long?, val atMs: Long, val afterCurrent: Boolean) {
    /** The time left when the host's clock reads [hostNowMs]; null for [afterCurrent]. */
    fun remainingAt(hostNowMs: Long): Long? = remainingMs?.let { (it - (hostNowMs - atMs).coerceAtLeast(0L)).coerceAtLeast(0L) }

    fun toJson(): JsonObject = buildJsonObject {
        if (remainingMs != null) {
            put("ms", remainingMs)
            put("at", atMs)
        } else {
            put("afterCurrent", true)
        }
    }

    companion object {
        /** The longest timer a host takes: a day. */
        const val MAX_MS = 86_400_000L

        fun of(json: JsonObject?): WireSleep? {
            json ?: return null
            json.longOrNull("ms")?.let { return WireSleep(it.coerceAtLeast(0L), json.longOrNull("at") ?: 0L, afterCurrent = false) }
            return if (json.boolOrNull("afterCurrent") == true) WireSleep(null, 0L, afterCurrent = true) else null
        }
    }
}

/**
 * [newer] taken into [older], a waiting command of the same kind: each field [newer] carries replaces [older]'s, and
 * in a list of the same length [newer]'s nulls keep [older]'s entries.
 */
internal fun mergeArguments(older: JsonObject, newer: JsonObject): JsonObject {
    if (older.isEmpty()) return newer
    val merged = LinkedHashMap(older)
    for ((key, value) in newer) {
        val kept = older[key]
        merged[key] = if (value is JsonArray && kept is JsonArray && value.size == kept.size) {
            JsonArray(value.mapIndexed { index, entry -> if (entry is JsonNull) kept[index] else entry })
        } else {
            value
        }
    }
    return JsonObject(merged)
}

/** The device's video qualities for what it plays, as it crosses the wire: [VideoQualityState] with nothing left out. */
internal fun VideoQualityState.toJson(): JsonObject = buildJsonObject {
    put(
        "options",
        buildJsonArray {
            options.forEach { option ->
                add(
                    buildJsonObject {
                        put("id", option.quality)
                        put("label", option.label)
                    },
                )
            }
        },
    )
    put("actual", actualQuality)
    put("preferred", preferredQuality)
}

internal fun qualityOf(json: JsonObject?): VideoQualityState {
    json ?: return VideoQualityState.DEFAULT
    val options = json.objects("options").mapNotNull { option ->
        val id = option.stringOrNull("id")?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        VideoQualityOption(id, option.stringOrNull("label") ?: id)
    }
    return VideoQualityState(
        options = options,
        actualQuality = json.stringOrNull("actual") ?: VideoQualityState.AUTO,
        preferredQuality = json.stringOrNull("preferred") ?: VideoQualityState.AUTO,
    )
}

/** [errorCode] is set only for a failed page whose failure carries a code. */
internal data class WireMore(val total: Int?, val hasMore: Boolean, val loading: Boolean, val failed: Boolean, val errorCode: String?)

/** The queue but its entries. */
internal data class WireQueueMeta(
    val queueId: String? = null,
    val current: Long? = null,
    val loop: LoopMode = LoopMode.None,
    val shuffle: Boolean = false,
    val queueLocked: Boolean = false,
    val orderLocked: Boolean = false,
    val rateLocked: Boolean = false,
    val more: WireMore? = null,
    val origin: QueueOrigin = QueueOrigin.Unknown,
) {
    fun writeTo(builder: JsonObjectBuilder) = with(builder) {
        put("id", queueId)
        put("current", current)
        put("loop", loop.wire)
        put("shuffle", shuffle)
        put(
            "locked",
            buildJsonObject {
                put("queue", queueLocked)
                put("order", orderLocked)
                put("rate", rateLocked)
            },
        )
        put(
            "more",
            more?.let { state ->
                buildJsonObject {
                    put("total", state.total)
                    put("hasMore", state.hasMore)
                    put("loading", state.loading)
                    if (state.failed) put("error", buildJsonObject { put("code", state.errorCode) })
                }
            } ?: JsonNull,
        )
        put("origin", origin.name.lowercase())
    }

    companion object {
        fun of(json: JsonObject): WireQueueMeta {
            val locked = json.objectOrNull("locked")
            return WireQueueMeta(
                queueId = json.stringOrNull("id"),
                current = json.longOrNull("current"),
                loop = loopOf(json.stringOrNull("loop")),
                shuffle = json.boolOrNull("shuffle") ?: false,
                queueLocked = locked?.boolOrNull("queue") ?: false,
                orderLocked = locked?.boolOrNull("order") ?: false,
                rateLocked = locked?.boolOrNull("rate") ?: false,
                more = json.objectOrNull("more")?.let { state ->
                    val failure = state.objectOrNull("error")
                    WireMore(
                        total = state.intOrNull("total"),
                        hasMore = state.boolOrNull("hasMore") ?: false,
                        loading = state.boolOrNull("loading") ?: false,
                        failed = failure != null,
                        errorCode = failure?.stringOrNull("code"),
                    )
                },
                origin = originOf(json.stringOrNull("origin")),
            )
        }
    }
}

internal val LoopMode.wire: String get() = name.lowercase()

internal fun loopOf(wire: String?): LoopMode = LoopMode.entries.firstOrNull { it.wire == wire } ?: LoopMode.None

internal fun originOf(wire: String?): QueueOrigin = QueueOrigin.entries.firstOrNull { it.name.lowercase() == wire } ?: QueueOrigin.Unknown

private fun String.isNetworkUrl(): Boolean = startsWith("https://") || startsWith("http://")

/** [item] as the host describes it to a controller: a YouTube item in full, anything else as a display row. */
internal fun hostEntryJson(id: Long, item: PlayableItem): JsonObject = buildJsonObject {
    put("id", id)
    when (item) {
        is PlayableItem.YtMedia -> writeYouTube(item)
        is PlayableItem.LocalMedia -> {
            put("kind", "local")
            put("title", item.displayTitle)
            item.displaySubtitle?.let { put("subtitle", it) }
            item.thumbnailUrl?.takeIf { it.isNetworkUrl() }?.let { put("thumb", it) }
            item.durationMs?.let { put("durationMs", it) }
            item.videoId?.let { put("videoId", it) }
        }
    }
}

/** [item] as a controller sends it for the host to play; null for one only this device can play. */
internal fun commandEntryJson(item: PlayableItem): JsonObject? = when (item) {
    is PlayableItem.YtMedia -> buildJsonObject { writeYouTube(item) }
    is PlayableItem.LocalMedia -> item.videoId?.let { videoId ->
        buildJsonObject {
            writeYouTube(
                PlayableItem.YtMedia(
                    videoId = videoId,
                    title = item.title,
                    artist = item.artist,
                    thumbnailUrl = item.thumbnailUrl?.takeIf { it.isNetworkUrl() },
                    durationMs = item.durationMs,
                ),
            )
        }
    }
}

private fun JsonObjectBuilder.writeYouTube(item: PlayableItem.YtMedia) {
    put("kind", "yt")
    put("videoId", item.videoId)
    item.title?.let { put("title", it) }
    item.artist?.let { put("artist", it) }
    item.thumbnailUrl?.let { put("thumb", it) }
    item.duration?.let { put("duration", it) }
    item.durationMs?.let { put("durationMs", it) }
    if (item.live) put("live", true)
    item.channelUrl?.let { put("channelUrl", it) }
}

private fun JsonObject.youTubeOrNull(): PlayableItem.YtMedia? {
    if (stringOrNull("kind") != "yt") return null
    val videoId = stringOrNull("videoId")?.takeIf { it.isNotBlank() && it.length <= MAX_VIDEO_ID_CHARS } ?: return null
    return PlayableItem.YtMedia(
        videoId = videoId,
        title = stringOrNull("title"),
        artist = stringOrNull("artist"),
        thumbnailUrl = stringOrNull("thumb"),
        duration = stringOrNull("duration"),
        durationMs = longOrNull("durationMs"),
        live = boolOrNull("live") ?: false,
        channelUrl = stringOrNull("channelUrl"),
    )
}

/** What the host plays for a command's entry; null for a kind it cannot play. */
internal fun JsonObject.toHostItem(): PlayableItem? = youTubeOrNull()

/** A host's entry as the controller holds it; null without an id. A kind this build does not know is a display row. */
internal fun JsonObject.toControllerEntry(): Pair<Long, PlayableItem>? {
    val id = longOrNull("id") ?: return null
    val item = youTubeOrNull() ?: PlayableItem.LocalMedia(
        uri = "$REMOTE_ENTRY_URI_PREFIX$id",
        title = stringOrNull("title"),
        artist = stringOrNull("subtitle"),
        thumbnailUrl = stringOrNull("thumb"),
        durationMs = longOrNull("durationMs"),
        videoId = stringOrNull("videoId"),
    )
    return id to item
}

private const val MAX_VIDEO_ID_CHARS = 64

/** A change to the entry list, in the order a controller applies them. */
internal sealed interface QueueOp {
    fun toJson(): JsonObject

    class Remove(val ids: List<Long>) : QueueOp {
        override fun toJson() = buildJsonObject {
            put("op", "remove")
            put("ids", ids.toJsonArray())
        }
    }

    /** [id] now sits right after [after]; first when null. */
    class Move(val id: Long, val after: Long?) : QueueOp {
        override fun toJson() = buildJsonObject {
            put("op", "move")
            put("id", id)
            put("after", after)
        }
    }

    /** The entries, all of them, in a new order. */
    class Order(val ids: List<Long>) : QueueOp {
        override fun toJson() = buildJsonObject {
            put("op", "order")
            put("ids", ids.toJsonArray())
        }
    }

    /** New entries right after [after]; first when null. */
    class Add(val after: Long?, val ids: List<Long>, val items: List<PlayableItem>) : QueueOp {
        override fun toJson() = buildJsonObject {
            put("op", "add")
            put("after", after)
            put("entries", buildJsonArray { ids.forEachIndexed { index, id -> add(hostEntryJson(id, items[index])) } })
        }
    }
}

internal fun List<Long>.toJsonArray(): JsonArray = JsonArray(map { JsonPrimitive(it) })

internal fun JsonObject.longs(key: String): List<Long>? {
    val array = arrayOrNull(key) ?: return null
    return array.map { (it as? JsonPrimitive)?.longOrNull ?: return null }
}

/**
 * The ops that turn the entry list [old] into [new] ([newItems] beside it): entries gone, then the survivors'
 * new order (one [QueueOp.Move] when a single entry moved, else [QueueOp.Order]), then runs of new entries.
 */
internal fun diffEntries(old: List<Long>, new: List<Long>, newItems: List<PlayableItem>): List<QueueOp> {
    if (old == new) return emptyList()
    val ops = ArrayList<QueueOp>()
    val newSet = new.toHashSet()
    val oldSet = old.toHashSet()
    val kept = old.filter { it in newSet }
    if (kept.size != old.size) ops += QueueOp.Remove(old.filter { it !in newSet })
    val survivors = if (kept.size == new.size) new else new.filter { it in oldSet }
    if (kept != survivors) ops += reorder(kept, survivors)
    var index = 0
    while (index < new.size) {
        if (new[index] in oldSet) {
            index++
            continue
        }
        val start = index
        while (index < new.size && new[index] !in oldSet) index++
        ops += QueueOp.Add(new.getOrNull(start - 1), new.subList(start, index), newItems.subList(start, index))
    }
    return ops
}

private fun reorder(from: List<Long>, to: List<Long>): QueueOp {
    val first = from.indices.first { from[it] != to[it] }
    val up = to[first]
    if (from.filter { it != up } == to.filter { it != up }) return QueueOp.Move(up, to.getOrNull(first - 1))
    val down = from[first]
    if (from.filter { it != down } == to.filter { it != down }) return QueueOp.Move(down, to.getOrNull(to.indexOf(down) - 1))
    return QueueOp.Order(to)
}

/** The controller's copy of the host's entries. */
internal class RemoteEntries(val ids: List<Long>, val items: List<PlayableItem>) {
    /** This list after [ops]; null when an op names an entry this copy lacks or is one this build does not know. */
    fun apply(ops: List<JsonObject>): RemoteEntries? {
        val ids = this.ids.toMutableList()
        val items = this.items.toMutableList()
        for (op in ops) {
            when (op.stringOrNull("op")) {
                "remove" -> {
                    val gone = op.longs("ids")?.toHashSet() ?: return null
                    val keep = ids.indices.filter { ids[it] !in gone }
                    if (ids.size - keep.size != gone.size) return null
                    val keptIds = keep.map { ids[it] }
                    val keptItems = keep.map { items[it] }
                    ids.clear()
                    ids += keptIds
                    items.clear()
                    items += keptItems
                }
                "move" -> {
                    val from = ids.indexOf(op.longOrNull("id") ?: return null)
                    if (from < 0) return null
                    val id = ids.removeAt(from)
                    val item = items.removeAt(from)
                    val at = insertionIndex(ids, op) ?: return null
                    ids.add(at, id)
                    items.add(at, item)
                }
                "order" -> {
                    val order = op.longs("ids") ?: return null
                    if (order.size != ids.size) return null
                    val byId = HashMap<Long, PlayableItem>(ids.size * 2)
                    ids.forEachIndexed { index, id -> byId[id] = items[index] }
                    val ordered = order.map { byId.remove(it) ?: return null }
                    ids.clear()
                    ids += order
                    items.clear()
                    items += ordered
                }
                "add" -> {
                    val at = insertionIndex(ids, op) ?: return null
                    val entries = op.objects("entries").map { it.toControllerEntry() ?: return null }
                    ids.addAll(at, entries.map { it.first })
                    items.addAll(at, entries.map { it.second })
                }
                else -> return null
            }
        }
        return RemoteEntries(ids, items)
    }

    private fun insertionIndex(ids: List<Long>, op: JsonObject): Int? {
        val after = op["after"]
        if (after == null || after is JsonNull) return 0
        val id = (after as? JsonPrimitive)?.longOrNull ?: return null
        return ids.indexOf(id).takeIf { it >= 0 }?.plus(1)
    }

    companion object {
        val EMPTY = RemoteEntries(emptyList(), emptyList())

        fun of(entries: List<JsonObject>): RemoteEntries {
            val decoded = entries.mapNotNull { it.toControllerEntry() }
            return RemoteEntries(decoded.map { it.first }, decoded.map { it.second })
        }
    }
}

internal fun JsonElement?.isAbsent(): Boolean = this == null || this is JsonNull
