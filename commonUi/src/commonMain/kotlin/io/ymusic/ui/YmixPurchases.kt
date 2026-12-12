package io.ymusic.ui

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
 * hand-over for the thank-you.
 */
class YmixPurchases(
    private val billing: StoreBilling,
    private val store: YmixStore,
    private val accounts: YmusicAccounts,
    private val scope: CoroutineScope,
    logger: Logger?,
    private val badgeNow: () -> YmixBadge? = { null },
) {
    private val log = logger?.fork("ymix-purchases")
    private val handOver = Mutex()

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

    init {
        scope.launch { billing.updates.collect(::onUpdate) }
        scope.launch {
            accounts.state.map { (it as? YmusicAccountState.SignedIn)?.account?.id }.distinctUntilChanged().collect { accountId ->
                mutableMoveOffer.value = null
                if (accountId != null) recheck()
            }
        }
    }

    /** Hands over what Play still holds unfinished, unasked: a failure already shown for a purchase isn't said again. */
    fun recheck() = handOverUnfinished(userStarted = false)

    private fun handOverUnfinished(userStarted: Boolean) {
        scope.launch {
            val accountId = signedInId() ?: return@launch
            val owned = try {
                billing.ownedPurchases()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                log?.captureStoreFailure(e, "ymix: reading Play's purchases failed")
                return@launch
            }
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

    /** Opens Play's sheet for [product]; the outcome arrives on [outcomes]. Throws when the sheet can't open. */
    suspend fun buy(product: YmixProduct) {
        val accountId = signedInId() ?: throw YmixRefusal("unauthorized", 401)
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
        mutableConfirming.value = true
        val badgeBefore = badgeNow()
        try {
            val result = store.verifyGooglePurchase(purchase.purchaseToken, productId, reattach)
            verified += key
            refused -= key
            failuresShown -= key
            if (purchase.subscription) mutableMoveOffer.value = null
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

    private fun signedInId(): Long? = (accounts.state.value as? YmusicAccountState.SignedIn)?.account?.id
}
