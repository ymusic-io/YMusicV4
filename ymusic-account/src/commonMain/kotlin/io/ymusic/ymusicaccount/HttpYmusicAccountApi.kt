package io.ymusic.ymusicaccount

import kmpcommon.io.buffer
import kmphttp.KmpHttpClient
import kmphttp.MediaTypeX.toMediaType
import kmphttp.Request
import kmphttp.RequestBody
import kmphttp.RequestBodyX.asRequestBody
import kmphttp.RequestBuilder
import kmphttp.Response
import kmphttp.asyncSource
import kmphttp.json.JsonReader
import kmphttp.json.JsonWriter
import kmphttp.toHttpUrlOrNull
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import okio.use
import projectcommon.error.TechnicalException
import projectcommon.json.boolOrNull
import projectcommon.json.int
import projectcommon.json.long
import projectcommon.json.longOrNull
import projectcommon.json.objectOrNull
import projectcommon.json.string
import projectcommon.json.stringOrNull
import kotlin.io.encoding.Base64
import kotlin.io.encoding.ExperimentalEncodingApi

/**
 * [YmusicAccountApi] over [KmpHttpClient], against the ymix service at [baseUrl] (remote config's
 * `ymixUrl`). Holds everything request-shaped: paths, the `x-os` / `x-install-id` / bearer
 * headers, hashing each password before it is sent ([PasswordHash]), and turning an answer into a typed value or a thrown failure.
 */
