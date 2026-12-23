package io.ymusic.remoteplay

import kmpcommon.io.buffer
import kmphttp.HttpUrl
import kmphttp.KmpHttpClient
import kmphttp.MediaTypeX.toMediaType
import kmphttp.Request
import kmphttp.RequestBody
import kmphttp.RequestBodyX.asRequestBody
import kmphttp.RequestBuilder
import kmphttp.Response
import kmphttp.WebSocketEvent
import kmphttp.asyncSource
import kmphttp.json.JsonReader
import kmphttp.json.JsonWriter
import kmphttp.toHttpUrlOrNull
import kmphttp.webSocketEvents
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import okio.ByteString
import okio.ByteString.Companion.decodeBase64
import okio.use
import projectcommon.error.CodedError
import projectcommon.error.NETWORK_CODE
import projectcommon.error.TechnicalException
import projectcommon.json.arrayOrNull
import projectcommon.json.boolOrNull
import projectcommon.json.intOrNull
import projectcommon.json.longOrNull
import projectcommon.json.objectOrNull
import projectcommon.json.objects
import projectcommon.json.string
import projectcommon.json.stringOrNull

/** Where a device listens on its local network. */
data class LanEndpoint(val addresses: List<String>, val port: Int)

/**
 * Another device of the account that lets itself be controlled, as the service lists it. [online] while it publishes
 * itself (YMusic is open there); an offline one stays listed and cannot be connected to. [seenAt] is when it last
 * published itself (the service's clock), null when it never did. Its record's key stays inside this module.
 */
class RemoteDevice internal constructor(
    val id: Long,
    val name: String,
    val kind: String,
    val online: Boolean,
    /** The newest wire version it speaks, the `v` of its hello ([SecureChannel.VERSION]); null while offline. */
    val proto: Int?,
    internal val key: ByteString?,
    val lan: LanEndpoint?,
    val seenAt: Long?,
    /** The oldest wire version it still speaks; null when its record names none, which reads as the first. */
    val protoMin: Int? = null,
) {
    /** Which of the two devices has to update before this one can be connected to; null when they share a version, or while it is offline. */
    val versionGap: RemoteVersionGap? get() = proto?.let { SecureChannel.versionGap(it, protoMin ?: 1) }

    override fun toString(): String = "RemoteDevice($id, $kind, $name, ${if (online) "online" else "offline"})"
}

/** What a device publishes about itself; [key] is its record's shared secret, 32 random bytes. */
class DeviceRecord(val name: String, val kind: String, val key: ByteString, val lan: LanEndpoint?)

/**
 * A phone asking to reach this device through the relay, listed while this device is not on [pair]. [name] is the
 * asking session's own name, which an ordinary log-in has none of; [platform] is what it runs on.
 */
class PairRequest(val pair: String, val from: Long?, val name: String?, val platform: String?)

class DevicePoll(val want: List<PairRequest>, val pollMs: Long)

/** A relay pair made for this device and the one asked for; [relay] is the socket's path or url. */
class RelayTicket(val pair: String, val relay: String)

/**
 * The service turned a device call down. [code] is `remote:<reason>` for the reasons this build words; a reason it
 * doesn't know becomes a site code instead.
 */
class RemoteDevicesRefusal(val reason: String, val status: Int) :
    Exception("device service refused: $status $reason"),
    CodedError {
    override val code: String = if (reason in KNOWN_REASONS) "$REFUSAL_PREFIX$reason" else "E95003"
    override val userMessage: String? = null

    companion object {
        const val REFUSAL_PREFIX = "remote:"
        const val UNAUTHORIZED = "unauthorized"
        const val NOT_FOUND = "not_found"

        /** 16 live records per account, 4 live pairs per asking session, 8 per device. */
        const val TOO_MANY = "too_many"
        val KNOWN_REASONS = setOf(UNAUTHORIZED, NOT_FOUND, TOO_MANY)
    }
}

/**
 * A gateway or proxy answered [status] (one of [STATUSES]) for the service, without the service's own reason: the
 * service is away (a deploy, a restart). The network category.
 */
class RemoteGatewayFailure(val status: Int) :
    Exception("device service: a gateway answered $status"),
    CodedError {
    override val code: String = NETWORK_CODE
    override val userMessage: String? = null

    companion object {
        val STATUSES = 502..504
    }
}

