package io.ymusic.remoteplay

import io.ymusic.player.LoopMode
import io.ymusic.player.PlayableItem
import io.ymusic.player.PlaybackState
import io.ymusic.player.Player
import io.ymusic.player.QueueSource
import io.ymusic.player.QueueState
import io.ymusic.player.VideoQualityState
import kmpcommon.log.Logger
import kmpcommon.log.info
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.put
import okio.ByteString
import okio.IOException
import projectcommon.error.errorCode
import projectcommon.json.boolOrNull
import projectcommon.json.doubleOrNull
import projectcommon.json.intOrNull
import projectcommon.json.longOrNull
import projectcommon.json.objectOrNull
import projectcommon.json.objects
import projectcommon.json.stringOrNull
import kotlin.math.abs
import kotlin.time.TimeSource

/**
 * What this device is to the others of its account: [name] as they list it ([remoteDeviceName] makes one the service
 * accepts), [kind] one of the `KIND_` values.
 */
data class RemoteDeviceIdentity(val name: String, val kind: String) {
    companion object {
        const val KIND_TV = "tv"
        const val KIND_DESKTOP = "desktop"
        const val MAX_NAME_CODE_POINTS = 40
    }
}

/**
 * [raw] as a device name the service accepts: one line without control characters, trimmed, at most
 * [RemoteDeviceIdentity.MAX_NAME_CODE_POINTS] code points; [fallback] when nothing is left.
 */
fun remoteDeviceName(raw: String, fallback: String): String {
    val name = StringBuilder()
    var codePoints = 0
    var index = 0
    var spacePending = false
    while (index < raw.length && codePoints < RemoteDeviceIdentity.MAX_NAME_CODE_POINTS) {
        val char = raw[index]
        val pair = char.isHighSurrogate() && index + 1 < raw.length && raw[index + 1].isLowSurrogate()
        when {
            // U+FEFF: the service trims it as white space.
            char.isWhitespace() || char.isISOControl() || char == '\u2028' || char == '\u2029' || char == '\uFEFF' -> spacePending = name.isNotEmpty()
            char.isSurrogate() && !pair -> Unit
            else -> {
                if (spacePending && codePoints + 1 < RemoteDeviceIdentity.MAX_NAME_CODE_POINTS) {
                    name.append(' ')
                    codePoints++
                }
                spacePending = false
                name.append(char)
                if (pair) name.append(raw[index + 1])
                codePoints++
            }
        }
        index += if (pair) 2 else 1
    }
    return name.toString().ifEmpty { fallback }
}

enum class RemoteTransport { Lan, Relay }

/** A device controlling a [RemoteHost]; [name] is what it calls itself. */
data class RemoteController(val name: String?, val transport: RemoteTransport)

private val PROCESS_START = TimeSource.Monotonic.markNow()

/** Milliseconds on this process's monotonic clock: the clock a host stamps play-head facts with. */
internal fun monotonicMs(): Long = PROCESS_START.elapsedNow().inWholeMilliseconds

/**
 * The playing side of remote play: binds [player] to the controllers connected through [serve]. The player and its
 * queue stay the truth; a controller gets a snapshot, then a delta for every change, and its commands are carried
 * out on [playerDispatcher], the player's thread.
 *
 * Nothing is read from [player] and nothing is serialised while no controller is connected. The play-head is not
 * streamed: a controller extrapolates it from the last facts sent ([WirePlayback]), and new facts go out only when
 * playback changes or the play-head leaves that prediction by [POSITION_TOLERANCE_MS].
 *
 * [queueSource] rebuilds a queue's source from the resume token a controller sent with its queue, so further
 * pages load here; null leaves such a queue at the entries sent.
 *
 * [onPlayTaken] runs on [playerDispatcher] each time a controller's command put a song up: it set or offered the
 * queue, jumped, went to the next or previous entry, played from stopped, joined a station or picked a song of one,
 * or an edit of its changed the current entry.
 *
 * With [live] the host lists [RemoteCapability.LIVE]: it reports the station its player follows and a controller
 * steers it. A followed station then takes a controller's seek, skip and jump through [live], as the host's own
 * controls do, and is left by a new queue or a cleared one; its queue is still nobody's to edit.
 *
 * With [deviceVolume] the host lists [RemoteCapability.DEVICE_VOLUME]: a controller sees and sets the device's own
 * system volume.
 *
 * [playingOn] is the name of the device this one plays on, null while it plays for itself: while it has one, nobody
 * controls this device ([serve]).
 */
