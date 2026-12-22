package io.ymusic.ymix

import io.ymusic.ymusicaccount.CaptchaRequired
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
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.int
import kotlinx.serialization.json.long
import kotlinx.serialization.json.longOrNull
import okio.use
import projectcommon.error.TechnicalException
import projectcommon.json.arrayOrNull
import projectcommon.json.bool
import projectcommon.json.boolOrNull
import projectcommon.json.int
import projectcommon.json.intOrNull
import projectcommon.json.long
import projectcommon.json.longOrNull
import projectcommon.json.objectOrNull
import projectcommon.json.objects
import projectcommon.json.string
import projectcommon.json.stringOrNull

/**
 * [YmixApi] over [KmpHttpClient], against the ymix service at [baseUrl] (remote config's `ymixUrl`).
 * Holds everything request-shaped: paths, the `x-os` / bearer headers, and turning an answer into a
 * typed value or a thrown failure.
 */
class HttpYmixApi(
    private val client: KmpHttpClient,
    private val baseUrl: String,
    /** Coarse platform name, as the config call sends it: android, windows, macos, linux, ios. */
    private val os: String,
) : YmixApi {

    override suspend fun time(origin: String?): Long = parse(call("GET", "ymix/time", origin = origin)) { it.long("now") }

    override suspend fun rooms(token: String?): YmixRoomList = parse(call("GET", "ymix/rooms", token = token)) { body ->
        YmixRoomList(body.objects("rooms").map { it.room() }, enabled = body.boolOrNull("enabled") ?: true, stations = body.boolOrNull("stations") ?: false)
    }

    override suspend fun me(token: String): YmixMe = parse(call("GET", "ymix/me", token = token)) { it.me() }

    override suspend fun liveTicket(token: String): YmixLiveTicket? {
        val answer = call("POST", "ymix/live-ticket", token = token, notFoundIsNull = true) ?: return null
        return parse(answer) { YmixLiveTicket(it.string("ticket"), it.long("expiresAt")) }
    }

    override suspend fun vote(token: String, roomId: String, videoId: String, amount: Int, meta: YmixVideoMeta?, captchaToken: String?): YmixMe {
        val answer = call("POST", "ymix/vote", token = token) {
            name("roomId").value(roomId)
            name("videoId").value(videoId)
            if (amount != 1) name("amount").value(amount)
            captchaToken?.let { name("captchaToken").value(it) }
            meta?.let { claim ->
                name("meta").beginObject()
                name("title").value(claim.title)
                name("channel").value(claim.channel)
                name("channelId").value(claim.channelId)
                name("durationMs").value(claim.durationMs)
                name("category").value(claim.category)
                name("familySafe").value(claim.familySafe)
                name("live").value(claim.live)
                name("countries")
                claim.countries?.let { countries ->
                    beginArray()
                    countries.forEach { value(it) }
                    endArray()
                } ?: nullValue()
                endObject()
            }
        }
        return parse(answer) { body -> body.objectOrNull("me")?.me() ?: error("no me") }
    }

    override suspend fun chat(token: String, roomId: String, text: String, captchaToken: String?): YmixChatMessage {
        val answer = call("POST", "ymix/rooms/$roomId/chat", token = token) {
            name("text").value(text)
            captchaToken?.let { name("captchaToken").value(it) }
        }
        return parse(answer) { body -> body.objectOrNull("message")?.chatMessage() ?: error("no message") }
    }

    override suspend fun reportMessage(token: String, messageId: Long) {
        call("POST", "ymix/chat/$messageId/report", token = token)
    }

    override suspend fun deleteMessage(token: String, messageId: Long) {
        call("DELETE", "ymix/chat/$messageId", token = token)
    }

    override suspend fun block(token: String, userId: Long) {
        call("PUT", "ymix/blocks/$userId", token = token)
    }

    override suspend fun unblock(token: String, userId: Long) {
        call("DELETE", "ymix/blocks/$userId", token = token)
    }

    override suspend fun reportUnplayable(token: String?, roomId: String, seq: Long) {
        call("POST", "ymix/report", token = token) {
            name("roomId").value(roomId)
            name("seq").value(seq)
            name("reason").value("unplayable")
        }
    }

    override suspend fun products(): List<YmixProduct> = parse(call("GET", "billing/products"), BILLING_SHAPE_CODE) { body ->
        body.objects("products").mapNotNull { product ->
            val kind = YmixProductKind.entries.firstOrNull { it.wire == product.string("kind") } ?: return@mapNotNull null
            val group = YmixProductGroup.entries.firstOrNull { it.wire == product.stringOrNull("group") } ?: return@mapNotNull null
            YmixProduct(product.string("id"), kind, group, product.intOrNull("tickets") ?: 0, product.intOrNull("valueCents") ?: 0)
        }
    }

    override suspend fun ticketHistory(token: String, before: String?): YmixPage<YmixTicketEntry> =
        parse(call("GET", "ymix/history", token = token, query = buildMap { put("votes", "0"); before?.let { put("before", it) } })) { body ->
            YmixPage(
                body.objects("items").mapNotNull { entry ->
                    val kind = YmixTicketEntry.Kind.entries.firstOrNull { it.wire == entry.string("t") } ?: return@mapNotNull null
                    YmixTicketEntry(kind = kind, at = entry.long("at"), delta = entry.intOrNull("delta"), title = entry.stringOrNull("title"))
                },
                body.stringOrNull("next"),
            )
        }

    override suspend fun purchases(token: String, before: String?): YmixPage<YmixPurchaseEntry> =
        parse(call("GET", "billing/purchases", token = token, query = before?.let { mapOf("before" to it) }), BILLING_SHAPE_CODE) { body ->
            YmixPage(
                body.objects("items").mapNotNull { entry ->
                    val kind = YmixProductKind.entries.firstOrNull { it.wire == entry.string("kind") } ?: return@mapNotNull null
                    val state = YmixPurchaseEntry.State.entries.firstOrNull { it.wire == entry.string("state") } ?: return@mapNotNull null
                    val productId = entry.string("productId")
                    YmixPurchaseEntry(
                        productId = productId,
                        kind = kind,
                        group = YmixProductGroup.entries.firstOrNull { it.wire == entry.stringOrNull("group") }
                            ?: if (productId.startsWith("coffee")) YmixProductGroup.COFFEE else YmixProductGroup.TICKETS,
                        tickets = entry.intOrNull("tickets"),
                        orderId = entry.stringOrNull("orderId"),
                        state = state,
                        expiresAt = entry.longOrNull("expiresAt"),
                        at = entry.long("at"),
                    )
                },
                body.stringOrNull("next"),
            )
        }

    override suspend fun verifyGooglePurchase(token: String, purchaseToken: String, productId: String, reattach: Boolean, replaces: String?): YmixPurchaseResult {
        val answer = call("POST", "billing/google", token = token) {
            name("purchaseToken").value(purchaseToken)
            name("productId").value(productId)
            if (reattach) name("reattach").value(true)
            if (replaces != null) name("replaces").value(replaces)
        }
        return purchaseResult(answer)
    }

    override suspend fun supporterClaimed(signedData: String, signature: String): Boolean {
        val answer = call("POST", "legacy/check") {
            name("signedData").value(signedData)
            name("signature").value(signature)
        }
        return parse(answer, BILLING_SHAPE_CODE) { it.boolOrNull("claimed") ?: error("no claimed") }
    }

    override suspend fun claimSupporter(token: String, signedData: String, signature: String): YmixPurchaseResult {
        val answer = call("POST", "legacy/claim", token = token) {
            name("signedData").value(signedData)
            name("signature").value(signature)
        }
        return purchaseResult(answer)
    }

    override suspend fun stations(token: String?, sort: YmixStationSort, country: String?, offset: String?): YmixPage<YmixStation> {
        val query = buildMap {
            put("sort", sort.wire)
            country?.let { put("country", it) }
            offset?.let { put("offset", it) }
        }
        return parse(call("GET", "ymix/stations", token = token, query = query), STATION_SHAPE_CODE) { body ->
            YmixPage(body.objects("stations").map { it.station() }, body.cursorOrNull("next"))
        }
    }

    override suspend fun stationCountries(token: String?): YmixStationCountries =
        parse(call("GET", "ymix/stations/countries", token = token), STATION_SHAPE_CODE) { body ->
            YmixStationCountries(
                yours = body.stringOrNull("yours"),
                countries = (body.arrayOrNull("countries") ?: error("no countries")).map { element ->
                    val pair = element as? JsonArray ?: error("country entry not an array")
                    YmixStationCountry(pair.string(0), pair.int(1))
                },
            )
        }

    override suspend fun searchStations(token: String?, query: String): YmixStationSearch =
        parse(call("GET", "ymix/stations/search", token = token, query = mapOf("q" to query)), STATION_SHAPE_CODE) { body ->
            YmixStationSearch(
                stations = body.objects("stations").map { it.station() },
                withSong = body.objects("withSong").map { row -> row.objectOrNull("station")?.station() ?: error("no station") },
            )
        }

    override suspend fun searchStationSongs(token: String?, query: String): List<YmixStationSongs> =
        parse(call("GET", "ymix/stations/songs", token = token, query = mapOf("q" to query)), STATION_SHAPE_CODE) { body ->
            body.objects("stations").map { row ->
                YmixStationSongs(
                    station = row.objectOrNull("station")?.station() ?: error("no station"),
                    videoIds = row.objects("songs").map { it.string("videoId") },
                )
            }
        }

    override suspend fun station(token: String?, stationId: String): YmixStationDetail =
        parse(call("GET", "ymix/stations/$stationId", token = token), STATION_SHAPE_CODE) { body ->
            YmixStationDetail(body.objectOrNull("station")?.station() ?: error("no station"), body.boolOrNull("liked") ?: false)
        }

    override suspend fun stationVideos(token: String?, stationId: String): YmixStationVideos =
        parse(call("GET", "ymix/stations/$stationId/videos", token = token), STATION_SHAPE_CODE) { body ->
            YmixStationVideos(body.string("title"), body.objects("videos").map { it.track() })
        }

    override suspend fun likeStation(token: String, stationId: String): YmixStationLike = stationLike(call("PUT", "ymix/stations/$stationId/like", token = token))

    override suspend fun unlikeStation(token: String, stationId: String): YmixStationLike = stationLike(call("DELETE", "ymix/stations/$stationId/like", token = token))

    private fun stationLike(answer: JsonObject?): YmixStationLike = parse(answer, STATION_SHAPE_CODE) { YmixStationLike(it.int("likes"), it.bool("liked")) }

    override suspend fun myStations(token: String): YmixMyStations =
        parse(call("GET", "ymix/stations/mine", token = token), STATION_SHAPE_CODE) { body ->
            YmixMyStations(body.objects("stations").map { it.myStation() }, body.int("liveCost"))
        }

    override suspend fun createStation(token: String, title: String, country: String?, videos: List<YmixVideoClaim>): YmixMyStation {
        val answer = call("POST", "ymix/stations", token = token) {
            name("title").value(title)
            country?.let { name("country").value(it) }
            claims(videos)
        }
        return myStationAnswer(answer)
    }

    override suspend fun editStation(token: String, stationId: String, edit: YmixStationEdit): YmixMyStation {
        val answer = call("PATCH", "ymix/stations/$stationId", token = token) {
            edit.title?.let { name("title").value(it) }
            when {
                edit.clearCountry -> name("country").nullValue()
                edit.country != null -> name("country").value(edit.country)
            }
        }
        return myStationAnswer(answer)
    }

    override suspend fun stationPlaylist(token: String, stationId: String): YmixStationPlaylist =
        parse(call("GET", "ymix/stations/$stationId/playlist", token = token), STATION_SHAPE_CODE) { body ->
            YmixStationPlaylist(body.long("pver"), body.objects("videos").map { it.stationVideo() })
        }

    override suspend fun addStationVideos(token: String, stationId: String, videos: List<YmixVideoClaim>): Long {
        val answer = call("POST", "ymix/stations/$stationId/videos", token = token) { claims(videos) }
        return parse(answer, STATION_SHAPE_CODE) { it.long("pver") }
    }

    override suspend fun reorderStation(token: String, stationId: String, pver: Long, videoIds: List<String>): Long {
        val answer = call("PUT", "ymix/stations/$stationId/playlist", token = token) {
            name("pver").value(pver)
            name("videoIds").beginArray()
            videoIds.forEach { value(it) }
            endArray()
        }
        return parse(answer, STATION_SHAPE_CODE) { it.long("pver") }
    }

    override suspend fun jumpStation(token: String, stationId: String, videoId: String) {
        call("POST", "ymix/stations/$stationId/jump", token = token) { name("videoId").value(videoId) }
    }

    override suspend fun goLive(token: String, stationId: String): YmixStationLive =
        parse(call("POST", "ymix/stations/$stationId/live", token = token), STATION_SHAPE_CODE) { body ->
            YmixStationLive(body.objectOrNull("station")?.myStation() ?: error("no station"), body.objectOrNull("me")?.me() ?: error("no me"))
        }

    override suspend fun stopStation(token: String, stationId: String): YmixMyStation = myStationAnswer(call("POST", "ymix/stations/$stationId/stop", token = token))

    override suspend fun deleteStation(token: String, stationId: String) {
        call("DELETE", "ymix/stations/$stationId", token = token)
    }

    private fun myStationAnswer(answer: JsonObject?): YmixMyStation =
        parse(answer, STATION_SHAPE_CODE) { body -> body.objectOrNull("station")?.myStation() ?: error("no station") }

    private fun JsonWriter.claims(videos: List<YmixVideoClaim>) {
        name("videos").beginArray()
        for (claim in videos) {
            beginObject()
            name("videoId").value(claim.videoId)
            name("title").value(claim.title)
            name("channel").value(claim.channel)
            name("durationMs").value(claim.durationMs)
            name("live").value(claim.live)
            endObject()
        }
        endArray()
    }

    private fun purchaseResult(answer: JsonObject?): YmixPurchaseResult = parse(answer, BILLING_SHAPE_CODE) { body ->
        YmixPurchaseResult(
            me = body.objectOrNull("me")?.me() ?: error("no me"),
            granted = body.intOrNull("granted") ?: 0,
            premiumAwarded = body.boolOrNull("premiumAwarded") ?: false,
            badgeAwarded = YmixBadge.of(body.stringOrNull("badgeAwarded")),
        )
    }

    // The transport upgrades an http(s) url as ws(s).
    override fun live(origin: String, authorization: String?): Flow<WebSocketEvent> {
        val request = RequestBuilder().url(url("ymix/live", origin = origin)).header("x-os", os)
        authorization?.let { request.header("authorization", it) }
        return client.webSocketEvents(request.build())
    }

    /** [path] under `/v1` of [origin], null = [baseUrl]. */
    private fun url(path: String, query: Map<String, String>? = null, origin: String? = null): HttpUrl {
        val base = origin ?: baseUrl
        return requireNotNull(base.toHttpUrlOrNull()) { "not a url: $base" }.newBuilder()
            .addPathSegment("v1")
            .apply { path.split('/').forEach { addPathSegment(it) } }
            .apply { query?.forEach { (name, value) -> addQueryParameter(name, value) } }
            .build()
    }

    /** One request to [origin] (null = [baseUrl]); the success body as an object (null for 204). */
    private suspend fun call(
        method: String,
        path: String,
        token: String? = null,
        notFoundIsNull: Boolean = false,
        query: Map<String, String>? = null,
        origin: String? = null,
        body: (JsonWriter.() -> Unit)? = null,
    ): JsonObject? {
        val request = RequestBuilder().url(url(path, query, origin)).header("x-os", os)
        token?.let { request.header("authorization", "Bearer $it") }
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
        return exchange(request.build()) { response ->
            if (notFoundIsNull && response.code == 404) null else answer(response)
        }
    }

    private suspend fun answer(response: Response): JsonObject? {
        if (response.isSuccessful) {
            if (response.code == 204) return null
            return try {
                JsonReader(response.body.asyncSource().buffer()).readObject()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                throw TechnicalException("E94004", "ymix service: ${response.code} body is not JSON", cause = e)
            }
        }
        val gateway = response.code in YmixGatewayFailure.STATUSES
        val failure = try {
            JsonReader(response.body.asyncSource().buffer()).readObject()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            if (gateway) throw YmixGatewayFailure(response.code)
            throw TechnicalException("E94001", "ymix service answered ${response.code} without a JSON reason", cause = e)
        }
        val reason = failure.stringOrNull("error")
        val ticket = failure.stringOrNull("captcha")
        if (response.code == 428 && reason == "captcha" && ticket != null) throw CaptchaRequired(ticket)
        if (reason != null) {
            throw YmixRefusal(
                reason,
                response.code,
                until = failure.longOrNull("until"),
                videoIds = failure.arrayOrNull("videoIds")?.mapNotNull { (it as? JsonPrimitive)?.takeIf { id -> id.isString }?.content },
                min = failure.intOrNull("min"),
                max = failure.intOrNull("max"),
            )
        }
        if (gateway) throw YmixGatewayFailure(response.code)
        throw TechnicalException("E94002", "ymix service answered ${response.code} without a reason")
    }

    // Off the caller's thread end to end: on JVM, closing an okhttp response may drain the socket.
    private suspend fun <T> exchange(request: Request, read: suspend (Response) -> T): T =
        withContext(Dispatchers.IO) { client.execute(request).use { read(it) } }

    /** A success body that lacks what the contract promises is a service bug, worth its own code. */
    private inline fun <T> parse(body: JsonObject?, code: String = "E94005", read: (JsonObject) -> T): T {
        try {
            return read(body ?: error("empty body"))
        } catch (e: IllegalStateException) {
            throw TechnicalException(code, "ymix service: unexpected answer shape", cause = e)
        } catch (e: IllegalArgumentException) {
            throw TechnicalException(code, "ymix service: unexpected answer shape", cause = e)
        }
    }

    private companion object {
        const val BILLING_SHAPE_CODE = "E94008"
        const val STATION_SHAPE_CODE = "E94015"
    }
}