/**
 * The device records and the relay of the ymusic account service, as `remote-play/README.md` § Service lists them.
 * Every call rides the account's session token. Failure is thrown: [RemoteDevicesRefusal] for a refusal with a
 * reason, a kmpHttp transport failure when the service was never reached, [RemoteGatewayFailure] when a gateway
 * answered for it, and a [TechnicalException] (E9500x) for an answer off the contract.
 */
interface RemoteDevicesApi {
    /** Publishes or refreshes this device's record; the answer names the phones waiting on the relay. */
    suspend fun publish(token: String, record: DeviceRecord): DevicePoll

    suspend fun unpublish(token: String)

    /** The account's other devices that let themselves be controlled, online or not: online first, then by name. */
    suspend fun devices(token: String): List<RemoteDevice>

    /** Asks [deviceId] to come to the relay; null when it is offline. Asking again answers the same live pair. */
    suspend fun connect(token: String, deviceId: Long): RelayTicket?

    /** Takes back this session's [connect] to [deviceId], so the device stops waiting on the relay. */
    suspend fun withdraw(token: String, deviceId: Long)

    /** The relay socket of [pair], opened when collected. */
    fun relay(token: String, relay: String, pair: String): Flow<WebSocketEvent>
}

/** [RemoteDevicesApi] over [KmpHttpClient], against the ymix service at [baseUrl]; [os] as that service's other calls send it. */
class HttpRemoteDevicesApi(
    private val client: KmpHttpClient,
    private val baseUrl: String,
    private val os: String,
) : RemoteDevicesApi {

    override suspend fun publish(token: String, record: DeviceRecord): DevicePoll {
        val answer = call("PUT", "account/device", token) {
            name("name").value(record.name)
            name("kind").value(record.kind)
            name("proto").value(SecureChannel.VERSION)
            // Sent once a build no longer speaks the first version: a record without it speaks every version up to proto.
            if (SecureChannel.MIN_VERSION > 1) name("protoMin").value(SecureChannel.MIN_VERSION)
            name("key").value(record.key.base64Url().trimEnd('='))
            name("lan")
            record.lan?.takeIf { it.addresses.isNotEmpty() }?.let { lan ->
                beginObject()
                name("addrs").beginArray()
                lan.addresses.take(MAX_LAN_ADDRESSES).forEach { value(it) }
                endArray()
                name("port").value(lan.port)
                endObject()
            } ?: nullValue()
        }
        return parse(answer) { body ->
            DevicePoll(
                want = body.objects("want").mapNotNull {
                    PairRequest(it.stringOrNull("pair") ?: return@mapNotNull null, it.longOrNull("from"), it.stringOrNull("name"), it.stringOrNull("platform"))
                },
                pollMs = body.longOrNull("pollMs") ?: DEFAULT_POLL_MS,
            )
        }
    }

    override suspend fun unpublish(token: String) {
        call("DELETE", "account/device", token)
    }

    override suspend fun devices(token: String): List<RemoteDevice> =
        parse(call("GET", "account/devices", token)) { body -> body.objects("devices").mapNotNull { it.deviceOrNull() } }

    override suspend fun connect(token: String, deviceId: Long): RelayTicket? {
        val answer = try {
            call("POST", "account/devices/$deviceId/connect", token)
        } catch (refusal: RemoteDevicesRefusal) {
            if (refusal.reason == RemoteDevicesRefusal.NOT_FOUND) return null
            throw refusal
        }
        return parse(answer) { RelayTicket(it.string("pair"), it.string("relay")) }
    }

    override suspend fun withdraw(token: String, deviceId: Long) {
        call("DELETE", "account/devices/$deviceId/connect", token)
    }

    // The transport upgrades an http(s) url as ws(s).
    override fun relay(token: String, relay: String, pair: String): Flow<WebSocketEvent> {
        val absolute = relay.takeIf { it.contains("://") }?.let { if (it.startsWith("ws")) "http" + it.substring(2) else it }?.toHttpUrlOrNull()
        val url = (absolute?.newBuilder() ?: base().apply { relay.trim('/').split('/').forEach { addPathSegment(it) } })
            .addQueryParameter("pair", pair)
            .build()
        val request = RequestBuilder().url(url).header("x-os", os).header("authorization", "Bearer $token")
        return client.webSocketEvents(request.build())
    }

    private fun base() = requireNotNull(baseUrl.toHttpUrlOrNull()) { "not a url: $baseUrl" }.newBuilder()

    private fun url(path: String): HttpUrl = base().addPathSegment("v1").apply { path.split('/').forEach { addPathSegment(it) } }.build()

    /** One request; the success body as an object (null for 204). */
    private suspend fun call(method: String, path: String, token: String, body: (JsonWriter.() -> Unit)? = null): JsonObject? {
        val request = RequestBuilder().url(url(path)).header("x-os", os).header("authorization", "Bearer $token")
        val requestBody = body?.let { write ->
            val writer = JsonWriter.Sync()
            writer.beginObject()
            writer.write()
            writer.endObject()
            writer.buffer.asRequestBody("application/json".toMediaType())
        }
        when {
            method == "GET" -> request.get()
            requestBody != null -> request.method(method, requestBody)
            else -> request.method(method, RequestBody.EMPTY)
        }
        return exchange(request.build()) { response -> answer(response) }
    }

    private suspend fun answer(response: Response): JsonObject? {
        if (response.isSuccessful) {
            if (response.code == 204) return null
            return try {
                JsonReader(response.body.asyncSource().buffer()).readObject()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                throw TechnicalException("E95004", "device service: ${response.code} body is not JSON", cause = e)
            }
        }
        val gateway = response.code in RemoteGatewayFailure.STATUSES
        val failure = try {
            JsonReader(response.body.asyncSource().buffer()).readObject()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            if (gateway) throw RemoteGatewayFailure(response.code)
            throw TechnicalException("E95001", "device service answered ${response.code} without a JSON reason", cause = e)
        }
        val reason = failure.stringOrNull("error")
        if (reason != null) throw RemoteDevicesRefusal(reason, response.code)
        if (gateway) throw RemoteGatewayFailure(response.code)
        throw TechnicalException("E95002", "device service answered ${response.code} without a reason")
    }

    // Off the caller's thread end to end: on JVM, closing an okhttp response may drain the socket.
    private suspend fun <T> exchange(request: Request, read: suspend (Response) -> T): T =
        withContext(Dispatchers.IO) { client.execute(request).use { read(it) } }

    /** A success body that lacks what the contract promises is a service bug, worth its own code. */
    private inline fun <T> parse(body: JsonObject?, read: (JsonObject) -> T): T {
        val shape: RuntimeException = try {
            return read(body ?: error("empty body"))
        } catch (e: IllegalStateException) {
            e
        } catch (e: IllegalArgumentException) {
            e
        }
        throw TechnicalException("E95005", "device service: unexpected answer shape", cause = shape)
    }

    private companion object {
        const val DEFAULT_POLL_MS = 30_000L
    }
}

