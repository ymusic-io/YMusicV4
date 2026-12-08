package io.ymusic.ui

import io.ymusic.ymix.YmixProduct
import kotlinx.coroutines.flow.Flow
import projectcommon.error.CodedError

/**
 * Google Play Billing as the ymix store needs it, provided by the Android shell; null on
 * desktop and iOS, where the store says to buy in the Android app. It only talks to Play: handing a
 * purchase to the service, which consumes or acknowledges it, is [YmixPurchases]' job, never this one's.
 */
interface StoreBilling {
    /** Play's localized price per product id; a product Play doesn't know is missing from the map. */
    suspend fun prices(products: List<YmixProduct>): Map<String, StorePrice>

    /**
     * Opens Play's purchase sheet for [product], the purchase tagged with [obfuscatedAccountId]. Returns once
     * the sheet is up; how it ended arrives on [updates].
     */
    suspend fun launchPurchase(product: YmixProduct, obfuscatedAccountId: String)

    /** What Play reports from a purchase sheet, and any later change to a purchase while the app runs. */
    val updates: Flow<StoreUpdate>

    /** Every purchase Play still holds: unconsumed one-time products and active subscriptions. */
    suspend fun ownedPurchases(): List<StorePurchase>
}

/** [formatted] as Play shows it ("$5.00"); [micros] for comparing packs. */
class StorePrice(val formatted: String, val micros: Long) {
    /** What the app shows: [formatted] without the zero cents of a whole amount, "$5" for "$5.00", "5 €" for "5,00 €". */
    val shown: String = wholeAmount(formatted)
}

private fun wholeAmount(formatted: String): String {
    val last = formatted.indexOfLast { it.isDigit() }
    if (last < 3) return formatted
    val zeroCents = formatted[last].digitToIntOrNull() == 0 && formatted[last - 1].digitToIntOrNull() == 0
    if (!zeroCents || formatted[last - 2] !in DECIMAL_SEPARATORS || !formatted[last - 3].isDigit()) return formatted
    return formatted.removeRange(last - 2, last + 1)
}

private const val DECIMAL_SEPARATORS = ".,\u066B"

class StorePurchase(
    val purchaseToken: String,
    val productIds: List<String>,
    /** Paid; false while Play waits for the payment (a pending purchase), which is never handed over. */
    val purchased: Boolean,
    /** The service has acknowledged it (a subscription); a consumable is gone from Play once consumed. */
    val acknowledged: Boolean,
    val subscription: Boolean,
    /** The hash of the ymusic account it was bought for; null for a purchase made without one. */
    val obfuscatedAccountId: String?,
)

sealed interface StoreUpdate {
    class Purchases(val purchases: List<StorePurchase>) : StoreUpdate

    data object Canceled : StoreUpdate

    /** Play already holds this product for the Google account (an active subscription, an unconsumed pack). */
    data object AlreadyOwned : StoreUpdate

    class Failed(val error: Throwable) : StoreUpdate
}

/** Google Play turned a billing call down. [code] is a category the store words, or a site code. */
class StoreBillingException(override val code: String, message: String) :
    Exception(message),
    CodedError {
    override val userMessage: String? = null

    companion object {
        /** Play Billing isn't available here: no Play Store, an old one, or no Google account on the device. */
        const val PLAY_UNAVAILABLE = "store:play_unavailable"
    }
}
