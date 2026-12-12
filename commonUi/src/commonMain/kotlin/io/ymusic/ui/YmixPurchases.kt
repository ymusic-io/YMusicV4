package io.ymusic.ui

import io.ymusic.settings.AppSettings
import io.ymusic.settings.SettingsStore
import io.ymusic.settings.flow
import io.ymusic.settings.put
import io.ymusic.ymix.YmixBadge
import io.ymusic.ymix.YmixMe
import io.ymusic.ymix.YmixProduct
import io.ymusic.ymix.YmixRefusal
import io.ymusic.ymix.YmixStore
import io.ymusic.ymusicaccount.YmusicAccountState
import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import projectcommon.error.errorCode
import projectcommon.log.captureUnlessEnvironmental

/** How many coffees a coffee product is: the number its id ends with (`coffee_3`, `coffee_monthly_3`). */
internal fun coffeeCount(productId: String): Int? = productId.substringAfterLast('_').toIntOrNull()

internal const val MONTHLY_COFFEE_PREFIX = "coffee_monthly_"

/** A monthly coffee on this device's Google account: Play's [purchase] of [productId], [coffees] a month. */
class MonthlyCoffee(val purchase: StorePurchase, val productId: String, val coffees: Int)

/**
 * The plan of the paid monthly coffees Play lists: one no plan change [replaced] (any when every one was), the most
 * coffees of those.
 */
internal fun currentMonthlyCoffee(owned: List<StorePurchase>, replaced: Set<String>): MonthlyCoffee? {
    val plans = owned.mapNotNull { purchase ->
        if (!purchase.subscription || !purchase.purchased) return@mapNotNull null
        val productId = purchase.productIds.firstOrNull { it.startsWith(MONTHLY_COFFEE_PREFIX) } ?: return@mapNotNull null
        MonthlyCoffee(purchase, productId, coffeeCount(productId) ?: return@mapNotNull null)
    }
    return plans.filter { it.purchase.purchaseToken !in replaced }.ifEmpty { plans }.maxByOrNull { it.coffees }
}

/** [captureUnlessEnvironmental] for a store job: Play billing missing on the device and the service's refusals are
 *  the user's to act on, so they stay warnings too. */
internal fun Logger.captureStoreFailure(error: Throwable, message: String) {
    if (error is YmixRefusal || error.errorCode() == StoreBillingException.PLAY_UNAVAILABLE) {
        log(Logger.Level.WARN, message, error)
    } else {
        captureUnlessEnvironmental(error, message)
    }
}

/** How a purchase ended, for the store to say. */
sealed interface StoreOutcome {
    /**
     * The service credited [productId]: [tickets] added, the account after it, [me]; [premiumAwarded] when it made the
     * account Premium, [badgeAwarded] the badge it newly reached, [badgeBefore] the account's badge before it.
     */
    class Granted(
        val productId: String,
        val tickets: Int,
        val me: YmixMe,
        val premiumAwarded: Boolean,
        val badgeAwarded: YmixBadge?,
        val badgeBefore: YmixBadge?,
    ) : StoreOutcome

    /** Play waits for the payment; the purchase is handed over once it is paid. */
    data object Pending : StoreOutcome

    class Failed(val error: Throwable) : StoreOutcome
}

/**
 * Play purchases → the service, one per ymix service ([YmixServices.purchases]): every paid purchase Play
 * reports is handed to [YmixStore.verifyGooglePurchase], which credits, consumes and acknowledges it on
 * the server. Play refunds what is not acknowledged within 3 days, so [recheck] — on start, on sign-in,
 * and whenever the app is back on screen — hands over again whatever Play still holds unfinished. A
 * subscription another ymusic account owns becomes [moveOffer]. [badgeNow] reads the account's badge, kept from before a
 * hand-over for the thank-you. [monthly] is the device's monthly coffee; a change of plan carries the plan it replaces
 * to the service, kept in [settings] until handed over.
 */