internal fun JsonObject.play(): YmixPlay = YmixPlay(
    videoId = string("videoId"),
    title = string("title"),
    channel = stringOrNull("channel").orEmpty(),
    durationMs = long("durationMs"),
    seq = long("seq"),
    startsAt = long("startsAt"),
    score = intOrNull("score"),
    skipStartMs = longOrNull("skipStartMs") ?: 0,
    skipEndMs = longOrNull("skipEndMs") ?: 0,
)

private fun JsonArray.primitive(index: Int): JsonPrimitive = getOrNull(index) as? JsonPrimitive ?: error("no value at $index")

internal fun JsonArray.string(index: Int): String = primitive(index).takeIf { it.isString }?.content ?: error("not a string at $index")

internal fun JsonArray.stringOrEmpty(index: Int): String = (getOrNull(index) as? JsonPrimitive)?.takeIf { it.isString }?.content.orEmpty()

internal fun JsonArray.int(index: Int): Int = primitive(index).int

internal fun JsonArray.long(index: Int): Long = primitive(index).long

internal fun JsonArray.longOrNull(index: Int): Long? = (getOrNull(index) as? JsonPrimitive)?.longOrNull

internal fun JsonObject.me(): YmixMe = YmixMe(
    ver = long("ver"),
    nickname = stringOrNull("nickname"),
    freeTicketAt = long("freeTicketAt"),
    paidTickets = int("paidTickets"),
    premium = boolOrNull("premium") ?: false,
    badge = YmixBadge.of(stringOrNull("badge")),
    canVote = bool("canVote"),
    canChat = boolOrNull("canChat") ?: false,
    purchaseBlocked = boolOrNull("purchaseBlocked") ?: false,
)

