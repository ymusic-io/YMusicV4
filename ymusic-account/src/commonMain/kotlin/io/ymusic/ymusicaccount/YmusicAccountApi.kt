package io.ymusic.ymusicaccount

import projectcommon.error.CodedError

/** A ymusic account as the service describes it. */
data class YmusicAccount(
    val id: Long,
    /** Private: only for signing in, shown to its owner alone. */
    val username: String,
    /** What everyone sees in ymix. */
    val nickname: String,
    /** When the nickname may change again (epoch ms); null when it may change now. */
    val nicknameChangeableAt: Long?,
    /** A moderator reset the nickname: the account is asked for a new one, with no wait. */
    val nicknameReset: Boolean,
    /** Verified: the address a forgotten password can be reset through. */
    val email: String?,
    /** An address waiting for its 6-digit code. */
    val pendingEmail: String?,
)

class SignedInSession(val token: String, val account: YmusicAccount)

/** How the service knows an install: its id (`x-install-id`) and its platform (`x-os`). */
class YmusicDevice(val installId: String, val platform: String)

/** What sign-up made; [emailError] is a reason the code mail for the given address did not go out. */
class SignUpResult(val session: SignedInSession, val emailError: String?)

/**
 * One slider puzzle. The piece slides along [pieceY]; the answer is the x of its box's left edge,
 * in the [width] × [height] logical space (the images are drawn at 2x).
 */
class CaptchaChallenge(
    val id: String,
    val width: Int,
    val height: Int,
    val pieceSize: Int,
    val pieceY: Int,
    // ByteArray: Compose/Skia decode an image only from bytes, and the service sends them inline.
    val image: ByteArray,
    val piece: ByteArray,
)

sealed interface CaptchaAnswer {
    /** Passed: repeat the guarded call with this. A sign-up token covers 3 sign-up calls. */
    class Token(val token: String) : CaptchaAnswer

    data object Wrong : CaptchaAnswer

    data object Expired : CaptchaAnswer
}

/** A drag sample: milliseconds since the drag began, and the piece's x then. */
class TrackPoint(val timeMs: Long, val x: Float)

/**
 * The service turned the call down for a reason the user can act on. [code] is that reason as a
 * well-known category (`account:username_taken`, …) for the UI to word; a reason this build doesn't
 * know becomes a site code instead. [nextAt] is when a `nickname_too_soon` nickname may change (epoch ms).
 */
class YmusicAccountRefusal(val reason: String, val status: Int, val nextAt: Long? = null) :
    Exception("ymusic account service refused: $status $reason"),
    CodedError {
    override val code: String = if (reason in KNOWN_REASONS) "$REFUSAL_PREFIX$reason" else "E93003"
    override val userMessage: String? = null

    companion object {
        const val REFUSAL_PREFIX = "account:"

        val KNOWN_REASONS = setOf(
            "invalid_username",
            "reserved_username",
            "invalid_email",
            "username_taken",
            "nickname_length",
            "nickname_characters",
            "nickname_taken",
            "nickname_not_allowed",
            "nickname_too_soon",
            "bad_credentials",
            "too_many",
            "too_soon",
            "code_wrong",
            "code_expired",
            "email_taken",
            "mail_unavailable",
            "mail_failed",
            "unauthorized",
        )
    }
}

/** The guarded call needs a slider solved for [ticket] ([YmusicAccountApi.captcha]) before it is repeated. */
class CaptchaRequired(val ticket: String) : Exception("captcha required")

/**
 * The ymusic account service as the app sees it. Failure is thrown: [CaptchaRequired] for a 428,
 * [YmusicAccountRefusal] for a refusal with a reason, a kmpHttp transport failure when the service
 * was never reached, and a [projectcommon.error.TechnicalException] (E93xxx) for any answer that is
 * not what the contract says.
 */
interface YmusicAccountApi {
    /** The platform name every call is made under (`x-os`). */
    val platform: String

    suspend fun signUp(nickname: String, username: String, password: String, email: String?, captchaToken: String?, installId: String): SignUpResult

    suspend fun logIn(login: String, password: String, captchaToken: String?, installId: String): SignedInSession

    suspend fun logOut(token: String)

    suspend fun me(token: String): YmusicAccount

    /**
     * Opens a session of [token]'s account for another install (`POST /v1/account/sessions/device`) and answers its
     * token, which that install signs in with. Refused `too_many` when asked too often.
     */
    suspend fun createDeviceSession(token: String, installId: String, platform: String, deviceName: String): String

    /** Sets the nickname (`PUT /v1/account/nickname`); refused `nickname_*` like sign-up, `nickname_too_soon` with its nextAt. */
    suspend fun setNickname(token: String, nickname: String): YmusicAccount

    /** Ends every other session of the account. */
    suspend fun changePassword(token: String, password: String, newPassword: String)

    /** Mails a 6-digit code to [email]; [verifyEmail] with it binds the address. */
    suspend fun bindEmail(token: String, email: String)

    suspend fun verifyEmail(token: String, code: String): YmusicAccount

    /** Mails a reset code to the account's verified address, if it has one. Answers the same either way. */
    suspend fun recover(login: String)

    /** Sets the new password with the mailed code, ending every session, and signs this install in. */
    suspend fun recoverConfirm(login: String, code: String, newPassword: String, installId: String): SignedInSession

    suspend fun deleteAccount(token: String, password: String)

    /** A puzzle for a 428's [ticket]; null once the ticket is spent or gone, when only repeating the guarded call gets a new one. */
    suspend fun captcha(ticket: String): CaptchaChallenge?

    suspend fun solveCaptcha(id: String, x: Float, track: List<TrackPoint>): CaptchaAnswer
}