class YmixPurchases(
    private val billing: StoreBilling,
    private val store: YmixStore,
    private val accounts: YmusicAccounts,
    private val settings: SettingsStore,
    private val scope: CoroutineScope,
    logger: Logger?,
    private val badgeNow: () -> YmixBadge? = { null },
) {
    private val log = logger?.fork("ymix-purchases")
    private val handOver = Mutex()

    /** Guards [AppSettings.ymixCoffeeChanges] and [AppSettings.ymixReplacedCoffees]; never held while taking [handOver]. */
    private val planChanges = Mutex()

    /** (account id, token) the service verified in this process: a replay would only repeat its grant. */
    private val verified = mutableSetOf<Pair<Long, String>>()

    /** (account id, token) the service refused for good in this process: a replay would only fail again. */
    private val refused = mutableSetOf<Pair<Long, String>>()

    /** (account id, token) → the error codes of its failures shown to the user in this process: a recheck repeats none. */
    private val failuresShown = mutableMapOf<Pair<Long, String>, MutableSet<String?>>()

    private val mutableOutcomes = MutableSharedFlow<StoreOutcome>(extraBufferCapacity = 8)
    val outcomes: SharedFlow<StoreOutcome> = mutableOutcomes.asSharedFlow()

    private val mutableConfirming = MutableStateFlow(false)

    /** A purchase is being handed to the service. */
    val confirming: StateFlow<Boolean> = mutableConfirming.asStateFlow()

    private val mutableMoveOffer = MutableStateFlow<StorePurchase?>(null)

    /** An active subscription on this device's Google account that another ymusic account owns. */
    val moveOffer: StateFlow<StorePurchase?> = mutableMoveOffer.asStateFlow()

    private val mutableMonthly = MutableStateFlow<MonthlyCoffee?>(null)

    /** The monthly coffee on this device's Google account, whichever ymusic account is signed in; null until Play is read. */
    val monthly: StateFlow<MonthlyCoffee?> = mutableMonthly.asStateFlow()

    init {
        scope.launch { billing.updates.collect(::onUpdate) }
        scope.launch {
            accounts.state.map { (it as? YmusicAccountState.SignedIn)?.account?.id }.distinctUntilChanged().collect { accountId ->
                mutableMoveOffer.value = null
                if (accountId != null) recheck()
            }
        }
    }

    /**
     * Hands over what Play still holds unfinished, unasked: a failure already shown for a purchase isn't said again.
     * [monthly] is read again with it.
     */
    fun recheck() = handOverUnfinished(userStarted = false)

    /** Reads [monthly] from Play again: a page showing it opened. */
    fun refreshMonthly() {
        scope.launch { readOwned()?.let { updateMonthly(it) } }
    }

    /** [StoreBilling.subscriptionPage]. */
    fun subscriptionPage(productId: String): String = billing.subscriptionPage(productId)

    private suspend fun readOwned(): List<StorePurchase>? = try {
        billing.ownedPurchases()
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        log?.captureStoreFailure(e, "ymix: reading Play's purchases failed")
        null
    }

    private fun handOverUnfinished(userStarted: Boolean) {
        scope.launch {
            val owned = readOwned() ?: return@launch
            updateMonthly(owned)
            val accountId = signedInId() ?: return@launch
            val mine = YmixStore.obfuscatedAccountId(accountId)
            for (purchase in owned) {
                if (!purchase.purchased) continue
                when {
                    !purchase.subscription || !purchase.acknowledged -> verify(purchase, reattach = false, userStarted)
                    purchase.obfuscatedAccountId != null &&
                        purchase.obfuscatedAccountId != mine &&
                        handOver.withLock { (accountId to purchase.purchaseToken) !in verified } ->
                        mutableMoveOffer.value = purchase
                }
            }
        }
    }

    /**
     * Opens Play's sheet for [product]; the outcome arrives on [outcomes]. A monthly coffee bought in place of [replacing]
     * is handed over with that plan's token, kept across restarts until the service has it. Throws when the sheet can't
     * open.
     */
    suspend fun buy(product: YmixProduct, replacing: MonthlyCoffee? = null) {
        val accountId = signedInId() ?: throw YmixRefusal("unauthorized", 401)
        if (product.id.startsWith(MONTHLY_COFFEE_PREFIX)) {
            planChanges.withLock {
                val changes = coffeeChanges()
                val replaced = replacing?.purchase?.purchaseToken
                val updated = if (replaced != null) changes + (product.id to replaced) else changes - product.id
                if (updated != changes) saveCoffeeChanges(updated)
            }
        }
        billing.launchPurchase(product, YmixStore.obfuscatedAccountId(accountId))
    }

    /** Moves [moveOffer]'s subscription to the signed-in account. */
    fun moveHere() {
        val purchase = moveOffer.value ?: return
        scope.launch { verify(purchase, reattach = true, userStarted = true) }
    }

    private fun onUpdate(update: StoreUpdate) {
        when (update) {
            is StoreUpdate.Purchases -> update.purchases.forEach { purchase ->
                if (purchase.purchased) {
                    scope.launch { verify(purchase, reattach = false, userStarted = true) }
                } else {
                    mutableOutcomes.tryEmit(StoreOutcome.Pending)
                }
            }
            StoreUpdate.AlreadyOwned, StoreUpdate.Unknown -> handOverUnfinished(userStarted = true)
            StoreUpdate.Canceled -> Unit
            is StoreUpdate.Failed -> {
                log?.captureStoreFailure(update.error, "ymix: Play purchase failed")
                mutableOutcomes.tryEmit(StoreOutcome.Failed(update.error))
            }
        }
    }

    private suspend fun verify(purchase: StorePurchase, reattach: Boolean, userStarted: Boolean) = handOver.withLock {
        val accountId = signedInId() ?: return@withLock
        val key = accountId to purchase.purchaseToken
        if (!reattach && (key in verified || key in refused)) return@withLock
        val productId = purchase.productIds.firstOrNull() ?: return@withLock
        val replaces = coffeeChanges()[productId]?.takeIf { purchase.subscription && !reattach && it != purchase.purchaseToken }
        mutableConfirming.value = true
        val badgeBefore = badgeNow()
        try {
            val result = store.verifyGooglePurchase(purchase.purchaseToken, productId, reattach, replaces)
            verified += key
            refused -= key
            failuresShown -= key
            if (replaces != null) changeHandedOver(productId, replaces)
            if (purchase.subscription) {
                mutableMoveOffer.value = null
                refreshMonthly()
            }
            mutableOutcomes.tryEmit(StoreOutcome.Granted(productId, result.granted, result.me, result.premiumAwarded, result.badgeAwarded, badgeBefore))
        } catch (e: CancellationException) {
            throw e
        } catch (refusal: YmixRefusal) {
            log?.log(Logger.Level.WARN, "ymix: the service refused a Play purchase of $productId", refusal)
            // Final for this account: the token is not a paid purchase of it, or a consumable another account holds.
            val refusedForGood = refusal.reason == "invalid_purchase" || (refusal.reason == "purchase_other_account" && !purchase.subscription)
            if (refusedForGood) refused += key
            if (refusal.reason == "purchase_other_account" && purchase.subscription && !reattach) {
                mutableMoveOffer.value = purchase
            }
            reportFailure(key, refusal, always = userStarted || refusedForGood)
        } catch (e: Exception) {
            log?.captureUnlessEnvironmental(e, "ymix: handing a Play purchase of $productId to the service failed")
            reportFailure(key, e, always = userStarted)
        } finally {
            mutableConfirming.value = false
        }
    }

    /** Says [error]; unless [always], only when the user wasn't shown this failure of [key]'s purchase yet. */
    private fun reportFailure(key: Pair<Long, String>, error: Throwable, always: Boolean) {
        val code = error.errorCode()
        if (!always && failuresShown[key]?.contains(code) == true) return
        mutableOutcomes.tryEmit(StoreOutcome.Failed(error))
        // Without a collector the outcome is dropped unseen: the next recheck says it.
        if (mutableOutcomes.subscriptionCount.value > 0) failuresShown.getOrPut(key) { mutableSetOf() } += code
    }

    /**
     * [monthly] from Play's [owned] purchases. A change whose new plan Play lists acknowledged reached the service, though
     * its answer may not have; a replaced plan or a change is forgotten once Play stops listing the plan it replaces.
     */
    private suspend fun updateMonthly(owned: List<StorePurchase>) = planChanges.withLock {
        // Without the app Play's list is empty, not authoritative.
        if (billing.app.value != StoreApp.READY) {
            mutableMonthly.value = null
            return@withLock
        }
        val listed = owned.mapTo(HashSet()) { it.purchaseToken }
        val replacedBefore = settings.flow(AppSettings.ymixReplacedCoffees).value
        val changes = coffeeChanges()
        val handedOver = changes.filter { (productId, replaced) ->
            owned.any { purchase ->
                purchase.subscription && purchase.acknowledged && productId in purchase.productIds &&
                    purchase.purchaseToken != replaced && purchase.purchaseToken !in replacedBefore
            }
        }
        val replaced = (replacedBefore + handedOver.values).filterTo(LinkedHashSet()) { it in listed }
        val pending = (changes - handedOver.keys).filterValues { it in listed }
        if (replaced != replacedBefore) settings.put(AppSettings.ymixReplacedCoffees, replaced)
        if (pending != changes) saveCoffeeChanges(pending)
        mutableMonthly.value = currentMonthlyCoffee(owned, replaced)
    }

    private suspend fun changeHandedOver(productId: String, replaced: String) = planChanges.withLock {
        val changes = coffeeChanges()
        if (changes[productId] == replaced) saveCoffeeChanges(changes - productId)
        settings.put(AppSettings.ymixReplacedCoffees, settings.flow(AppSettings.ymixReplacedCoffees).value + replaced)
    }

    /** New monthly coffee product id → the purchase token of the plan it replaces. */
    private fun coffeeChanges(): Map<String, String> = settings.flow(AppSettings.ymixCoffeeChanges).value.mapNotNull { entry ->
        val productId = entry.substringBefore(' ', "")
        val replaced = entry.substringAfter(' ', "")
        if (productId.isEmpty() || replaced.isEmpty()) null else productId to replaced
    }.toMap()

    private suspend fun saveCoffeeChanges(changes: Map<String, String>) =
        settings.put(AppSettings.ymixCoffeeChanges, changes.mapTo(LinkedHashSet()) { (productId, replaced) -> "$productId $replaced" })

    private fun signedInId(): Long? = (accounts.state.value as? YmusicAccountState.SignedIn)?.account?.id
}
