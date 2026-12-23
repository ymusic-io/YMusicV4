package io.ymusic.remoteplay

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okio.Buffer
import okio.ByteString
import okio.ByteString.Companion.decodeBase64
import okio.ByteString.Companion.encodeUtf8
import okio.ByteString.Companion.toByteString
import okio.Deflater
import okio.DeflaterSink
import okio.IOException
import okio.Inflater
import okio.InflaterSource
import okio.use
import projectcommon.json.intOrNull
import projectcommon.json.stringOrNull

/** Which end of a connection this device is: the phone commands, the TV or desktop plays. */
internal enum class Role(val wire: String) {
    Controller("controller"),
    Host("host"),
}

/** The peer broke the frame layer: no hello, the wrong role, a bad public key, a frame that does not open. The pipe is closed. */
open class RemotePlayProtocolException(message: String) : IOException(message)

/** Which of two devices has to update before they can speak: they share no wire version. */
enum class RemoteVersionGap {
    /** The other device's newest version is older than the oldest this build still speaks. */
    PeerTooOld,

    /** This build's newest version is older than the oldest the other device still speaks. */
    ThisTooOld,
}

/** The two hellos name no wire version both ends speak. Both ends see it, and both close the pipe. */
class RemoteVersionException(val gap: RemoteVersionGap, detail: String) : RemotePlayProtocolException(detail)

/**
 * One direction's frames under its two keys. A frame is `type ‖ ciphertext ‖ tag`: the plaintext XORed with
 * the keystream `HMAC-SHA256(encKey, counter₆₄ ‖ block₃₂)`, and the first [TAG_BYTES] of
 * `HMAC-SHA256(macKey, type ‖ counter₆₄ ‖ ciphertext)`. The counter starts at 0, goes up by one per frame and
 * never travels: a lost, repeated or reordered frame fails its tag.
 */
internal class FrameCipher(private val encKey: ByteString, private val macKey: ByteString) {
    private var counter = 0L

    fun seal(type: Byte, plaintext: ByteString): ByteString {
        val ciphertext = keystreamXor(plaintext)
        val tag = tag(type, ciphertext)
        counter++
        return Buffer().writeByte(type.toInt()).write(ciphertext).write(tag).readByteString()
    }

    /** The plaintext of [frame], or null when its tag is wrong for this direction's next counter. */
    fun open(frame: ByteString): ByteString? {
        if (frame.size < 1 + TAG_BYTES) return null
        val ciphertext = frame.substring(1, frame.size - TAG_BYTES)
        val expected = tag(frame[0], ciphertext)
        var difference = 0
        for (index in 0 until TAG_BYTES) {
            difference = difference or (expected[index].toInt() xor frame[frame.size - TAG_BYTES + index].toInt())
        }
        if (difference != 0) return null
        val plaintext = keystreamXor(ciphertext)
        counter++
        return plaintext
    }

    private fun tag(type: Byte, ciphertext: ByteString): ByteString =
        Buffer().writeByte(type.toInt()).writeLong(counter).write(ciphertext).hmacSha256(macKey).substring(0, TAG_BYTES)

    private fun keystreamXor(data: ByteString): ByteString {
        val bytes = data.toByteArray()
        val block = Buffer()
        var offset = 0
        var blockIndex = 0
        while (offset < bytes.size) {
            val keystream = block.writeLong(counter).writeInt(blockIndex).hmacSha256(encKey)
            block.clear()
            val count = minOf(keystream.size, bytes.size - offset)
            for (index in 0 until count) {
                bytes[offset + index] = (bytes[offset + index].toInt() xor keystream[index].toInt()).toByte()
            }
            offset += count
            blockIndex++
        }
        return bytes.toByteString()
    }

    companion object {
        const val TAG_BYTES = 16
    }
}

/**
 * The sealed message channel over a [BytePipe], after the handshake ([open]). What is sealed is a UTF-8 JSON
 * document behind one byte that says how it is packed ([PACK_PLAIN], [PACK_DEFLATE]): one message (an object) or
 * several in order (an array of them, [messagesOf]). One longer than [CHUNK_BYTES] travels as several frames, every
 * one but the last marked [TYPE_SEALED_MORE]. A frame that does not open ends the channel.
 */