class RemoteHost(
    private val player: Player,
    private val identity: () -> RemoteDeviceIdentity,
    private val scope: CoroutineScope,
    private val playerDispatcher: CoroutineDispatcher = Dispatchers.Main.immediate,
    private val queueSource: ((resumeToken: String, items: List<PlayableItem>) -> QueueSource?)? = null,
    private val clockMs: () -> Long = ::monotonicMs,
    private val onPlayTaken: (() -> Unit)? = null,
    private val live: RemoteLiveHost? = null,
    private val playingOn: StateFlow<String?> = MutableStateFlow(null),
    private val deviceVolume: RemoteDeviceVolumeHost? = null,
) {
    private val capabilities = buildSet {
        addAll(RemoteCapability.OF_HOST)
        if (live != null) add(RemoteCapability.LIVE)
        if (deviceVolume != null) add(RemoteCapability.DEVICE_VOLUME)
    }

    private val connections = ArrayList<Connection>()
    private val mutableControllers = MutableStateFlow<List<RemoteController>>(emptyList())

    /** The controllers connected now. */
    val controllers: StateFlow<List<RemoteController>> = mutableControllers.asStateFlow()

    private var observing: Job? = null
    private var revision = 0L
    private var sentIds: List<Long> = emptyList()
    private var sentItems: List<PlayableItem> = emptyList()
    private var sentMeta = WireQueueMeta()
    private var sentPlayback = WirePlayback()
    private var sentQuality = VideoQualityState.DEFAULT
    private var sentLive: RemoteLiveState? = null
    private var sentTone = WireTone()
    private var sentSleep: WireSleep? = null

    /** The ids given to the entries of a [Player] that names none, for as long as its item list stays the same list. */
    private var mintedFor: List<PlayableItem>? = null
    private var mintedIds: List<Long> = emptyList()
    private var lastMintedId = 0L

    /** [controllerId] is the id the controller's `hi` gave: its connections are one device's. */
    private class Connection(val controller: RemoteController, val controllerId: String?, val log: Logger?) {
        val outbox = Channel<HostMessage>(OUTBOX_CAPACITY)

        /** The controller sent something after its `hi`: this is the connection it runs. */
        var running = false

        /** Message types of this controller this build does not know, each logged once. */
        val unknownTypes = HashSet<String?>()

        fun sameDevice(other: Connection) = controllerId != null && controllerId == other.controllerId

        /** A controller that does not drain its outbox is dropped: it reconnects to a fresh snapshot. */
        fun offer(message: HostMessage) {
            val sent = outbox.trySend(message)
            if (sent.isFailure && !sent.isClosed) {
                outbox.close(IOException("controller $OUTBOX_CAPACITY messages behind"))
            }
        }
    }

    /**
     * Serves one controller over [pipe] until it leaves, and closes the pipe. The peer has [HANDSHAKE_TIMEOUT_MS]
     * to say hello and seal a first message with [key]; [onAuthenticated] runs once it has. False when it did not.
     *
     * One device controls this one at a time: a controller that comes while another device's is attached is told
     * `taken`, with that one's name, and closed. The same device (the same id in its `hi`) is let in beside its
     * own connections, and the one it runs, the first to send anything after its `hi`, has the others told `taken`
     * and closed. While this device plays on another ([playingOn]) every controller is told `taken`, `on` that
     * device's name, and closed: a new one in place of its first `state`, an attached one as soon as it starts.
     */
    suspend fun serve(
        pipe: BytePipe,
        key: ByteString,
        transport: RemoteTransport,
        log: Logger?,
        onAuthenticated: () -> Unit = {},
    ): Boolean {
        try {
            val opened = try {
                withTimeoutOrNull(HANDSHAKE_TIMEOUT_MS) {
                    val channel = SecureChannel.open(pipe, key, Role.Host)
                    channel to channel.receive()
                }
            } catch (e: IOException) {
                log?.log(Logger.Level.WARN, "remote play: a controller's handshake failed", e)
                return false
            }
            val first = opened?.second
            if (opened == null || first == null) {
                log?.log(Logger.Level.WARN, "remote play: a controller sealed no message in $HANDSHAKE_TIMEOUT_MS ms")
                return false
            }
            onAuthenticated()
            val channel = opened.first
            val messages = messagesOf(first, log)
            val hi = messages.firstOrNull { it.stringOrNull("t") == MessageType.HI }
            val name = hi?.stringOrNull("name")?.let { remoteDeviceName(it, fallback = "") }?.ifEmpty { null }
            val connection = Connection(RemoteController(name, transport), hi?.stringOrNull("id")?.ifEmpty { null }, log)
            try {
                val refusal = withContext(playerDispatcher) { attach(connection) }
                if (refusal != null) {
                    log?.info(
                        if (refusal.playingOn != null) {
                            "remote play: this device plays on another, a controller is turned away"
                        } else {
                            "remote play: another device controls this one, a controller is turned away"
                        },
                    )
                    try {
                        channel.send(refusal.encode())
                    } catch (e: IOException) {
                        log?.log(Logger.Level.WARN, "remote play: telling a controller it is turned away failed", e)
                    }
                    return true
                }
                // A controller that never said it reads several messages in one document gets one in each.
                val batch = if (hi != null && RemoteCapability.BATCH in RemoteCapability.of(hi)) MAX_BATCH else 1
                coroutineScope {
                    val writer = launch(Dispatchers.Default) {
                        channel.sendAll(connection.outbox, batch) { listOf(it.encode()) }
                        // Only [supersede] and [turnAway] close the outbox under a running writer: its last message is out.
                        channel.close()
                    }
                    for (message in messages) handle(connection, message)
                    while (true) {
                        val document = channel.receive() ?: break
                        if (!connection.running) {
                            connection.running = true
                            withContext(playerDispatcher) { supersede(connection) }
                        }
                        for (message in messagesOf(document, log)) handle(connection, message)
                    }
                    writer.cancel()
                }
            } catch (e: IOException) {
                log?.log(Logger.Level.WARN, "remote play: a controller's connection broke", e)
            } finally {
                withContext(NonCancellable + playerDispatcher) { detach(connection) }
            }
            return true
        } finally {
            pipe.close()
        }
    }

    private fun messagesOf(document: String, log: Logger?): List<JsonObject> = try {
        SecureChannel.messagesOf(document)
    } catch (e: IllegalArgumentException) {
        log?.log(Logger.Level.WARN, "remote play: a message is not JSON", e)
        emptyList()
    }

    private suspend fun handle(connection: Connection, message: JsonObject) {
        when (message.stringOrNull("t")) {
            MessageType.PING -> connection.offer(HostMessage.Pong(message["id"], message["t0"], clockMs()))
            MessageType.SYNC -> withContext(playerDispatcher) {
                refresh()
                connection.offer(snapshot())
            }
            MessageType.COMMAND -> {
                val id = message.longOrNull("id")
                val refusal = withContext(playerDispatcher) {
                    val entryBefore = currentEntry()
                    val stoppedBefore = player.status.value.state.let { it !is PlaybackState.Prepared || it.ended }
                    val reason = try {
                        execute(message)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        connection.log?.log(Logger.Level.WARN, "remote play: command ${message.stringOrNull("c")} failed", e)
                        RemoteRefusalReason.FAILED
                    }
                    // What the command changed goes out before its answer.
                    refresh()
                    if (reason == null && onPlayTaken != null) {
                        val entry = currentEntry()
                        // The player may publish its new queue later: the commands that always put a song up do not wait for it.
                        val taken = when (message.stringOrNull("c")) {
                            RemoteCommand.SET_QUEUE, RemoteCommand.OFFER, RemoteCommand.JUMP, RemoteCommand.LIVE_JOIN, RemoteCommand.LIVE_PICK -> true
                            RemoteCommand.NEXT, RemoteCommand.PREVIOUS -> entryBefore != null
                            RemoteCommand.PLAY -> stoppedBefore && entryBefore != null
                            else -> entry != null && entry != entryBefore
                        }
                        if (taken) onPlayTaken()
                    }
                    reason
                }
                if (id != null) connection.offer(HostMessage.Answer(id, refusal))
            }
            MessageType.HI -> Unit
            else -> {
                val type = message.stringOrNull("t")
                if (connection.unknownTypes.size < MAX_UNKNOWN_TYPES && connection.unknownTypes.add(type)) {
                    connection.log?.info("remote play: skipping a controller's message of a type this build does not know: $type")
                }
            }
        }
    }

    /**
     * Lists [connection], or answers the `taken` that keeps it out: this device plays on another, or another device's
     * controller is attached.
     */
    private fun attach(connection: Connection): HostMessage.Taken? {
        playingOn.value?.let { return HostMessage.Taken(controller = null, playingOn = it) }
        connections.firstOrNull { !it.sameDevice(connection) }?.let { return HostMessage.Taken(it.controller.name) }
        // Before the newcomer is listed: it gets the snapshot, not the deltas that lead up to it.
        refresh()
        connections += connection
        if (observing == null) observing = scope.launch(playerDispatcher) { observe() }
        connection.offer(snapshot())
        mutableControllers.value = connections.map { it.controller }
        connection.log?.info("remote play: controller connected (${connections.size} now)")
        return null
    }

    /**
     * [connection] is the one its device runs: the device's other connections are stale, and are told `taken` and
     * closed. One that is not stale is another app with the same id, and stops instead of coming back.
     */
    private fun supersede(connection: Connection) {
        for (stale in connections.filter { it !== connection && it.sameDevice(connection) }) {
            stale.log?.info("remote play: the controller runs a newer connection, closing this one")
            stale.offer(HostMessage.Taken(connection.controller.name))
            detach(stale)
        }
    }

    /** This device plays on [device]: every controller is told `taken` and closed. */
    private fun turnAway(device: String) {
        for (connection in connections.toList()) {
            connection.log?.info("remote play: this device plays on another, closing its controller")
            connection.offer(HostMessage.Taken(controller = null, playingOn = device))
            detach(connection)
        }
    }

    private fun detach(connection: Connection) {
        if (!connections.remove(connection)) return
        connection.outbox.close()
        mutableControllers.value = connections.map { it.controller }
        connection.log?.info("remote play: controller left (${connections.size} now)")
        if (connections.isEmpty()) {
            observing?.cancel()
            observing = null
            sentIds = emptyList()
            sentItems = emptyList()
            sentQuality = VideoQualityState.DEFAULT
            sentLive = null
            sentTone = WireTone()
            sentSleep = null
            mintedFor = null
            mintedIds = emptyList()
        }
    }

    private suspend fun observe() = coroutineScope {
        launch { player.queue.collect { refreshQueue() } }
        launch { player.status.collect { refreshPlayback() } }
        launch { player.progress.collect { refreshPlayback() } }
        launch { player.config.map { Triple(it.volume, it.speed, it.pitchFactor) }.distinctUntilChanged().collect { refreshPlayback() } }
        deviceVolume?.let { device -> launch { device.volume.collect { refreshPlayback() } } }
        launch { player.config.map(WireTone::of).distinctUntilChanged().collect { refreshTone() } }
        launch { player.sleepTimerMs.collect { refreshSleep() } }
        launch { player.sleepAfterCurrent.collect { refreshSleep() } }
        launch { player.videoQuality.collect { refreshQuality() } }
        live?.let { host -> launch { host.state.collect { refreshLive() } } }
        launch { player.queueLocked.collect { refreshQueue() } }
        launch { player.orderLock.collect { refreshQueue() } }
        launch { player.rateLocked.collect { refresh() } }
        launch { playingOn.collect { device -> if (device != null) turnAway(device) } }
    }

    private fun refresh() {
        refreshQueue()
        refreshPlayback()
        refreshQuality()
        refreshLive()
        refreshTone()
        refreshSleep()
    }

    private fun refreshTone() {
        val tone = WireTone.of(player.config.value)
        if (tone == sentTone) return
        sentTone = tone
        broadcast(HostMessage.Tone(tone))
    }

    private fun refreshSleep() {
        val now = clockMs()
        val remaining = player.sleepTimerMs.value
        val sleep = when {
            remaining != null -> WireSleep(remaining, now, afterCurrent = false)
            player.sleepAfterCurrent.value -> WireSleep(null, 0L, afterCurrent = true)
            else -> null
        }
        val sent = sentSleep
        val predicted = sent?.remainingAt(now)
        val same = when {
            sleep == null || sent == null -> sleep == sent
            remaining == null -> sent.afterCurrent
            else -> predicted != null && abs(predicted - remaining) <= POSITION_TOLERANCE_MS
        }
        if (same) return
        sentSleep = sleep
        broadcast(HostMessage.Sleep(sleep))
    }

    private fun refreshLive() {
        val state = live?.state?.value
        if (state == sentLive) return
        sentLive = state
        broadcast(HostMessage.Live(state))
    }

    private fun refreshQuality() {
        val quality = player.videoQuality.value
        if (quality == sentQuality) return
        sentQuality = quality
        broadcast(HostMessage.Quality(quality))
    }

    private fun refreshQueue() {
        val queue = player.queue.value
        val ids = entryIds(queue)
        val meta = WireQueueMeta(
            queueId = queue.queueId,
            current = ids.getOrNull(queue.currentIndex),
            loop = queue.loopMode,
            shuffle = queue.shuffle,
            queueLocked = player.queueLocked.value,
            orderLocked = player.orderLock.value != null,
            rateLocked = player.rateLocked.value,
            more = queue.more?.let { more ->
                WireMore(more.totalCount, more.hasMore, more.loading, more.error != null, more.error?.errorCode())
            },
            origin = queue.origin,
        )
        val ops = if (ids === sentIds) emptyList() else diffEntries(sentIds, ids, queue.items)
        if (ops.isEmpty() && meta == sentMeta) return
        sentIds = ids
        sentItems = queue.items
        sentMeta = meta
        broadcast(HostMessage.QueueDelta(++revision, ops, meta))
    }

    private fun refreshPlayback() {
        val now = clockMs()
        val playback = playbackNow(now)
        val sent = sentPlayback
        val tolerance = if (sent.advancing) POSITION_TOLERANCE_MS else PAUSED_POSITION_TOLERANCE_MS
        // A live stream's play-head is its window's, which moves with the clock: only its facts are sent.
        val moved = !playback.live && abs(sent.positionAt(now) - playback.positionMs) > tolerance
        if (sent.sameFacts(playback) && !moved) return
        sentPlayback = playback
        broadcast(HostMessage.PlaybackDelta(++revision, playback))
    }

    private fun playbackNow(now: Long): WirePlayback {
        val status = player.status.value
        val progress = player.progress.value
        val config = player.config.value
        val loading = status.playWhenReady && player.queue.value.currentItem != null
        val name = when (val state = status.state) {
            is PlaybackState.Uninitialized -> if (state.isInitializing || loading) PlaybackStatusName.LOADING else PlaybackStatusName.IDLE
            PlaybackState.Idle -> if (loading) PlaybackStatusName.LOADING else PlaybackStatusName.IDLE
            is PlaybackState.Error -> PlaybackStatusName.ERROR
            is PlaybackState.Prepared -> when {
                state.ended -> PlaybackStatusName.ENDED
                state.buffering -> PlaybackStatusName.BUFFERING
                else -> PlaybackStatusName.READY
            }
        }
        val live = status.live || progress.isLive
        return WirePlayback(
            status = name,
            playing = status.playWhenReady,
            positionMs = progress.positionMs,
            atMs = now,
            speed = if (player.rateLocked.value) 1f else config.speed,
            durationMs = progress.durationMs.takeIf { it > 0L && !live },
            seekable = progress.seekable && !live,
            live = live,
            error = status.error?.let { WireError(it.code, it.canRetry, it.userMessage) },
            volume = config.volume,
            pitch = if (player.rateLocked.value) 1f else config.pitchFactor,
            deviceVolume = deviceVolume?.volume?.value,
        )
    }

    private fun entryIds(queue: QueueState): List<Long> {
        if (queue.entryIds.size == queue.items.size) return queue.entryIds
        if (queue.items !== mintedFor) {
            mintedFor = queue.items
            mintedIds = List(queue.items.size) { --lastMintedId }
        }
        return mintedIds
    }

    private fun currentEntry(): Long? = player.queue.value.let { queue -> entryIds(queue).getOrNull(queue.currentIndex) }

    private fun snapshot() = HostMessage.State(
        revision,
        identity(),
        capabilities,
        sentIds,
        sentItems,
        sentMeta,
        sentPlayback,
        sentQuality,
        sentLive,
        live != null,
        sentTone,
        sentSleep,
        clockMs(),
    )

    private fun broadcast(message: HostMessage) {
        for (connection in connections) connection.offer(message)
    }

    /** Carries [command] out on the player; a [RemoteRefusalReason] when it is not. */
    private fun execute(command: JsonObject): String? {
        val ids = entryIds(player.queue.value)
        fun indexOf(key: String): Int? = command.longOrNull(key)?.let(ids::indexOf)?.takeIf { it >= 0 }
        val station = live?.takeIf { it.state.value != null }
        // A followed station's queue is locked to edits only: its listener may go their own way through it, or leave it.
        val queueLocked = player.queueLocked.value
        val transportLocked = queueLocked && station == null
        when (command.stringOrNull("c")) {
            RemoteCommand.PLAY -> player.play()
            RemoteCommand.PAUSE -> player.pause()
            RemoteCommand.STOP -> player.stop()
            RemoteCommand.SEEK -> {
                if (transportLocked) return RemoteRefusalReason.LOCKED
                val position = command.longOrNull("pos")?.takeIf { it >= 0L } ?: return RemoteRefusalReason.BAD_REQUEST
                val progress = player.progress.value
                if (!progress.seekable || progress.isLive) return RemoteRefusalReason.NOT_SEEKABLE
                if (station?.seekTo(position) != true) player.seekTo(position)
            }
            RemoteCommand.NEXT -> {
                if (transportLocked) return RemoteRefusalReason.LOCKED
                if (station?.skipNext() != true) player.skipNext()
            }
            RemoteCommand.PREVIOUS -> {
                if (transportLocked) return RemoteRefusalReason.LOCKED
                if (station?.skipPrev() != true) player.skipPrev()
            }
            RemoteCommand.JUMP -> {
                if (transportLocked) return RemoteRefusalReason.LOCKED
                val index = indexOf("entry") ?: return RemoteRefusalReason.UNKNOWN_ENTRY
                if (station?.playAt(index) != true) player.playAt(index)
            }
            RemoteCommand.LOOP -> {
                if (player.orderLock.value != null) return RemoteRefusalReason.LOCKED
                val mode = LoopMode.entries.firstOrNull { it.wire == command.stringOrNull("mode") } ?: return RemoteRefusalReason.BAD_REQUEST
                player.setLoopMode(mode)
            }
            RemoteCommand.SHUFFLE -> {
                if (player.orderLock.value != null) return RemoteRefusalReason.LOCKED
                player.setShuffle(command.boolOrNull("on") ?: return RemoteRefusalReason.BAD_REQUEST)
            }
            RemoteCommand.ADD -> {
                if (queueLocked) return RemoteRefusalReason.LOCKED
                val entries = command.objects("entries")
                if (entries.size > MAX_COMMAND_ENTRIES) return RemoteRefusalReason.BAD_REQUEST
                val items = entries.mapNotNull { it.toHostItem() }
                if (items.isEmpty()) return RemoteRefusalReason.UNPLAYABLE
                when (command.stringOrNull("place") ?: AddPlace.END) {
                    AddPlace.END -> player.add(items)
                    AddPlace.NEXT -> player.addToPlayNext(items)
                    AddPlace.HEAD -> player.add(items, at = 0)
                    AddPlace.AFTER -> player.add(items, at = (indexOf("entry") ?: return RemoteRefusalReason.UNKNOWN_ENTRY) + 1)
                    else -> return RemoteRefusalReason.BAD_REQUEST
                }
            }
            RemoteCommand.REMOVE -> {
                if (queueLocked) return RemoteRefusalReason.LOCKED
                val wanted = command.longs("entries") ?: return RemoteRefusalReason.BAD_REQUEST
                val indices = wanted.map(ids::indexOf).filter { it >= 0 }.distinct().sortedDescending()
                if (indices.isEmpty()) return RemoteRefusalReason.UNKNOWN_ENTRY
                indices.forEach(player::removeAt)
            }
            RemoteCommand.MOVE -> {
                if (queueLocked) return RemoteRefusalReason.LOCKED
                val block = command.longs("entries")
                if (block != null) {
                    if (block.size > MAX_COMMAND_ENTRIES) return RemoteRefusalReason.BAD_REQUEST
                    // The player's own order after each move, kept here: its queue may publish later.
                    val order = ids.toMutableList()
                    var anchor = when {
                        command["after"].isAbsent() -> null
                        else -> command.longOrNull("after")?.takeIf { it in order } ?: return RemoteRefusalReason.UNKNOWN_ENTRY
                    }
                    val moving = block.distinct().filter { it in order && it != anchor }
                    if (moving.isEmpty()) return RemoteRefusalReason.UNKNOWN_ENTRY
                    for (id in moving) {
                        val from = order.indexOf(id)
                        val after = anchor?.let(order::indexOf) ?: -1
                        val to = if (from < after) after else after + 1
                        if (from != to) {
                            player.move(from, to)
                            order.add(to, order.removeAt(from))
                        }
                        anchor = id
                    }
                    return null
                }
                val from = indexOf("entry") ?: return RemoteRefusalReason.UNKNOWN_ENTRY
                if (command.stringOrNull("place") == AddPlace.NEXT) {
                    player.moveToPlayNext(from)
                } else {
                    val after = if (command["after"].isAbsent()) -1 else indexOf("after") ?: return RemoteRefusalReason.UNKNOWN_ENTRY
                    if (after == from) return RemoteRefusalReason.BAD_REQUEST
                    player.move(from, if (from < after) after else after + 1)
                }
            }
            RemoteCommand.SET_QUEUE -> {
                if (transportLocked) return RemoteRefusalReason.LOCKED
                return replaceQueue(command)
            }
            RemoteCommand.OFFER -> {
                if (queueLocked) return RemoteRefusalReason.LOCKED
                if (player.queue.value.currentItem != null && player.status.value.playWhenReady) return RemoteRefusalReason.BUSY
                return replaceQueue(command)
            }
            RemoteCommand.CLEAR -> {
                if (transportLocked) return RemoteRefusalReason.LOCKED
                player.clearQueue()
            }
            RemoteCommand.LIVE_JOIN -> {
                val host = live ?: return RemoteRefusalReason.UNKNOWN_COMMAND
                val room = command.stringOrNull("room") ?: return RemoteRefusalReason.BAD_REQUEST
                val playing = player.queue.value.currentItem != null && player.status.value.playWhenReady
                if (command.boolOrNull("ifIdle") == true && playing) return RemoteRefusalReason.BUSY
                if (!host.join(room)) return RemoteRefusalReason.BAD_REQUEST
            }
            RemoteCommand.LIVE_SYNC -> {
                if (live == null) return RemoteRefusalReason.UNKNOWN_COMMAND
                (station ?: return RemoteRefusalReason.NOT_LIVE).sync()
            }
            RemoteCommand.LIVE_PICK -> {
                val host = live ?: return RemoteRefusalReason.UNKNOWN_COMMAND
                val room = command.stringOrNull("room") ?: return RemoteRefusalReason.BAD_REQUEST
                val video = command.objectOrNull("video")
                val track = RemoteLiveTrack(
                    videoId = video?.stringOrNull("videoId")?.takeIf { it.isNotEmpty() } ?: return RemoteRefusalReason.BAD_REQUEST,
                    title = video.stringOrNull("title") ?: "",
                    channel = video.stringOrNull("channel") ?: "",
                    durationMs = video.longOrNull("durationMs") ?: 0L,
                )
                if (!host.pick(room, track)) return RemoteRefusalReason.BAD_REQUEST
            }
            RemoteCommand.LOAD_MORE -> player.loadMore()
            RemoteCommand.VOLUME -> {
                val volume = command.doubleOrNull("value")?.takeIf { it in 0.0..1.0 } ?: return RemoteRefusalReason.BAD_REQUEST
                player.volume = volume.toFloat()
            }
            RemoteCommand.DEVICE_VOLUME -> {
                val device = deviceVolume ?: return RemoteRefusalReason.UNKNOWN_COMMAND
                val value = command.longOrNull("value")?.takeIf { it in 0..device.volume.value.max } ?: return RemoteRefusalReason.BAD_REQUEST
                device.set(value.toInt())
            }
            RemoteCommand.QUALITY -> {
                val quality = command.stringOrNull("value") ?: return RemoteRefusalReason.BAD_REQUEST
                val offered = quality == VideoQualityState.AUTO || quality == VideoQualityState.AUDIO_ONLY ||
                    player.videoQuality.value.options.any { it.quality == quality }
                if (!offered) return RemoteRefusalReason.BAD_REQUEST
                player.selectVideoQuality(quality)
            }
            RemoteCommand.SPEED -> {
                if (player.rateLocked.value) return RemoteRefusalReason.LOCKED
                val speed = command.doubleOrNull("value")?.takeIf { it in 0.25..4.0 } ?: return RemoteRefusalReason.BAD_REQUEST
                player.speed = speed.toFloat()
            }
            RemoteCommand.PITCH -> {
                if (player.rateLocked.value) return RemoteRefusalReason.LOCKED
                val pitch = command.doubleOrNull("value")?.takeIf { it in 0.5..2.0 } ?: return RemoteRefusalReason.BAD_REQUEST
                player.setPitch(pitch.toFloat())
            }
            RemoteCommand.TONE -> return applyTone(command)
            RemoteCommand.SLEEP -> {
                if (command["ms"].isAbsent()) {
                    player.setSleepTimer(null)
                } else {
                    val duration = command.longOrNull("ms")?.takeIf { it in 1L..WireSleep.MAX_MS } ?: return RemoteRefusalReason.BAD_REQUEST
                    player.setSleepTimer(duration)
                }
            }
            RemoteCommand.SLEEP_AFTER_CURRENT -> player.setSleepAfterCurrent(command.boolOrNull("on") ?: return RemoteRefusalReason.BAD_REQUEST)
            else -> return RemoteRefusalReason.UNKNOWN_COMMAND
        }
        return null
    }

    /** Sets what a `tone` command carries, nothing when any of it is out of range; the refusal reason then. */
    private fun applyTone(command: JsonObject): String? {
        fun level(key: String, range: ClosedFloatingPointRange<Double>): Float? = command.doubleOrNull(key)?.takeIf { it in range }?.toFloat()
        val eq = command["eq"]
        val bands = when {
            eq.isAbsent() -> null
            eq !is JsonArray || eq.size != WireTone.EQ_BANDS -> return RemoteRefusalReason.BAD_REQUEST
            else -> eq.map { band ->
                if (band is JsonNull) null else (band as? JsonPrimitive)?.doubleOrNull?.takeIf { it in WireTone.GAIN_DB }?.toFloat() ?: return RemoteRefusalReason.BAD_REQUEST
            }
        }
        val bass = if (command["bass"].isAbsent()) null else level("bass", WireTone.GAIN_DB) ?: return RemoteRefusalReason.BAD_REQUEST
        val virtualizer = if (command["virtualizer"].isAbsent()) null else level("virtualizer", WireTone.VIRTUALIZER) ?: return RemoteRefusalReason.BAD_REQUEST
        val preamp = if (command["preamp"].isAbsent()) null else level("preamp", WireTone.GAIN_DB) ?: return RemoteRefusalReason.BAD_REQUEST
        if (bands == null && bass == null && virtualizer == null && preamp == null) return RemoteRefusalReason.BAD_REQUEST
        if (bands != null && bands.any { it != null }) {
            val current = player.config.value.eqBands
            player.setEqBands(List(WireTone.EQ_BANDS) { bands[it] ?: current.getOrElse(it) { 0f } })
        }
        bass?.let(player::setBassBoost)
        virtualizer?.let(player::setVirtualizer)
        preamp?.let(player::setPreamp)
        return null
    }

    /** The player's queue becomes the command's entries; the refusal reason when it cannot. */
    private fun replaceQueue(command: JsonObject): String? {
        val entries = command.objects("entries")
        if (entries.size > MAX_COMMAND_ENTRIES) return RemoteRefusalReason.BAD_REQUEST
        val start = command.intOrNull("start") ?: 0
        val items = ArrayList<PlayableItem>(entries.size)
        var playIndex = 0
        var startKept = false
        entries.forEachIndexed { index, entry ->
            if (index == start) playIndex = items.size
            entry.toHostItem()?.let { item ->
                if (index == start) startKept = true
                items += item
            }
        }
        if (items.isEmpty()) return RemoteRefusalReason.UNPLAYABLE
        val index = playIndex.coerceAtMost(items.lastIndex)
        val source = command.stringOrNull("source")?.let { token -> queueSource?.invoke(token, items) }
        val origin = originOf(command.stringOrNull("origin"))
        val keep = command.longOrNull("keep")
        if (startKept && keep != null && keep == currentEntry()) {
            player.setQueueAround(items, index, source, origin)
            return null
        }
        player.setQueue(
            items = items,
            playIndex = index,
            startPositionMs = command.longOrNull("pos")?.coerceAtLeast(0L) ?: 0L,
            playWhenReady = command.boolOrNull("play") ?: true,
            queueId = command.stringOrNull("queueId"),
            source = source,
            origin = origin,
        )
        return null
    }

    companion object {
        /** How long a peer has to say hello and seal its first message. */
        const val HANDSHAKE_TIMEOUT_MS = 5_000L

        /** How far the play-head may leave what the last facts predict before new facts are sent. */
        const val POSITION_TOLERANCE_MS = 1_000L
        private const val PAUSED_POSITION_TOLERANCE_MS = 50L
        private const val OUTBOX_CAPACITY = 1024

        /** Well above what one document of a controller's commands makes this end answer ([ControllerSession]). */
        private const val MAX_BATCH = 256
        private const val MAX_UNKNOWN_TYPES = 16
        internal const val MAX_COMMAND_ENTRIES = 5_000
    }
}

