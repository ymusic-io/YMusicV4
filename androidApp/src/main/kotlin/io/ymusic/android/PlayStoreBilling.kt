package io.ymusic.android

import android.app.Activity
import android.content.Context
import com.android.billingclient.api.BillingClient
import com.android.billingclient.api.BillingClient.BillingResponseCode
import com.android.billingclient.api.BillingClient.ProductType
import com.android.billingclient.api.BillingClientStateListener
import com.android.billingclient.api.BillingFlowParams
import com.android.billingclient.api.BillingResult
import com.android.billingclient.api.PendingPurchasesParams
import com.android.billingclient.api.ProductDetails
import com.android.billingclient.api.Purchase
import com.android.billingclient.api.QueryProductDetailsParams
import com.android.billingclient.api.QueryPurchasesParams
import io.ymusic.ui.StoreBilling
import io.ymusic.ui.StoreBillingException
import io.ymusic.ui.StorePrice
import io.ymusic.ui.StorePurchase
import io.ymusic.ui.StoreUpdate
import io.ymusic.ymix.YmixProduct
import io.ymusic.ymix.YmixProductKind
import kmpcommon.log.Logger
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import projectcommon.error.NETWORK_CODE
import projectcommon.error.TechnicalException
import java.util.concurrent.ConcurrentHashMap
import kotlin.coroutines.resume

/**
 * [StoreBilling] over the Google Play Billing Library. Never consumes or acknowledges: the service does that once
 * it has verified a purchase.
 */