/** A listed device; one whose record this build cannot connect to (no 32-byte key, no protocol version) reads as offline. */
private fun JsonObject.deviceOrNull(): RemoteDevice? {
    val id = longOrNull("id") ?: return null
    val key = stringOrNull("key")?.decodeBase64()?.takeIf { it.size == SecureChannel.KEY_BYTES }
    val proto = intOrNull("proto")
    val lan = objectOrNull("lan")?.let { lan ->
        val addresses = lan.arrayOrNull("addrs").orEmpty()
            .mapNotNull { (it as? JsonPrimitive)?.takeIf { address -> address.isString }?.content }
            .filter(::isIpv4Literal)
        val port = lan.intOrNull("port")?.takeIf { it in 1..65535 }
        if (addresses.isEmpty() || port == null) null else LanEndpoint(addresses.take(MAX_LAN_ADDRESSES), port)
    }
    val online = (boolOrNull("online") ?: true) && key != null && proto != null
    return RemoteDevice(
        id = id,
        name = stringOrNull("name") ?: "",
        kind = stringOrNull("kind") ?: "",
        online = online,
        proto = proto.takeIf { online },
        key = key.takeIf { online },
        lan = lan.takeIf { online },
        seenAt = longOrNull("seenAt"),
        protoMin = intOrNull("protoMin")?.takeIf { online },
    )
}
