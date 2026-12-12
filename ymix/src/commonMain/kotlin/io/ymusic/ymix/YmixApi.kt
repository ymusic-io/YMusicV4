package io.ymusic.ymix

import kmphttp.WebSocketEvent
import kotlinx.coroutines.flow.Flow
import projectcommon.error.CodedError
import projectcommon.error.NETWORK_CODE

/**
 * The service turned the call down for a reason the user can act on. [code] is `ymix:<reason>` for
 * the reasons this build words; a reason it doesn't know becomes a site code instead.
 */
class YmixRefusal(
    val reason: String,
    val status: Int,
    /** `cooldown`: when the video can be voted for again (server clock). */
    val until: Long? = null,
) : Exception("ymix service refused: $status $reason"),
    CodedError {
    override val code: String = if (reason in KNOWN_REASONS) "$REFUSAL_PREFIX$reason" else "E94003"
    override val userMessage: String? = null

    companion object {
        const val REFUSAL_PREFIX = "ymix:"

        /** The video filter's reasons, answered to a vote on a video that can't be a candidate. */
        val VIDEO_REASONS = setOf("not_found", "not_music", "too_short", "too_long", "live", "age", "region", "blocked")

        val KNOWN_REASONS = VIDEO_REASONS + setOf(
            "unknown_room",
            "unauthorized",
            "no_ticket",
            "refund_blocked",
            "room_not_allowed",
            "vote_banned",
            "locked",
            "cooldown",
            "not_premium",
            "muted",
            "too_fast",
            "empty",
            "unknown_message",
            "too_many",
            "unavailable",
            "not_leader",
            "invalid_purchase",
            "purchase_other_account",
            "billing_unavailable",
            "already_claimed",
            "not_licensed",
            "meta_required",
        )
    }
}

/**
 * A gateway or proxy answered [status] (one of [STATUSES]) for the service, without the service's own reason: the
 * service is away (a deploy, a restart). The network category: the user can only try again.
 */
class YmixGatewayFailure(val status: Int) :
    Exception("ymix service: a gateway answered $status"),
    CodedError {
    override val code: String = NETWORK_CODE
    override val userMessage: String? = null

    companion object {
        val STATUSES = 502..504
    }
}

/**
 * The ymix room service as the app sees it (docs/ymix/room-protocol.md). Failure is thrown:
 * [io.ymusic.ymusicaccount.CaptchaRequired] for a 428 (vote / chat), [YmixRefusal] for a
 * refusal, a kmpHttp transport failure when the service was never reached, [YmixGatewayFailure]
 * for a 502–504 without a reason, and a [projectcommon.error.TechnicalException] (E94xxx) for an
 * answer off the contract.
 */
interface YmixApi {
    /** The server clock, epoch ms, as the service at [origin] tells it (a leaf's origin; null = the API host). */
    suspend fun time(origin: String?): Long

    /** Global, the caller's country, then the busiest others. */
    suspend fun rooms(token: String?): YmixRoomList

    /** The account outside any room (`GET /v1/ymix/me`, answered for Global). */
    suspend fun me(token: String): YmixMe

    /** A ticket for the live channel's upgrade; null when the service answers 404. */
    suspend fun liveTicket(token: String): YmixLiveTicket?

    /**
     * Puts [amount] (≥ 1) tickets on [videoId]: the free ticket first when ready, then bought ones. [meta] is the app's own
     * reading of the video, sent as an unverified claim; a song the service has no metadata for is refused
     * `meta_required` without it. The account after the vote; the song's numbers come only from the live channel.
     */
    suspend fun vote(token: String, roomId: String, videoId: String, amount: Int, meta: YmixVideoMeta?, captchaToken: String?): YmixMe

    suspend fun chat(token: String, roomId: String, text: String, captchaToken: String?): YmixChatMessage

    suspend fun reportMessage(token: String, messageId: Long)

    /** The account's own message, for everyone. */
    suspend fun deleteMessage(token: String, messageId: Long)

    suspend fun block(token: String, userId: Long)

    suspend fun unblock(token: String, userId: Long)

    /** The live track [seq] can't be played here; the service skips it when enough listeners say so. */
    suspend fun reportUnplayable(token: String?, roomId: String, seq: Long)

    /** What the store sells (`GET /v1/billing/products`); a kind this build doesn't know is left out. */
    suspend fun products(): List<YmixProduct>

    /** The account's ticket history from [before] (a page's `next`, null for the newest); an entry kind this build doesn't know is left out. */
    suspend fun ticketHistory(token: String, before: String?): YmixPage<YmixTicketEntry>

    /** The account's Google Play purchases from [before]; a kind or state this build doesn't know is left out. */
    suspend fun purchases(token: String, before: String?): YmixPage<YmixPurchaseEntry>

    /**
     * Hands a Google Play purchase to the service, which verifies it with Play, credits it once per
     * [purchaseToken] and consumes / acknowledges it. [reattach] moves an active subscription that
     * another account bought to this one. [replaces] is the monthly coffee's token this one switches from: the
     * service cancels it at Play, where it runs out its paid month; a token it can't cancel is ignored.
     */
    suspend fun verifyGooglePurchase(token: String, purchaseToken: String, productId: String, reattach: Boolean, replaces: String?): YmixPurchaseResult

    /** Whether an account has claimed Premium as the Support Development buyer of this Google Play license. */
    suspend fun supporterClaimed(signedData: String, signature: String): Boolean

    /** Claims Premium, once per Support Development buyer, with the app's Google Play license. */
    suspend fun claimSupporter(token: String, signedData: String, signature: String): YmixPurchaseResult

    /**
     * The live channel: a web socket to the leaf [origin]'s `/v1/ymix/live` opened on
     * collect, with [authorization] (`Ticket …`, when signed in) on the upgrade.
     */
    fun live(origin: String, authorization: String?): Flow<WebSocketEvent>
}
