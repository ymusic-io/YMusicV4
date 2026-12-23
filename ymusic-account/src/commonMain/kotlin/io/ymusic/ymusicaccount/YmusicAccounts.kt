package io.ymusic.ymusicaccount

import io.ymusic.settings.AppSettings
import io.ymusic.settings.SettingsStore
import io.ymusic.settings.flow
import io.ymusic.settings.put
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import projectcommon.log.captureUnlessEnvironmental
import kotlin.uuid.ExperimentalUuidApi
import kotlin.uuid.Uuid

sealed interface YmusicAccountState {
    data object SignedOut : YmusicAccountState

    data class SignedIn(val account: YmusicAccount) : YmusicAccountState
}

/**
 * The process's ymusic account: the session token kept in [settings], the account it belongs to,
 * and every account call made with it. One per process (AppGraph); screens only read [state] and
 * call these. A call the service answers `unauthorized` (the session ended elsewhere) signs out here.
 * A call's answer only acts on the session while it is still the one the call was made with.
 */
class YmusicAccounts(
    private val api: YmusicAccountApi,
    private val settings: SettingsStore,
    scope: CoroutineScope,
    logger: Logger?,
) {
    private val log = logger?.fork("ymusic-account")
    private val sessionLock = Mutex()
    private val installIdLock = Mutex()

    /** Stored beside a cached account that can't be read: signed out, and sent once more only to end its session. */
    private val unreadableToken: String?
    private val mutableState: MutableStateFlow<YmusicAccountState>
    val state: StateFlow<YmusicAccountState>

    init {
        val stored = storedToken()
        val cached = stored?.let { cachedAccount() }
        unreadableToken = stored.takeIf { cached == null }
        mutableState = MutableStateFlow(cached?.let { YmusicAccountState.SignedIn(it) } ?: YmusicAccountState.SignedOut)
        state = mutableState.asStateFlow()
        when {
            unreadableToken != null -> scope.launch {
                ifCurrent(null) { forget() }
                endOnService(unreadableToken)
            }
            stored != null -> scope.launch {
                try {
                    refresh()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    log?.captureUnlessEnvironmental(e, "ymusic account refresh failed")
                }
            }
        }
    }

    /** Re-reads the account from the service; signs out when the session is gone. */
    suspend fun refresh() {
        authed({ api.me(it) }) { remember(it) }
    }

    suspend fun signUp(nickname: String, username: String, password: String, email: String?, captchaToken: String?): SignUpResult =
        api.signUp(nickname, username, password, email, captchaToken, installId()).also { signIn(it.session) }

    suspend fun logIn(login: String, password: String, captchaToken: String?) {
        signIn(api.logIn(login, password, captchaToken, installId()))
    }

    /** This install as the service knows it: what another install needs to open a session for it ([createDeviceSession]). */
    suspend fun device(): YmusicDevice = YmusicDevice(installId(), api.platform)

    /** A session of this account for another install ([device]): the token it signs in with ([signInWithToken]). */
    suspend fun createDeviceSession(device: YmusicDevice, deviceName: String): String =
        authed { api.createDeviceSession(it, device.installId, device.platform, deviceName) }

    /** Ends a session [createDeviceSession] opened that never reached its device; best effort (it expires anyway). */
    suspend fun endDeviceSession(token: String) = endOnService(token)

    /** Signs in with a session another install of the account opened for this one; a token the service turns down is not kept. */
    suspend fun signInWithToken(token: String) {
        signIn(SignedInSession(token, api.me(token)))
    }

    /** Signed out here at once; ending the session on the service is best effort (it expires anyway). */
    suspend fun logOut() {
        val token = token() ?: return
        ifCurrent(token) { forget() }
        endOnService(token)
    }

    suspend fun setNickname(nickname: String) {
        authed({ api.setNickname(it, nickname) }) { remember(it) }
    }

    suspend fun changePassword(password: String, newPassword: String) {
        authed { api.changePassword(it, password, newPassword) }
    }

    suspend fun bindEmail(email: String) {
        authed { api.bindEmail(it, email) }
        refresh()
    }

    suspend fun verifyEmail(code: String) {
        authed({ api.verifyEmail(it, code) }) { remember(it) }
    }

    suspend fun recover(login: String) = api.recover(login)

    suspend fun recoverConfirm(login: String, code: String, newPassword: String) {
        signIn(api.recoverConfirm(login, code, newPassword, installId()))
    }

    suspend fun delete(password: String) {
        authed({ api.deleteAccount(it, password) }) { forget() }
    }

    suspend fun captcha(ticket: String): CaptchaChallenge? = api.captcha(ticket)

    suspend fun solveCaptcha(id: String, x: Float, track: List<TrackPoint>): CaptchaAnswer = api.solveCaptcha(id, x, track)

    /** The bearer token for the other services on this host (ymix); null while signed out. */
    fun sessionToken(): String? = token()

    /** Another service answered `unauthorized` for [token]: that session is over, sign out unless it was replaced. */
    suspend fun sessionEnded(token: String) {
        ifCurrent(token) { forget() }
    }

    private suspend fun <T> authed(call: suspend (token: String) -> T): T = authed(call) {}

    private suspend fun <T> authed(call: suspend (token: String) -> T, then: suspend (T) -> Unit): T {
        val token = token() ?: run {
            ifCurrent(null) { forget() }
            throw YmusicAccountRefusal("unauthorized", 401)
        }
        val result = try {
            call(token)
        } catch (refusal: YmusicAccountRefusal) {
            if (refusal.reason == "unauthorized") ifCurrent(token) { forget() }
            throw refusal
        }
        ifCurrent(token) { then(result) }
        return result
    }

    private suspend fun ifCurrent(token: String?, block: suspend () -> Unit) {
        sessionLock.withLock { if (token() == token) block() }
    }

    private fun token(): String? = storedToken()?.takeIf { it != unreadableToken }

    private fun storedToken(): String? = settings.flow(AppSettings.ymusicAccountToken).value.ifEmpty { null }

    private suspend fun endOnService(token: String) {
        try {
            api.logOut(token)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            log?.log(Logger.Level.WARN, "ymusic account: ending the session on the service failed", e)
        }
    }

    private suspend fun signIn(session: SignedInSession) {
        sessionLock.withLock {
            // The account before the token: a sign-in cut off between the two leaves no token without its account.
            cache(session.account)
            settings.put(AppSettings.ymusicAccountToken, session.token)
            mutableState.value = YmusicAccountState.SignedIn(session.account)
        }
    }

    private suspend fun remember(account: YmusicAccount) {
        cache(account)
        mutableState.value = YmusicAccountState.SignedIn(account)
    }

    private suspend fun cache(account: YmusicAccount) {
        val json = buildJsonObject {
            put("id", JsonPrimitive(account.id))
            put("username", JsonPrimitive(account.username))
            put("nickname", JsonPrimitive(account.nickname))
            put("nicknameChangeableAt", JsonPrimitive(account.nicknameChangeableAt))
            put("nicknameReset", JsonPrimitive(account.nicknameReset))
            put("email", JsonPrimitive(account.email))
            put("pendingEmail", JsonPrimitive(account.pendingEmail))
        }
        settings.put(AppSettings.ymusicAccountCache, json.toString())
    }

    private suspend fun forget() {
        settings.put(AppSettings.ymusicAccountToken, "")
        settings.put(AppSettings.ymusicAccountCache, "")
        mutableState.value = YmusicAccountState.SignedOut
    }

    /** This install's id (`x-install-id`), minted on first use; ymix counts a signed-out station listener by it. */
    @OptIn(ExperimentalUuidApi::class)
    suspend fun installId(): String = installIdLock.withLock {
        val saved = settings.flow(AppSettings.ymusicAccountInstallId).value
        if (saved.isNotEmpty()) return@withLock saved
        Uuid.random().toString().also { settings.put(AppSettings.ymusicAccountInstallId, it) }
    }

    /** The account the stored token is shown signed in as until refresh() answers, so the UI needn't wait for the network. */
    private fun cachedAccount(): YmusicAccount? {
        val failure = try {
            return Json.parseToJsonElement(settings.flow(AppSettings.ymusicAccountCache).value).jsonObject.account()
        } catch (e: IllegalArgumentException) {
            e
        } catch (e: IllegalStateException) {
            e
        }
        log?.captureError(failure, "ymusic account: the cached account is unreadable, signing out")
        return null
    }
}
