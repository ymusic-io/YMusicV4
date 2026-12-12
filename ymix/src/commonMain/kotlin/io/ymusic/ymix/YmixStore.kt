package io.ymusic.ymix

import io.ymusic.ymusicaccount.YmusicAccounts
import okio.ByteString.Companion.encodeUtf8

/**
 * The store's service half: what is for sale, and handing a Google Play purchase over to be verified
 * and credited. The account the service answers with lands in [YmixRoom.state] at once.
 */
class YmixStore(
    private val api: YmixApi,
    private val accounts: YmusicAccounts?,
    private val room: YmixRoom,
) {
    suspend fun products(): List<YmixProduct> = api.products()

    suspend fun ticketHistory(before: String?): YmixPage<YmixTicketEntry> = authed { api.ticketHistory(it, before) }

    suspend fun purchases(before: String?): YmixPage<YmixPurchaseEntry> = authed { api.purchases(it, before) }

    private suspend fun <T> authed(call: suspend (token: String) -> T): T {
        val token = accounts?.sessionToken() ?: throw YmixRefusal("unauthorized", 401)
        try {
            return call(token)
        } catch (refusal: YmixRefusal) {
            if (refusal.reason == "unauthorized") accounts.sessionEnded(token)
            throw refusal
        }
    }

    suspend fun verifyGooglePurchase(purchaseToken: String, productId: String, reattach: Boolean = false, replaces: String? = null): YmixPurchaseResult =
        credited { api.verifyGooglePurchase(it, purchaseToken, productId, reattach, replaces) }

    suspend fun supporterClaimed(signedData: String, signature: String): Boolean = api.supporterClaimed(signedData, signature)

    suspend fun claimSupporter(signedData: String, signature: String): YmixPurchaseResult =
        credited { api.claimSupporter(it, signedData, signature) }

    private suspend fun credited(call: suspend (token: String) -> YmixPurchaseResult): YmixPurchaseResult = authed { token ->
        call(token).also { if (accounts?.sessionToken() == token) room.applyAccount(it.me) }
    }

    companion object {
        /** The `obfuscatedAccountId` every Play purchase carries: lowercase hex sha256 of the account id (64 chars). */
        fun obfuscatedAccountId(accountId: Long): String = accountId.toString().encodeUtf8().sha256().hex()
    }
}