internal class PlayStoreBilling(
    context: Context,
    /** The resumed activity Play's purchase sheet opens over. */
    private val activity: () -> Activity?,
    logger: Logger,
) : StoreBilling {
    private val log = logger.fork("play-billing")
    private val mutableUpdates = MutableSharedFlow<StoreUpdate>(extraBufferCapacity = 16)
    override val updates: Flow<StoreUpdate> = mutableUpdates.asSharedFlow()

    /** Product details from the last query, by product id: launching a purchase needs them. */
    private val details = ConcurrentHashMap<String, ProductDetails>()
    private val connecting = Mutex()

    private val client: BillingClient = BillingClient.newBuilder(context.applicationContext)
        .setListener { result, purchases -> onPurchasesUpdated(result, purchases) }
        .enablePendingPurchases(PendingPurchasesParams.newBuilder().enableOneTimeProducts().build())
        .enableAutoServiceReconnection()
        .build()

    override suspend fun prices(products: List<YmixProduct>): Map<String, StorePrice> {
        connected()
        val inApp = products.filter { it.kind == YmixProductKind.CONSUMABLE }.map { it.id }
        val subscriptions = products.filter { it.kind == YmixProductKind.SUBSCRIPTION }.map { it.id }
        return (queryDetails(inApp, ProductType.INAPP) + queryDetails(subscriptions, ProductType.SUBS))
            .mapNotNull { productDetails -> price(productDetails)?.let { productDetails.productId to it } }
            .toMap()
    }

    override suspend fun launchPurchase(product: YmixProduct, obfuscatedAccountId: String) {
        connected()
        val type = if (product.kind == YmixProductKind.SUBSCRIPTION) ProductType.SUBS else ProductType.INAPP
        val productDetails = details[product.id] ?: queryDetails(listOf(product.id), type).firstOrNull()
            ?: throw TechnicalException("E94011", "Play has no details for ${product.id}")
        val params = BillingFlowParams.ProductDetailsParams.newBuilder().setProductDetails(productDetails)
        if (type == ProductType.SUBS) {
            val offer = basePlanOffer(productDetails) ?: throw TechnicalException("E94011", "Play has no offer for ${product.id}")
            params.setOfferToken(offer.offerToken)
        }
        val flow = BillingFlowParams.newBuilder()
            .setProductDetailsParamsList(listOf(params.build()))
            .setObfuscatedAccountId(obfuscatedAccountId)
            .build()
        val result = withContext(Dispatchers.Main) {
            val host = activity() ?: throw IllegalStateException("no resumed activity for Play's purchase sheet")
            client.launchBillingFlow(host, flow)
        }
        when (result.responseCode) {
            BillingResponseCode.OK -> Unit
            BillingResponseCode.USER_CANCELED -> mutableUpdates.emit(StoreUpdate.Canceled)
            BillingResponseCode.ITEM_ALREADY_OWNED -> mutableUpdates.emit(StoreUpdate.AlreadyOwned)
            else -> throw failure(result, "launching the purchase of ${product.id}")
        }
    }

    override suspend fun ownedPurchases(): List<StorePurchase> {
        connected()
        return queryPurchases(ProductType.INAPP) + queryPurchases(ProductType.SUBS)
    }

    private fun onPurchasesUpdated(result: BillingResult, purchases: List<Purchase>?) {
        val update = when (result.responseCode) {
            BillingResponseCode.OK -> StoreUpdate.Purchases(purchases.orEmpty().map { it.toStorePurchase(subscription = null) })
            BillingResponseCode.USER_CANCELED -> StoreUpdate.Canceled
            BillingResponseCode.ITEM_ALREADY_OWNED -> StoreUpdate.AlreadyOwned
            else -> StoreUpdate.Failed(failure(result, "purchase"))
        }
        mutableUpdates.tryEmit(update)
    }

    private suspend fun connected() = connecting.withLock {
        if (client.isReady) return@withLock
        val result = suspendCancellableCoroutine { continuation ->
            client.startConnection(
                object : BillingClientStateListener {
                    override fun onBillingSetupFinished(result: BillingResult) {
                        if (continuation.isActive) continuation.resume(result)
                    }

                    override fun onBillingServiceDisconnected() = Unit
                },
            )
        }
        if (result.responseCode != BillingResponseCode.OK) throw failure(result, "connecting")
    }

    private suspend fun queryDetails(ids: List<String>, type: String): List<ProductDetails> {
        if (ids.isEmpty()) return emptyList()
        val params = QueryProductDetailsParams.newBuilder()
            .setProductList(ids.map { QueryProductDetailsParams.Product.newBuilder().setProductId(it).setProductType(type).build() })
            .build()
        val (result, found) = suspendCancellableCoroutine { continuation ->
            client.queryProductDetailsAsync(params) { result, found ->
                if (continuation.isActive) continuation.resume(result to found.productDetailsList)
            }
        }
        if (result.responseCode != BillingResponseCode.OK) throw failure(result, "querying $type product details")
        found.forEach { details[it.productId] = it }
        return found
    }

    private suspend fun queryPurchases(type: String): List<StorePurchase> {
        val params = QueryPurchasesParams.newBuilder().setProductType(type).build()
        val (result, purchases) = suspendCancellableCoroutine { continuation ->
            client.queryPurchasesAsync(params) { result, purchases ->
                if (continuation.isActive) continuation.resume(result to purchases)
            }
        }
        if (result.responseCode != BillingResponseCode.OK) throw failure(result, "querying $type purchases")
        return purchases.map { it.toStorePurchase(subscription = type == ProductType.SUBS) }
    }

    private fun price(productDetails: ProductDetails): StorePrice? = when (productDetails.productType) {
        ProductType.SUBS -> basePlanOffer(productDetails)?.pricingPhases?.pricingPhaseList?.lastOrNull()
            ?.let { StorePrice(it.formattedPrice, it.priceAmountMicros) }
        else -> productDetails.oneTimePurchaseOfferDetails?.let { StorePrice(it.formattedPrice, it.priceAmountMicros) }
    }

    /** The plain base plan (an offer without an offer id), else the first offer Play lists. */
    private fun basePlanOffer(productDetails: ProductDetails): ProductDetails.SubscriptionOfferDetails? {
        val offers = productDetails.subscriptionOfferDetails.orEmpty()
        return offers.firstOrNull { it.offerId == null } ?: offers.firstOrNull()
    }

    private fun Purchase.toStorePurchase(subscription: Boolean?): StorePurchase = StorePurchase(
        purchaseToken = purchaseToken,
        productIds = products,
        purchased = purchaseState == Purchase.PurchaseState.PURCHASED,
        acknowledged = isAcknowledged,
        subscription = subscription ?: products.any { details[it]?.productType == ProductType.SUBS } || isAutoRenewing,
        obfuscatedAccountId = accountIdentifiers?.obfuscatedAccountId,
    )

    /** A billing answer that isn't OK, as the store words it; logged here, where Play's own message is. */
    private fun failure(result: BillingResult, what: String): StoreBillingException {
        val code = when (result.responseCode) {
            BillingResponseCode.BILLING_UNAVAILABLE, BillingResponseCode.FEATURE_NOT_SUPPORTED -> StoreBillingException.PLAY_UNAVAILABLE
            in NETWORK_RESPONSES -> NETWORK_CODE
            else -> "E94010"
        }
        val error = StoreBillingException(code, "Play billing: $what answered ${result.responseCode} ${result.debugMessage}")
        log.log(Logger.Level.WARN, "Play billing: $what failed", error)
        return error
    }

    private companion object {
        @Suppress("DEPRECATION")
        val NETWORK_RESPONSES = setOf(
            BillingResponseCode.NETWORK_ERROR,
            BillingResponseCode.SERVICE_UNAVAILABLE,
            BillingResponseCode.SERVICE_DISCONNECTED,
            BillingResponseCode.SERVICE_TIMEOUT,
        )
    }
}
