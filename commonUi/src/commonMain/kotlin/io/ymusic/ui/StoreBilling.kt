package io.ymusic.ui

import io.ymusic.ymix.YmixProduct
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
import projectcommon.error.CodedError

/** The Support Development app, which Play sells YMusic's products in: YMusic isn't on Play. */
enum class StoreApp {
    READY,

    /** Installed, but too old (or turned off) to answer. The store treats it as [MISSING]; the claim asks to update it. */
    OUTDATED,
    MISSING,
}

/** Google Play's signed word that this device's Google account owns the Support Development app; the service checks it. */
class StoreLicense(val signedData: String, val signature: String)

/**
 * Google Play Billing as the ymix store needs it, through the Support Development app, provided by the Android shell;
 * null on desktop and iOS, where the store says to buy in the Android app. It only talks to Play: handing a
 * purchase to the service, which consumes or acknowledges it, is [YmixPurchases]' job, never this one's.
 */
interface StoreBilling {
    /** Everything else here needs it [StoreApp.READY]. */
    val app: StateFlow<StoreApp>

    /** Opens the app's page on Google Play, to install or update it. */
    fun openAppPage()

    /** Null when the Google account doesn't own the app; throws when Play didn't say. */
    suspend fun license(): StoreLicense?

    /** Play's localized price per product id; a product Play doesn't know is missing from the map. */
    suspend fun prices(products: List<YmixProduct>): Map<String, StorePrice>

    /**
     * Opens Play's purchase sheet for [product], the purchase tagged with [obfuscatedAccountId]. Returns once
     * the sheet is up; how it ended arrives on [updates].
     */
    suspend fun launchPurchase(product: YmixProduct, obfuscatedAccountId: String)

    /** What Play reports from a purchase sheet, and any later change to a purchase while the app runs. */
    val updates: Flow<StoreUpdate>

    /** Every purchase Play still holds: unconsumed one-time products and active subscriptions; none without the app. */
    suspend fun ownedPurchases(): List<StorePurchase>

    /** Google Play's page of the Google account's subscription to [productId], where it is cancelled, resumed or paid. */
    fun subscriptionPage(productId: String): String
}

/** [formatted] as Play shows it ("$5.00"); [micros] for comparing packs. */
class StorePrice(val formatted: String, val micros: Long) {
    /** A price in the service's catalog, for when Play can't be asked: US dollars. */
    constructor(valueCents: Int) : this("$" + valueCents / 100 + "." + (valueCents % 100).toString().padStart(2, '0'), valueCents * 10_000L)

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

    /** The sheet is gone and didn't say how it ended. */
    data object Unknown : StoreUpdate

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