class HttpYmusicAccountApi(
    private val client: KmpHttpClient,
    private val baseUrl: String,
    /** Coarse platform name, as the config call sends it: android, windows, macos, linux, ios. */
    private val os: String,
) : YmusicAccountApi {
    override val platform: String get() = os

    override suspend fun signUp(
        nickname: String,
        username: String,
        password: String,
        email: String?,
        captchaToken: String?,
        installId: String,
    ): SignUpResult {
        val passwordHash = hashed(password)
        val answer = call("POST", "account/signup", installId = installId) {
            name("nickname").value(nickname)
            name("username").value(username)
            name("passwordHash").value(passwordHash)
            email?.let { name("email").value(it) }
            captchaToken?.let { name("captchaToken").value(it) }
        }
        return parse(answer) { SignUpResult(it.session(), it.stringOrNull("emailError")) }
    }

    override suspend fun logIn(login: String, password: String, captchaToken: String?, installId: String): SignedInSession {
        val passwordHash = hashed(password)
        val answer = call("POST", "account/login", installId = installId) {
            name("login").value(login)
            name("passwordHash").value(passwordHash)
            captchaToken?.let { name("captchaToken").value(it) }
        }
        return parse(answer) { it.session() }
    }

    override suspend fun logOut(token: String) {
        call("POST", "account/logout", token = token)
    }

    override suspend fun me(token: String): YmusicAccount = parse(call("GET", "account/me", token = token)) { it.account() }

    override suspend fun createDeviceSession(token: String, installId: String, platform: String, deviceName: String): String {
        val answer = call("POST", "account/sessions/device", token = token) {
            name("installId").value(installId)
            name("platform").value(platform)
            name("name").value(deviceName)
        }
        return parse(answer) { it.string("token") }
    }

    override suspend fun setNickname(token: String, nickname: String): YmusicAccount {
        val answer = call("PUT", "account/nickname", token = token) { name("nickname").value(nickname) }
        return parse(answer) { it.objectOrNull("account")?.account() ?: it.account() }
    }

    override suspend fun changePassword(token: String, password: String, newPassword: String) {
        val passwordHash = hashed(password)
        val newPasswordHash = hashed(newPassword)
        call("POST", "account/password", token = token) {
            name("passwordHash").value(passwordHash)
            name("newPasswordHash").value(newPasswordHash)
        }
    }

    override suspend fun bindEmail(token: String, email: String) {
        call("POST", "account/email", token = token) { name("email").value(email) }
    }

    override suspend fun verifyEmail(token: String, code: String): YmusicAccount =
        parse(call("POST", "account/email/verify", token = token) { name("code").value(code) }) { it.account() }

    override suspend fun recover(login: String) {
        call("POST", "account/recover") { name("login").value(login) }
    }

    override suspend fun recoverConfirm(login: String, code: String, newPassword: String, installId: String): SignedInSession {
        val newPasswordHash = hashed(newPassword)
        val answer = call("POST", "account/recover/confirm", installId = installId) {
            name("login").value(login)
            name("code").value(code)
            name("newPasswordHash").value(newPasswordHash)
        }
        return parse(answer) { it.session() }
    }

    override suspend fun deleteAccount(token: String, password: String) {
        val passwordHash = hashed(password)
        call("DELETE", "account", token = token) { name("passwordHash").value(passwordHash) }
    }

    override suspend fun captcha(ticket: String): CaptchaChallenge? {
        val answer = try {
            call("GET", "captcha", query = mapOf("token" to ticket))
        } catch (refusal: YmusicAccountRefusal) {
            if (refusal.status in SPENT_TICKET_STATUSES) return null
            throw refusal
        }
        return parse(answer) { it.challenge() }
    }

    override suspend fun solveCaptcha(id: String, x: Float, track: List<TrackPoint>): CaptchaAnswer {
        val answer = try {
            call("POST", "captcha/$id") {
                name("x").value(x.toDouble())
                name("track").beginArray()
                track.forEach { point -> beginArray().value(point.timeMs).value(point.x.toDouble()).endArray() }
                endArray()
            }
        } catch (refusal: YmusicAccountRefusal) {
            when (refusal.reason) {
                "captcha_wrong" -> return CaptchaAnswer.Wrong
                "captcha_expired" -> return CaptchaAnswer.Expired
                else -> throw refusal
            }
        }
        return parse(answer) { CaptchaAnswer.Token(it.string("token")) }
    }

    private suspend fun hashed(password: String): String = withContext(Dispatchers.Default) { PasswordHash.of(password) }

    /** One request; the success body as an object (null for 204). */
    private suspend fun call(
        method: String,
        path: String,
        token: String? = null,
        installId: String? = null,
        query: Map<String, String> = emptyMap(),
        body: (JsonWriter.() -> Unit)? = null,
    ): JsonObject? {
        val url = requireNotNull(baseUrl.toHttpUrlOrNull()) { "not a url: $baseUrl" }.newBuilder()
            .addPathSegment("v1")
            .apply { path.split('/').forEach { addPathSegment(it) } }
            .apply { query.forEach { (key, value) -> addQueryParameter(key, value) } }
            .build()
        val request = RequestBuilder().url(url).header("x-os", os)
        installId?.let { request.header("x-install-id", it) }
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
                throw TechnicalException("E93004", "ymusic account service: ${response.code} body is not JSON", cause = e)
            }
        }
        val failure = try {
            JsonReader(response.body.asyncSource().buffer()).readObject()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            throw TechnicalException("E93001", "ymusic account service answered ${response.code} without a JSON reason", cause = e)
        }
        val reason = failure.stringOrNull("error")
        val ticket = failure.stringOrNull("captcha")
        if (response.code == 428 && reason == "captcha" && ticket != null) throw CaptchaRequired(ticket)
        if (reason != null) throw YmusicAccountRefusal(reason, response.code, failure.longOrNull("nextAt"))
        throw TechnicalException("E93002", "ymusic account service answered ${response.code} without a reason")
    }

    private companion object {
        /** A ticket the service no longer renders: expired, unknown, or out of renders. */
        val SPENT_TICKET_STATUSES = setOf(404, 410, 429)
    }

    // Off the caller's thread end to end: on JVM, closing an okhttp response may drain the socket.
    private suspend fun <T> exchange(request: Request, read: suspend (Response) -> T): T =
        withContext(Dispatchers.IO) { client.execute(request).use { read(it) } }

    /** A success body that lacks what the contract promises is a service bug, worth its own code. */
    private inline fun <T> parse(body: JsonObject?, read: (JsonObject) -> T): T {
        try {
            return read(body ?: error("empty body"))
        } catch (e: IllegalStateException) {
            throw TechnicalException("E93005", "ymusic account service: unexpected answer shape", cause = e)
        } catch (e: IllegalArgumentException) {
            throw TechnicalException("E93005", "ymusic account service: unexpected answer shape", cause = e)
        }
    }
}

private fun JsonObject.session(): SignedInSession =
    SignedInSession(string("token"), objectOrNull("account")?.account() ?: error("no account"))

internal fun JsonObject.account(): YmusicAccount = YmusicAccount(
    id = long("id"),
    username = string("username"),
    nickname = string("nickname"),
    nicknameChangeableAt = longOrNull("nicknameChangeableAt"),
    nicknameReset = boolOrNull("nicknameReset") ?: false,
    email = stringOrNull("email"),
    pendingEmail = stringOrNull("pendingEmail"),
)

@OptIn(ExperimentalEncodingApi::class)
private fun JsonObject.challenge(): CaptchaChallenge = CaptchaChallenge(
    id = string("id"),
    width = int("width"),
    height = int("height"),
    pieceSize = int("pieceSize"),
    pieceY = int("pieceY"),
    image = Base64.decode(string("image")),
    piece = Base64.decode(string("piece")),
)