/** What a host sends, encoded off the player's thread by the connection's writer. */
internal sealed interface HostMessage {
    fun encode(): String

    class State(
        private val revision: Long,
        private val device: RemoteDeviceIdentity,
        private val capabilities: Set<String>,
        private val ids: List<Long>,
        private val items: List<PlayableItem>,
        private val meta: WireQueueMeta,
        private val playback: WirePlayback,
        private val quality: VideoQualityState,
        private val live: RemoteLiveState?,
        private val reportsLive: Boolean,
        private val tone: WireTone,
        private val sleep: WireSleep?,
        private val now: Long,
    ) : HostMessage {
        override fun encode(): String = buildJsonObject {
            put("t", MessageType.STATE)
            put("rev", revision)
            put("now", now)
            put("caps", RemoteCapability.toJson(capabilities))
            put(
                "device",
                buildJsonObject {
                    put("name", device.name)
                    put("kind", device.kind)
                },
            )
            put(
                "queue",
                buildJsonObject {
                    meta.writeTo(this)
                    put("entries", buildJsonArray { ids.forEachIndexed { index, id -> add(hostEntryJson(id, items[index])) } })
                },
            )
            put("playback", playback.toJson())
            put("quality", quality.toJson())
            if (reportsLive) put("live", live?.toJson() ?: JsonNull)
            put("tone", tone.toJson())
            put("sleep", sleep?.toJson() ?: JsonNull)
        }.toString()
    }

