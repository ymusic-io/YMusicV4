package io.ymusic.android

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.RemoteException
import io.ymusic.ui.StoreApp
import io.ymusic.ui.StoreBilling
import io.ymusic.ui.StoreBillingException
import io.ymusic.ui.StoreLicense
import io.ymusic.ui.StorePrice
import io.ymusic.ui.StorePurchase
import io.ymusic.ui.StoreUpdate
import io.ymusic.ymix.YmixProduct
import io.ymusic.ymix.YmixProductKind
import kmpcommon.log.Logger
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import projectcommon.error.NETWORK_CODE
import projectcommon.error.TechnicalException

/**
 * [StoreBilling] over the Support Development app ([SupportApp]): its provider answers license, prices and purchases,
 * its PurchaseActivity opens Play's sheet over YMusic. It answers YMusic's release signature alone (its debug build,
 * debug builds too). The names that cross are its Bridge.kt's.
 */
internal class SupportStore(
    private val context: Context,
    /** The resumed MainActivity, which Play's sheet opens over. */
    private val activity: () -> MainActivity?,
    logger: Logger,
) : StoreBilling {
    private val log = logger.fork("support-store")
    private val mutableApp = MutableStateFlow(look())
    override val app: StateFlow<StoreApp> = mutableApp.asStateFlow()
    private val mutableUpdates = MutableSharedFlow<StoreUpdate>(extraBufferCapacity = 16)
    override val updates: Flow<StoreUpdate> = mutableUpdates.asSharedFlow()

    /** The app may have been installed, updated or removed. */
    fun refresh() {
        mutableApp.value = look()
    }

    private fun look(): StoreApp = when {
        context.packageManager.resolveContentProvider(AUTHORITY, 0)?.packageName == SupportApp.PACKAGE -> StoreApp.READY
        SupportApp.installed(context) -> StoreApp.OUTDATED
        else -> StoreApp.MISSING
    }

    override fun openAppPage() {
        val pages = listOf("market://details?id=${SupportApp.PACKAGE}", "https://play.google.com/store/apps/details?id=${SupportApp.PACKAGE}")
            .map { Intent(Intent.ACTION_VIEW, Uri.parse(it)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK) }
        val opened = (activity() ?: context).startFirstActivity(*pages.toTypedArray())
        if (!opened) log.log(Logger.Level.WARN, "nothing on this device opens Google Play's page of the Support Development app")
    }

    override suspend fun license(): StoreLicense? {
        val answer = call("license")
        return when (answer.getString("license")) {
            "licensed" -> StoreLicense(answer.getString("signedData").orEmpty(), answer.getString("signature").orEmpty())
            "not_licensed" -> null
            else -> throw warned(StoreBillingException("E94014", "no license answer from Play: ${answer.getString("message")}"))
        }
    }

    override suspend fun prices(products: List<YmixProduct>): Map<String, StorePrice> {
        fun ids(kind: YmixProductKind) = ArrayList(products.filter { it.kind == kind }.map { it.id })
        val answer = call(
            "prices",
            Bundle().apply {
                putStringArrayList("inApp", ids(YmixProductKind.CONSUMABLE))
                putStringArrayList("subscriptions", ids(YmixProductKind.SUBSCRIPTION))
            },
        )
        answer.requireOk("prices")
        return answer.bundles("prices").mapNotNull { price ->
            val productId = price.getString("product") ?: return@mapNotNull null
            productId to StorePrice(price.getString("price").orEmpty(), price.getLong("priceMicros"))
        }.toMap()
    }

    override suspend fun ownedPurchases(): List<StorePurchase> {
        if (app.value != StoreApp.READY) return emptyList()
        val answer = call("purchases")
        answer.requireOk("purchases")
        return answer.purchases()
    }

    override fun subscriptionPage(productId: String): String =
        "https://play.google.com/store/account/subscriptions?sku=$productId&package=${SupportApp.PACKAGE}"

    override suspend fun launchPurchase(product: YmixProduct, obfuscatedAccountId: String) {
        val intent = Intent()
            .setComponent(ComponentName(SupportApp.PACKAGE, "${SupportApp.PACKAGE}.bridge.PurchaseActivity"))
            .putExtra("product", product.id)
            .putExtra("subscription", product.kind == YmixProductKind.SUBSCRIPTION)
            .putExtra("account", obfuscatedAccountId)
        withContext(Dispatchers.Main) {
            val host = activity() ?: throw IllegalStateException("no resumed activity for Play's purchase sheet")
            try {
                host.startPurchase(intent)
            } catch (e: ActivityNotFoundException) {
                throw noAnswer("purchase", e)
            }
        }
    }

    /** The purchase activity is gone. */
    fun onPurchaseResult(resultCode: Int, data: Intent?) {
        val answer = data?.extras
        val update = if (resultCode != Activity.RESULT_OK || answer == null) {
            StoreUpdate.Unknown
        } else {
            when (val responseCode = answer.getInt("responseCode", ERROR)) {
                OK -> StoreUpdate.Purchases(answer.purchases())
                USER_CANCELED -> StoreUpdate.Canceled
                ITEM_ALREADY_OWNED -> StoreUpdate.AlreadyOwned
                else -> StoreUpdate.Failed(refusal(responseCode, answer.getString("message"), "purchase"))
            }
        }
        mutableUpdates.tryEmit(update)
    }

    private suspend fun call(method: String, extras: Bundle? = null): Bundle = withContext(Dispatchers.IO) {
        try {
            // Unstable: a stable client's process is killed along with the provider's.
            context.contentResolver.acquireUnstableContentProviderClient(AUTHORITY)?.use { it.call(method, null, extras) }
        } catch (e: RemoteException) {
            throw noAnswer(method, e)
        } catch (e: SecurityException) {
            throw noAnswer(method, e)
        } ?: throw noAnswer(method, null)
    }

    private fun Bundle.requireOk(what: String) {
        val responseCode = getInt("responseCode", ERROR)
        if (responseCode != OK) throw refusal(responseCode, getString("message"), what)
    }

    @Suppress("DEPRECATION")
    private fun Bundle.bundles(key: String): List<Bundle> = getParcelableArrayList<Bundle>(key).orEmpty()

    private fun Bundle.purchases(): List<StorePurchase> = bundles("purchases").mapNotNull { purchase ->
        StorePurchase(
            purchaseToken = purchase.getString("token") ?: return@mapNotNull null,
            productIds = purchase.getStringArrayList("products").orEmpty(),
            purchased = purchase.getBoolean("purchased"),
            acknowledged = purchase.getBoolean("acknowledged"),
            subscription = purchase.getBoolean("subscription"),
            obfuscatedAccountId = purchase.getString("account"),
        )
    }

    private fun noAnswer(what: String, cause: Throwable?) =
        warned(TechnicalException("E94013", "the Support Development app didn't answer $what", cause = cause))

    /** Play's answer that isn't OK, as the store words it. */
    private fun refusal(responseCode: Int, message: String?, what: String): StoreBillingException {
        val code = when (responseCode) {
            BILLING_UNAVAILABLE, FEATURE_NOT_SUPPORTED, SERVICE_DISCONNECTED -> StoreBillingException.PLAY_UNAVAILABLE
            in NETWORK_RESPONSES -> NETWORK_CODE
            ITEM_UNAVAILABLE -> "E94011"
            else -> "E94010"
        }
        return warned(StoreBillingException(code, "Play billing: $what answered $responseCode $message"))
    }

    private fun <T : Throwable> warned(error: T): T = error.also { log.log(Logger.Level.WARN, "the Support Development app's answer failed", it) }

    private companion object {
        const val AUTHORITY = "${SupportApp.PACKAGE}.bridge"

        // Play Billing's BillingResponseCode.
        const val OK = 0
        const val USER_CANCELED = 1
        const val BILLING_UNAVAILABLE = 3
        const val ITEM_UNAVAILABLE = 4
        const val ERROR = 6
        const val ITEM_ALREADY_OWNED = 7
        const val FEATURE_NOT_SUPPORTED = -2

        /** Play reconnects on its own: still there, it can't be reached on this device (no Google account). */
        const val SERVICE_DISCONNECTED = -1

        /** SERVICE_UNAVAILABLE, NETWORK_ERROR, SERVICE_TIMEOUT. */
        val NETWORK_RESPONSES = setOf(2, 12, -3)
    }
}