internal class SecureChannel private constructor(
    private val pipe: BytePipe,
    private val sendCipher: FrameCipher,
    private val receiveCipher: FrameCipher,
    /** The wire version the session runs at: the highest both hellos speak. */
    val version: Int,
) {
    private val sendLock = Mutex()

    suspend fun send(message: String) = withContext(Dispatchers.Default) {
        val bytes = pack(message)
        // One message's frames stay together and in counter order.
        sendLock.withLock {
            var offset = 0
            do {
                val end = minOf(bytes.size, offset + CHUNK_BYTES)
                val type = if (end < bytes.size) TYPE_SEALED_MORE else TYPE_SEALED
                pipe.write(sendCipher.seal(type, bytes.substring(offset, end)))
                offset = end
            } while (offset < bytes.size)
        }
    }

    /**
     * Sends what [outbox] holds until it closes, failing with what closed it. Everything waiting when a send ends
     * goes out as one document of at most [maxBatch] messages, so a pipe that makes its sender wait ([RelayBudget])
     * carries fewer, fuller frames. [encode] is asked once per item, in order, for the messages it sends, none or several.
     */
    suspend fun <T> sendAll(outbox: ReceiveChannel<T>, maxBatch: Int, encode: suspend (T) -> List<String>) {
        val ready = ArrayDeque<String>()
        while (true) {
            val batch = ArrayList<String>()
            var size = 0
            while (batch.size < maxBatch) {
                val message = ready.firstOrNull()
                if (message == null) {
                    val next = if (batch.isEmpty()) outbox.receiveCatching() else outbox.tryReceive()
                    next.exceptionOrNull()?.let { throw it }
                    if (next.isClosed && batch.isEmpty()) return
                    ready += encode(next.getOrNull() ?: break)
                    continue
                }
                if (batch.isNotEmpty() && size + message.length > MAX_BATCH_CHARS) break
                batch += ready.removeFirst()
                size += message.length
            }
            if (batch.isNotEmpty()) send(if (batch.size == 1) batch[0] else batch.joinToString(",", "[", "]"))
        }
    }

    /** The next document ([messagesOf]); null once the peer ended the pipe. */
    suspend fun receive(): String? {
        val message = Buffer()
        while (true) {
            val frame = pipe.read() ?: return null
            val type = if (frame.size > 0) frame[0] else 0
            if (type != TYPE_SEALED && type != TYPE_SEALED_MORE) {
                throw RemotePlayProtocolException("unexpected frame type $type in a session")
            }
            val plaintext = withContext(Dispatchers.Default) { receiveCipher.open(frame) }
                ?: throw RemotePlayProtocolException("a frame did not open")
            message.write(plaintext)
            if (message.size > MAX_MESSAGE_BYTES) throw RemotePlayProtocolException("message over $MAX_MESSAGE_BYTES bytes")
            if (type == TYPE_SEALED) return withContext(Dispatchers.Default) { unpack(message) }
        }
    }

    fun close() = pipe.close()

    companion object {
        /**
         * The newest wire version this build speaks: the generation of the frames, the key derivation and the sealing.
         * It goes up only for a change an older peer cannot parse at all; features are capabilities
         * ([RemoteCapability]), never versions.
         */
        const val VERSION = 1

        /** The oldest wire version this build still speaks. */
        const val MIN_VERSION = 1

        /** What separates this build from a peer speaking [peerMin]..[peerVersion]; null when they share a version. */
        fun versionGap(peerVersion: Int, peerMin: Int): RemoteVersionGap? = when {
            peerVersion < MIN_VERSION -> RemoteVersionGap.PeerTooOld
            peerMin > VERSION -> RemoteVersionGap.ThisTooOld
            else -> null
        }

        const val TYPE_HELLO: Byte = 1
        const val TYPE_SEALED: Byte = 2
        const val TYPE_SEALED_MORE: Byte = 3

        const val NONCE_BYTES = 16
        const val KEY_BYTES = 32

        /** The plaintext one frame carries at most; half the pipe's frame limit. */
        const val CHUNK_BYTES = 128 * 1024
        const val MAX_MESSAGE_BYTES = 16L * 1024 * 1024

        const val PACK_PLAIN = 0
        const val PACK_DEFLATE = 1

        /** A batch stops growing here, far under [MAX_MESSAGE_BYTES]; a single message may be longer. */
        private const val MAX_BATCH_CHARS = 256 * 1024

        /**
         * The messages of one sealed document, in order: itself when it is an object, its objects when it is an
         * array. Throws `IllegalArgumentException` when it is not JSON.
         */
        internal fun messagesOf(document: String): List<JsonObject> = when (val json = Json.parseToJsonElement(document)) {
            is JsonObject -> listOf(json)
            is JsonArray -> json.filterIsInstance<JsonObject>()
            else -> emptyList()
        }

        /** A shorter message gains nothing from deflate. */
        private const val DEFLATE_FROM_BYTES = 512L
        private const val DEFLATE_LEVEL = 6

        /** [message] as it is sealed: raw DEFLATE (RFC 1951) when that is the smaller form. */
        internal fun pack(message: String): ByteString {
            val json = Buffer().writeUtf8(message)
            if (json.size >= DEFLATE_FROM_BYTES) {
                val deflated = Buffer().writeByte(PACK_DEFLATE)
                DeflaterSink(deflated, Deflater(DEFLATE_LEVEL, true)).use { it.write(json.copy(), json.size) }
                if (deflated.size < json.size) return deflated.readByteString()
            }
            return Buffer().writeByte(PACK_PLAIN).also { it.writeAll(json) }.readByteString()
        }

        internal fun unpack(packed: Buffer): String {
            if (packed.exhausted()) throw RemotePlayProtocolException("empty message")
            return when (val packing = packed.readByte().toInt()) {
                PACK_PLAIN -> packed.readUtf8()
                PACK_DEFLATE -> {
                    val json = Buffer()
                    try {
                        InflaterSource(packed, Inflater(true)).use { source ->
                            while (source.read(json, INFLATE_STEP_BYTES) != -1L) {
                                if (json.size > MAX_MESSAGE_BYTES) throw RemotePlayProtocolException("message over $MAX_MESSAGE_BYTES bytes")
                            }
                        }
                    } catch (e: RemotePlayProtocolException) {
                        throw e
                    } catch (e: IOException) {
                        throw RemotePlayProtocolException("a message did not inflate: ${e.message}")
                    }
                    json.readUtf8()
                }
                else -> throw RemotePlayProtocolException("unknown message packing $packing")
            }
        }

        private const val INFLATE_STEP_BYTES = 64L * 1024

        /** Sealed frames of an earlier session that may still arrive before the peer's hello on a relay. */
        private const val MAX_STALE_FRAMES = 64

        private const val KEY_LABEL = "ymusic remote-play v1"

        /**
         * The handshake: sends this end's clear hello (a nonce and a fresh P-256 public key), waits for the peer's,
         * and derives the two directions' keys from the ECDH secret, [key], and both hellos whole, so a hello changed
         * on the way leaves the ends with different keys. [key] is what a stranger
         * on the network lacks; the fresh key pairs keep a recorded session closed to one who learns [key] later. It
         * proves nothing yet: a peer without [key] is found out by its first sealed frame. The caller bounds the wait.
         */
        suspend fun open(pipe: BytePipe, key: ByteString, role: Role): SecureChannel {
            require(key.size == KEY_BYTES) { "key of ${key.size} bytes" }
            val exchange = withContext(Dispatchers.Default) { newKeyExchange() }
            val nonce = secureRandomBytes(NONCE_BYTES).toByteString()
            val hello = buildJsonObject {
                put("v", VERSION)
                put("min", MIN_VERSION)
                put("role", role.wire)
                put("nonce", nonce.base64Url().trimEnd('='))
                put("pub", exchange.publicKey.base64Url().trimEnd('='))
            }
            val helloFrame = Buffer().writeByte(TYPE_HELLO.toInt()).writeUtf8(hello.toString()).readByteString()
            pipe.write(helloFrame)
            var stale = 0
            while (true) {
                // The peer went away, which says nothing of what it speaks.
                val frame = pipe.read() ?: throw IOException("closed before the hello")
                when (if (frame.size > 0) frame[0] else 0) {
                    TYPE_HELLO -> {
                        val peer = readHello(frame, expected = if (role == Role.Controller) Role.Host else Role.Controller)
                        versionGap(peer.version, peer.min)?.let { gap ->
                            throw RemoteVersionException(gap, "no common version: the peer speaks ${peer.min}..${peer.version}, this build $MIN_VERSION..$VERSION")
                        }
                        val shared = withContext(Dispatchers.Default) { exchange.sharedSecret(peer.publicKey) }
                            ?: throw RemotePlayProtocolException("the hello's public key is not a P-256 point")
                        val mine = Hello(VERSION, MIN_VERSION, nonce, exchange.publicKey, helloFrame)
                        val controller = if (role == Role.Controller) mine else peer
                        val host = if (role == Role.Host) mine else peer
                        val master = Buffer().writeUtf8(KEY_LABEL)
                            .write(shared)
                            .write(controller.nonce).write(host.nonce)
                            .write(controller.publicKey).write(host.publicKey)
                            .write(controller.frame.sha256()).write(host.frame.sha256())
                            .hmacSha256(key)
                        val toHost = FrameCipher("c2h enc".encodeUtf8().hmacSha256(master), "c2h mac".encodeUtf8().hmacSha256(master))
                        val toController = FrameCipher("h2c enc".encodeUtf8().hmacSha256(master), "h2c mac".encodeUtf8().hmacSha256(master))
                        return when (role) {
                            Role.Controller -> SecureChannel(pipe, toHost, toController, minOf(VERSION, peer.version))
                            Role.Host -> SecureChannel(pipe, toController, toHost, minOf(VERSION, peer.version))
                        }
                    }
                    TYPE_SEALED, TYPE_SEALED_MORE ->
                        if (++stale > MAX_STALE_FRAMES) throw RemotePlayProtocolException("no hello in $stale frames")
                    else -> throw RemotePlayProtocolException("not a remote-play frame")
                }
            }
        }

        /** [frame] is the hello as it crossed the pipe, byte for byte. */
        private class Hello(val version: Int, val min: Int, val nonce: ByteString, val publicKey: ByteString, val frame: ByteString)

        private fun readHello(frame: ByteString, expected: Role): Hello {
            val json = try {
                Json.parseToJsonElement(frame.substring(1).utf8()) as? JsonObject
            } catch (e: IllegalArgumentException) {
                throw RemotePlayProtocolException("unreadable hello: ${e.message}")
            } ?: throw RemotePlayProtocolException("hello is not an object")
            val version = json.intOrNull("v")?.takeIf { it >= 1 } ?: throw RemotePlayProtocolException("hello without a version")
            if (json.stringOrNull("role") != expected.wire) throw RemotePlayProtocolException("hello from the wrong role")
            val nonce = json.stringOrNull("nonce")?.decodeBase64()?.takeIf { it.size == NONCE_BYTES }
                ?: throw RemotePlayProtocolException("hello without a ${NONCE_BYTES}-byte nonce")
            val publicKey = json.stringOrNull("pub")?.decodeBase64()?.takeIf { it.size == KeyExchange.PUBLIC_KEY_BYTES }
                ?: throw RemotePlayProtocolException("hello without a ${KeyExchange.PUBLIC_KEY_BYTES}-byte public key")
            // A hello that names no minimum speaks its one version only.
            val min = json.intOrNull("min")?.takeIf { it in 1..version } ?: version
            return Hello(version, min, nonce, publicKey, frame)
        }
    }
}