    /** As [Quality]: the whole of it, outside the revisions. */
    class Tone(private val tone: WireTone) : HostMessage {
        override fun encode(): String = buildJsonObject {
            put("t", MessageType.TONE)
            put("tone", tone.toJson())
        }.toString()
    }

    /** As [Quality]: the whole of it, outside the revisions. Null once neither sleep is armed. */
    class Sleep(private val sleep: WireSleep?) : HostMessage {
        override fun encode(): String = buildJsonObject {
            put("t", MessageType.SLEEP)
            put("sleep", sleep?.toJson() ?: JsonNull)
        }.toString()
    }

    /** As [Quality]: the whole of it, outside the revisions. Null once no station is followed. */
    class Live(private val live: RemoteLiveState?) : HostMessage {
        override fun encode(): String = buildJsonObject {
            put("t", MessageType.LIVE)
            put("live", live?.toJson() ?: JsonNull)
        }.toString()
    }

    /** The whole of it each time, outside the revisions: a controller that does not know it loses nothing. */
    class Quality(private val quality: VideoQualityState) : HostMessage {
        override fun encode(): String = buildJsonObject {
            put("t", MessageType.QUALITY)
            put("quality", quality.toJson())
        }.toString()
    }

    class QueueDelta(private val revision: Long, private val ops: List<QueueOp>, private val meta: WireQueueMeta) : HostMessage {
        override fun encode(): String = buildJsonObject {
            put("t", MessageType.QUEUE)
            put("rev", revision)
            put("queue", buildJsonObject { meta.writeTo(this) })
            if (ops.isNotEmpty()) put("ops", buildJsonArray { ops.forEach { add(it.toJson()) } })
        }.toString()
    }

