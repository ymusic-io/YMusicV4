package io.ymusic.remoteplay

import kmpcommon.log.Logger
import kmpcommon.log.info
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okio.ByteString
import okio.IOException
import projectcommon.json.longOrNull
import projectcommon.json.objectOrNull
import projectcommon.json.objects
import projectcommon.json.stringOrNull
import kotlin.concurrent.Volatile
import kotlin.math.abs
import kotlin.math.max

/**
 * The host turned this device away: another one, [controller] by its own name, controls it, or the host plays on
 * another device itself, [playingOn].
 */
internal class RemoteDeviceTakenException(val controller: String?, val playingOn: String? = null) :
    IOException(if (playingOn != null) "the host plays on another device" else "another device controls the host")

/**
 * One connection of this device, as the controller, to a host: made by [handshake] (hello, this device's first
 * sealed message) and [Handshake.firstState] (the host's first `state`), then [run] feeds a [RemotePlayer] from it
 * and sends its commands.
 */
internal class ControllerSession private constructor(
    private val channel: SecureChannel,
    val transport: RemoteTransport,
    private val log: Logger?,
    private val clockMs: () -> Long,
    private val firstState: JsonObject,
    /** What came in one document with [firstState], after it. */
    private val firstDeltas: List<JsonObject>,
    private val firstStateAt: Long,
) {
    private sealed interface Outgoing

    private class Command(val name: String, val arguments: JsonObject, val answer: CompletableDeferred<String?>?) : Outgoing

    /** A message that needs nothing more: a `sync`. */
    private class Ready(val message: String) : Outgoing

    private class Ping(val id: Long) : Outgoing

    /** A command of a kind that has [waiting] ones was answered: those may go now. */
    private data object Release : Outgoing

    /** Everything this end sends after its `hi`, for its one writer: the reader and the pinger never wait on the pipe. */
    private val outbox = Channel<Outgoing>(Channel.UNLIMITED)
    private val pendingLock = Mutex()
    private val pending = HashMap<Long, Command>()

    /** Each [LATEST_WINS] kind's commands made while one of it is unanswered, merged, in the order last made. */
    private val waiting = LinkedHashMap<String, Command>()
    private var lastCommandId = 0L

    @Volatile
    private var lastHeardAt = firstStateAt

    private var revision = 0L
    private var entries = RemoteEntries.EMPTY

    /** A delta was missed: the ones that follow are skipped until the `state` asked for arrives. */
    private var awaitingState = false
    private val clock = ClockOffset()

    /** Message types of the host this build does not know, each logged once. */
    private val unknownTypes = HashSet<String?>()

    /** What the host said it can do, in its first `state`. */
    val capabilities: Set<String> = RemoteCapability.of(firstState)

    /**
     * Queues [name] for the host. A refusal comes back through [RemotePlayer.onRefused]; [answer], when given,
     * completes with the refusal's reason, or null once the host carried the command out.
     */
    fun command(name: String, arguments: JsonObjectBuilder.() -> Unit, answer: CompletableDeferred<String?>? = null) {
        outbox.trySend(Command(name, buildJsonObject(arguments), answer))
    }

    fun close() = channel.close()

    /**
     * Runs until the host ends the connection; fails with an `IOException` when it breaks or falls silent, a
     * [RemoteDeviceTakenException] when a newer connection of this device's id replaced this one or the host started
     * playing on another device.
     */
    suspend fun run(player: RemotePlayer) {
        try {
            coroutineScope {
                applyState(player, firstState, firstStateAt)
                for (message in firstDeltas) handle(player, message, firstStateAt)
                val writer = launch { channel.sendAll(outbox, if (RemoteCapability.BATCH in capabilities) MAX_BATCH else 1, ::encode) }
                val pinger = launch {
                    var id = 0L
                    repeat(CLOCK_BURST) {
                        outbox.trySend(Ping(++id))
                        delay(CLOCK_BURST_GAP_MS)
                    }
                    while (true) {
                        delay(PING_INTERVAL_MS)
                        if (clockMs() - lastHeardAt > SILENCE_MS) throw IOException("the device has been silent for $SILENCE_MS ms")
                        outbox.trySend(Ping(++id))
                    }
                }
                while (true) {
                    val document = channel.receive() ?: break
                    val now = clockMs()
                    lastHeardAt = now
                    val messages = try {
                        SecureChannel.messagesOf(document)
                    } catch (e: IllegalArgumentException) {
                        log?.log(Logger.Level.WARN, "remote play: a message is not JSON", e)
                        continue
                    }
                    for (message in messages) handle(player, message, now)
                }
                writer.cancel()
                pinger.cancel()
            }
        } finally {
            channel.close()
            player.onDisconnected(this)
        }
    }

    /**
     * What the writer sends for [item], in order: nothing for a command that waits behind one of its kind
     * ([LATEST_WINS]), merged into the one already waiting ([mergeArguments]). Any other command first sends what
     * waits, so nothing overtakes a command made before it.
     */
    private suspend fun encode(item: Outgoing): List<String> = when (item) {
        is Ready -> listOf(item.message)
        is Ping -> listOf(
            buildJsonObject {
                put("t", MessageType.PING)
                put("id", item.id)
                put("t0", clockMs())
            }.toString(),
        )
        Release -> pendingLock.withLock { sendWaiting(all = false) }
        is Command -> pendingLock.withLock {
            if (item.name in LATEST_WINS) {
                val merged = waiting.remove(item.name)?.let { Command(item.name, mergeArguments(it.arguments, item.arguments), item.answer) } ?: item
                if (pending.values.any { it.name == item.name }) {
                    waiting[item.name] = merged
                    emptyList()
                } else {
                    listOf(numbered(merged))
                }
            } else {
                sendWaiting(all = true) + numbered(item)
            }
        }
    }

    /** Under [pendingLock]: the [waiting] commands whose kind has none unanswered, or [all] of them, in the order made. */
    private fun sendWaiting(all: Boolean): List<String> {
        val messages = ArrayList<String>()
        val held = waiting.values.iterator()
        while (held.hasNext()) {
            val command = held.next()
            if (all || pending.values.none { it.name == command.name }) {
                held.remove()
                messages += numbered(command)
            }
        }
        return messages
    }

    /** Under [pendingLock]: [command] gets its id and waits for its answer. */
    private fun numbered(command: Command): String {
        val id = ++lastCommandId
        pending[id] = command
        return commandMessage(id, command)
    }

    private suspend fun handle(player: RemotePlayer, message: JsonObject, now: Long) {
        when (message.stringOrNull("t")) {
            MessageType.STATE -> applyState(player, message, now)
            MessageType.QUEUE -> if (nextRevision(message)) {
                val meta = message.objectOrNull("queue")
                val next = entries.apply(message.objects("ops"))
                if (meta == null || next == null) {
                    log?.log(Logger.Level.WARN, "remote play: a queue delta does not apply, asking for the state")
                    resync()
                } else {
                    entries = next
                    player.onQueue(next, WireQueueMeta.of(meta))
                }
            }
            MessageType.PLAYBACK -> if (nextRevision(message)) {
                message.objectOrNull("playback")?.let { player.onPlayback(WirePlayback.of(it)) }
            }
            MessageType.QUALITY -> player.onQuality(qualityOf(message.objectOrNull("quality")))
            MessageType.LIVE -> player.onLive(liveOf(message.objectOrNull("live")))
            MessageType.TONE -> player.onTone(WireTone.of(message.objectOrNull("tone")))
            MessageType.SLEEP -> player.onSleep(WireSleep.of(message.objectOrNull("sleep")))
            MessageType.PONG -> {
                val sentAt = message.longOrNull("t0") ?: return
                val hostNow = message.longOrNull("now") ?: return
                clock.sample(hostNow, sentAt, now)
                player.onClock(clock.offsetMs)
            }
            MessageType.ACK -> {
                val id = message.longOrNull("id") ?: return
                answered(id)?.answer?.complete(null)
            }
            MessageType.TAKEN -> throw takenBy(message)
            MessageType.REFUSAL -> {
                val id = message.longOrNull("id") ?: return
                val command = answered(id) ?: return
                val reason = message.stringOrNull("reason") ?: RemoteRefusalReason.FAILED
                command.answer?.complete(reason)
                player.onRefused(command.name, reason)
            }
            else -> {
                val type = message.stringOrNull("t")
                if (unknownTypes.size < MAX_UNKNOWN_TYPES && unknownTypes.add(type)) {
                    log?.info("remote play: skipping the device's message of a type this build does not know: $type")
                }
            }
        }
    }

    private fun commandMessage(id: Long, command: Command): String = buildJsonObject {
        put("t", MessageType.COMMAND)
        put("id", id)
        put("c", command.name)
        command.arguments.forEach { (key, value) -> put(key, value) }
    }.toString()

    /** The command [id] answers; one of its kind that waited behind it goes next ([Release]). */
    private suspend fun answered(id: Long): Command? = pendingLock.withLock {
        pending.remove(id)?.also { done -> if (done.name in waiting) outbox.trySend(Release) }
    }

    /** Whether [delta] is the one after the last applied; a gap asks for the state again. */
    private fun nextRevision(delta: JsonObject): Boolean {
        if (awaitingState) return false
        val rev = delta.longOrNull("rev")
        if (rev == revision + 1) {
            revision = rev
            return true
        }
        log?.log(Logger.Level.WARN, "remote play: delta $rev after $revision, asking for the state")
        resync()
        return false
    }

    private fun resync() {
        awaitingState = true
        outbox.trySend(Ready(buildJsonObject { put("t", MessageType.SYNC) }.toString()))
    }

    private fun applyState(player: RemotePlayer, state: JsonObject, receivedAt: Long) {
        awaitingState = false
        revision = state.longOrNull("rev") ?: 0L
        val queue = state.objectOrNull("queue") ?: JsonObject(emptyMap())
        entries = RemoteEntries.of(queue.objects("entries"))
        state.longOrNull("now")?.let { clock.seed(it - receivedAt) }
        val device = state.objectOrNull("device")
        player.onState(
            session = this,
            device = RemoteDeviceIdentity(device?.stringOrNull("name") ?: "", device?.stringOrNull("kind") ?: ""),
            entries = entries,
            meta = WireQueueMeta.of(queue),
            playback = state.objectOrNull("playback")?.let(WirePlayback::of) ?: WirePlayback(),
            clockOffsetMs = clock.offsetMs,
            capabilities = capabilities,
            tone = WireTone.of(state.objectOrNull("tone")),
            sleep = WireSleep.of(state.objectOrNull("sleep")),
        )
        player.onQuality(qualityOf(state.objectOrNull("quality")))
        player.onLive(liveOf(state.objectOrNull("live")))
    }

    companion object {
        const val PING_INTERVAL_MS = 10_000L
        const val SILENCE_MS = 25_000L

        /**
         * Commands a dragged slider makes many of: one is on its way at a time and only the newest of each field made
         * meanwhile follows it, so a drag costs the relay's frame allowance a few frames, not hundreds.
         */
        private val LATEST_WINS = setOf(RemoteCommand.SEEK, RemoteCommand.VOLUME, RemoteCommand.SPEED, RemoteCommand.PITCH, RemoteCommand.TONE, RemoteCommand.DEVICE_VOLUME)

        /** Few enough that the host's answers to one document never outrun its own writer. */
        private const val MAX_BATCH = 16
        private const val MAX_UNKNOWN_TYPES = 16
        private const val CLOCK_BURST = 3
        private const val CLOCK_BURST_GAP_MS = 250L

        /**
         * How long the host's first `state` may take once the `hi` is out: the largest document a peer accepts at the
         * relay budget's byte rate, so a queue of any length gets through the relay.
         */
        const val FIRST_STATE_TIMEOUT_MS = SecureChannel.MAX_MESSAGE_BYTES * 1_000 / RelayBudget.BYTES_PER_SECOND

        /**
         * The controller's handshake over [pipe]: hello, then a sealed `hi` naming this device ([name], [id]). Fails
         * with an `IOException`; the caller bounds the wait and closes [pipe] when it fails.
         */
        suspend fun handshake(pipe: BytePipe, key: ByteString, name: String?, id: String?): Handshake {
            val channel = SecureChannel.open(pipe, key, Role.Controller)
            channel.send(
                buildJsonObject {
                    put("t", MessageType.HI)
                    put("name", name)
                    put("id", id)
                    put("caps", RemoteCapability.toJson(RemoteCapability.OF_CONTROLLER))
                }.toString(),
            )
            return Handshake(channel)
        }

        private fun takenBy(taken: JsonObject) = RemoteDeviceTakenException(taken.deviceName("by"), taken.deviceName("on"))

        private fun JsonObject.deviceName(key: String) = stringOrNull(key)?.let { remoteDeviceName(it, fallback = "") }?.ifEmpty { null }
    }

    /** A connection whose hellos and `hi` are through, before the host's first `state`. */
    class Handshake internal constructor(private val channel: SecureChannel) {
        /**
         * The session, once the host's first `state` came, which proves the host holds the key. Fails with an
         * `IOException`, a [RemoteDeviceTakenException] when another device controls the host or the host plays on
         * another; the caller bounds the wait ([FIRST_STATE_TIMEOUT_MS]) and closes the pipe when it fails.
         */
        suspend fun firstState(transport: RemoteTransport, log: Logger?, clockMs: () -> Long): ControllerSession {
            while (true) {
                val document = channel.receive() ?: throw RemotePlayProtocolException("closed before the first state")
                val messages = try {
                    SecureChannel.messagesOf(document)
                } catch (e: IllegalArgumentException) {
                    throw RemotePlayProtocolException("the host's first message is not JSON: ${e.message}")
                }
                val state = messages.indexOfFirst { it.stringOrNull("t") == MessageType.STATE }
                if (state >= 0) {
                    return ControllerSession(channel, transport, log, clockMs, messages[state], messages.drop(state + 1), clockMs())
                }
                messages.firstOrNull { it.stringOrNull("t") == MessageType.TAKEN }?.let { throw takenBy(it) }
            }
        }
    }
}