internal fun JsonObject.rules(): YmixRules = YmixRules(
    minDurationMs = long("minDurationS") * 1000,
    maxDurationMs = long("maxDurationS") * 1000,
    lockInMs = long("lockInS") * 1000,
    regions = arrayOrNull("regions")?.map { (it as? JsonPrimitive)?.takeIf { value -> value.isString }?.content ?: error("region not a string") }
        ?: error("no regions"),
    freeTicketMs = longOrNull("freeTicketS")?.let { it * 1000 } ?: YmixRules.DEFAULT_FREE_TICKET_MS,
)

internal fun JsonObject.chatMessage(): YmixChatMessage = YmixChatMessage(
    id = long("id"),
    userId = longOrNull("userId"),
    nickname = string("nickname"),
    badge = YmixBadge.of(stringOrNull("badge")),
    text = string("text"),
    at = long("at"),
)

internal fun JsonObject.track(): YmixTrack = YmixTrack(
    videoId = string("videoId"),
    title = string("title"),
    channel = stringOrNull("channel").orEmpty(),
    durationMs = long("durationMs"),
)

internal fun JsonObject.station(): YmixStation = YmixStation(
    id = string("id"),
    title = string("title"),
    country = stringOrNull("country"),
    creator = objectOrNull("creator")?.let { YmixStationCreator(it.longOrNull("userId"), it.string("nickname"), YmixBadge.of(it.stringOrNull("badge"))) }
        ?: error("no creator"),
    onAir = bool("onAir"),
    listeners = intOrNull("listeners") ?: 0,
    listened = intOrNull("listened") ?: 0,
    likes = intOrNull("likes") ?: 0,
    now = objectOrNull("now")?.play(),
    ver = long("ver"),
)

internal fun JsonObject.myStation(): YmixMyStation = YmixMyStation(
    station = station(),
    videoCount = intOrNull("videoCount") ?: 0,
    offReason = YmixStationOffReason.of(stringOrNull("offReason")),
    liveCost = int("liveCost"),
)

private fun JsonObject.stationVideo(): YmixStationVideo = YmixStationVideo(
    track = track(),
    state = YmixStationVideo.State.entries.firstOrNull { it.wire == stringOrNull("state") } ?: YmixStationVideo.State.UNKNOWN,
    blockedIn = arrayOrNull("blockedIn")?.mapNotNull { (it as? JsonPrimitive)?.takeIf { country -> country.isString }?.content }.orEmpty(),
)

/** A page cursor, a JSON string or number, as the next call sends it back. */
private fun JsonObject.cursorOrNull(key: String): String? = (this[key] as? JsonPrimitive)?.takeIf { it !is JsonNull }?.content

internal fun JsonObject.room(): YmixRoomInfo = YmixRoomInfo(
    id = string("id"),
    listeners = intOrNull("listeners") ?: 0,
    now = objectOrNull("now")?.play(),
    canVote = bool("canVote"),
)