    class PlaybackDelta(private val revision: Long, private val playback: WirePlayback) : HostMessage {
        override fun encode(): String = buildJsonObject {
            put("t", MessageType.PLAYBACK)
            put("rev", revision)
            put("playback", playback.toJson())
        }.toString()
    }

    /** [id] and [sentAt] are the ping's own, echoed as they came. */
    class Pong(private val id: JsonElement?, private val sentAt: JsonElement?, private val now: Long) : HostMessage {
        override fun encode(): String = buildJsonObject {
            put("t", MessageType.PONG)
            put("id", id ?: JsonNull)
            put("t0", sentAt ?: JsonNull)
            put("now", now)
        }.toString()
    }

    /** [controller] is the name the controlling device gave; [playingOn] the device this one plays on, when that is why. */
    class Taken(val controller: String?, val playingOn: String? = null) : HostMessage {
        override fun encode(): String = buildJsonObject {
            put("t", MessageType.TAKEN)
            put("by", controller)
            playingOn?.let { put("on", it) }
        }.toString()
    }

    class Answer(private val id: Long, private val refusal: String?) : HostMessage {
        override fun encode(): String = buildJsonObject {
            put("t", if (refusal == null) MessageType.ACK else MessageType.REFUSAL)
            put("id", id)
            refusal?.let { put("reason", it) }
        }.toString()
    }
}