/**
 * The host's clock minus this device's, from ping round trips: each `pong` is a sample, and the offset is that of
 * the quickest round trip among the last [KEPT]. A sample far from it means one clock stood still (this device
 * slept) and starts over.
 */
internal class ClockOffset {
    private class Sample(val offsetMs: Long, val roundTripMs: Long)

    private val samples = ArrayList<Sample>()
    private var seedMs = 0L

    val offsetMs: Long get() = samples.minByOrNull { it.roundTripMs }?.offsetMs ?: seedMs

    /** What the first `state` suggests, late by its one-way trip; used until the first sample. */
    fun seed(offsetMs: Long) {
        seedMs = offsetMs
    }

    fun sample(hostNowMs: Long, sentAtMs: Long, receivedAtMs: Long) {
        val roundTrip = (receivedAtMs - sentAtMs).coerceAtLeast(0L)
        val offset = hostNowMs + roundTrip / 2 - receivedAtMs
        val best = samples.minByOrNull { it.roundTripMs }
        if (best != null && abs(offset - best.offsetMs) > max(JUMP_MS, best.roundTripMs + roundTrip)) samples.clear()
        samples += Sample(offset, roundTrip)
        if (samples.size > KEPT) samples.removeAt(0)
    }

    private companion object {
        const val KEPT = 6
        const val JUMP_MS = 500L
    }
}
