package io.ymusic.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.settings.AppSettings
import io.ymusic.settings.SettingsStore
import io.ymusic.settings.flow
import io.ymusic.settings.put
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_close
import io.ymusic.ui.resources.ymix_claim_body
import io.ymusic.ui.resources.ymix_claim_later
import io.ymusic.ui.resources.ymix_claim_title
import io.ymusic.ui.resources.ymix_claim_update_body
import io.ymusic.ui.resources.ymix_store_app_open
import io.ymusic.ui.resources.ymusic_account_row_signed_in
import io.ymusic.ymix.YmixPurchaseResult
import io.ymusic.ymix.YmixRefusal
import io.ymusic.ymix.YmixStore
import io.ymusic.ymusicaccount.YmusicAccountState
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.stringResource

/**
 * "Claim Premium": this device has the Support Development app, and no ymusic account has claimed with its Play license.
 * One per ymix service ([YmixServices.supporterClaim]).
 */
class SupporterClaim(
    private val billing: StoreBilling,
    private val store: YmixStore,
    private val settings: SettingsStore,
    scope: CoroutineScope,
    logger: Logger?,
) {
    private val log = logger?.fork("supporter-claim")
    private val answer = settings.flow(AppSettings.ymixSupporterClaim)
    private val mutablePrompting = MutableStateFlow(false)
    private val mutableUpdating = MutableStateFlow(false)

    /** The prompt is up. */
    val prompting: StateFlow<Boolean> = mutablePrompting.asStateFlow()

    /** The prompt to update the app first is up: it can't answer for its license yet ([StoreApp.OUTDATED]). */
    val updating: StateFlow<Boolean> = mutableUpdating.asStateFlow()

    /** Put off, for the account page to offer it again. */
    val putOff: StateFlow<Boolean> = combine(billing.app, answer) { app, said -> app != StoreApp.MISSING && said == LATER }
        .stateIn(scope, SharingStarted.Eagerly, billing.app.value != StoreApp.MISSING && answer.value == LATER)

    private var unclaimed = false

    /**
     * Once [signedIn] and until they have answered: asks to update an [StoreApp.OUTDATED] app; with a [StoreApp.READY]
     * one (or one just updated from that prompt), prompts once Google and the service say the license is there and unclaimed.
     */
    suspend fun check(app: StoreApp, signedIn: Boolean) {
        if (app == StoreApp.MISSING) return forget()
        val updated = app == StoreApp.READY && mutableUpdating.value
        mutableUpdating.value = signedIn && app == StoreApp.OUTDATED && (answer.value.isEmpty() || mutableUpdating.value)
        if (!signedIn || app != StoreApp.READY || (answer.value.isNotEmpty() && !updated) || unclaimed) return
        try {
            val license = billing.license() ?: return
            if (store.supporterClaimed(license.signedData, license.signature)) {
                settings.put(AppSettings.ymixSupporterClaim, CLAIMED)
            } else {
                unclaimed = true
                mutablePrompting.value = true
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            log?.log(Logger.Level.WARN, "asking whether Premium is claimed failed; the next start asks again", e)
        }
    }

    /** Another Google account may install the app next. */
    private suspend fun forget() {
        unclaimed = false
        mutablePrompting.value = false
        mutableUpdating.value = false
        if (answer.value.isNotEmpty()) settings.put(AppSettings.ymixSupporterClaim, "")
    }

    fun prompt() {
        if (billing.app.value == StoreApp.READY) mutablePrompting.value = true else mutableUpdating.value = true
    }

    suspend fun dismiss() {
        mutablePrompting.value = false
        mutableUpdating.value = false
        if (answer.value != CLAIMED) settings.put(AppSettings.ymixSupporterClaim, LATER)
    }

    /** Claims for the signed-in account. */
    suspend fun claim(): YmixPurchaseResult {
        val license = billing.license() ?: throw YmixRefusal("not_licensed", 403)
        val result = try {
            store.claimSupporter(license.signedData, license.signature)
        } catch (refusal: YmixRefusal) {
            if (refusal.reason == "already_claimed") settings.put(AppSettings.ymixSupporterClaim, CLAIMED)
            throw refusal
        }
        settings.put(AppSettings.ymixSupporterClaim, CLAIMED)
        mutablePrompting.value = false
        return result
    }

    private companion object {
        const val LATER = "later"
        const val CLAIMED = "claimed"
    }
}

/**
 * The "Claim Premium" prompt ([SupporterClaim]) for the signed-in account, which it names; then the thank-you a purchase
 * gets.
 */
@Composable
internal fun SupporterClaimDialog(graph: AppGraph, ymix: YmixServices, onOpenYmix: () -> Unit) {
    val claim = ymix.supporterClaim ?: return
    val accounts = ymix.accounts
    val billing = graph.storeBilling ?: return
    val app by billing.app.collectAsStateWithLifecycle()
    val prompting by claim.prompting.collectAsStateWithLifecycle()
    val updating by claim.updating.collectAsStateWithLifecycle()
    val account = (accounts.state.collectAsStateWithLifecycle().value as? YmusicAccountState.SignedIn)?.account
    val log = remember(graph) { graph.logger?.fork("supporter-claim") }
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<Throwable?>(null) }
    var thanks by remember { mutableStateOf<PurchaseThanks?>(null) }
    var addingEmail by remember { mutableStateOf(false) }
    val signedIn = account != null
    LaunchedEffect(claim, app, signedIn) { claim.check(app, signedIn) }

    val dismiss: () -> Unit = {
        error = null
        scope.launch { claim.dismiss() }
    }
    val submit: () -> Unit = {
        error = null
        busy = true
        scope.launch {
            val badgeBefore = ymix.room.me.value?.badge
            try {
                val result = claim.claim()
                if (result.granted > 0) {
                    thanks = PurchaseThanks(null, result.granted, result.premiumAwarded, result.badgeAwarded, badgeBefore?.takeIf { it != result.badgeAwarded })
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                log?.captureStoreFailure(e, "claiming Premium failed")
                error = e
            } finally {
                busy = false
            }
        }
    }

    val current = thanks
    when {
        current != null -> AccountSheet({ thanks = null }) {
            YmixPage(null, onBack = { thanks = null }, close = true) {
                PurchaseThanksBody(
                    current,
                    account?.nickname,
                    onSpend = {
                        thanks = null
                        onOpenYmix()
                    },
                    onAddEmail = if (account != null && account.email == null) ({ addingEmail = true }) else null,
                    onDone = { thanks = null },
                )
            }
        }
        updating && account != null -> ElevatedBarDialog(
            title = stringResource(Res.string.ymix_claim_title),
            onDismiss = dismiss,
            dismissOnClickOutside = false,
            canScrollBackward = false,
            canScrollForward = false,
            maxWidth = 420.dp,
            buttons = {
                DialogSecondaryButton(stringResource(Res.string.ymix_claim_later), onClick = dismiss)
                TextButton(onClick = billing::openAppPage) { Text(stringResource(Res.string.ymix_store_app_open), color = YmixAccent) }
            },
        ) {
            Text(
                stringResource(Res.string.ymix_claim_update_body),
                style = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, color = DesignColors.Ink),
                modifier = Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space16),
            )
        }
        prompting && account != null -> ElevatedBarDialog(
            title = stringResource(Res.string.ymix_claim_title),
            onDismiss = dismiss,
            dismissOnClickOutside = false,
            canScrollBackward = false,
            canScrollForward = false,
            maxWidth = 420.dp,
            buttons = {
                if ((error as? YmixRefusal)?.reason in FINAL_REFUSALS) {
                    DialogSecondaryButton(stringResource(Res.string.cd_close), onClick = dismiss)
                } else {
                    DialogSecondaryButton(stringResource(Res.string.ymix_claim_later), enabled = !busy, onClick = dismiss)
                    TextButton(onClick = submit, enabled = !busy) {
                        Text(stringResource(Res.string.ymix_claim_title), color = if (busy) DesignColors.InkSoft else YmixAccent)
                    }
                }
            },
        ) {
            Column(
                Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space16),
                verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space4),
            ) {
                Text(stringResource(Res.string.ymix_claim_body), style = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, color = DesignColors.Ink))
                val name = "${account.nickname} (@${account.username})"
                Text(
                    boldPart(stringResource(Res.string.ymusic_account_row_signed_in, name), name, SpanStyle(fontWeight = FontWeight.Bold, color = DesignColors.InkStrong)),
                    style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted),
                )
                error?.let { Text(storeErrorText(it).resolve(), style = TextStyle(fontSize = 14.sp, color = MaterialTheme.colorScheme.error)) }
            }
        }
    }
    if (addingEmail) {
        YmusicAccountDialog(accounts, graph.logger, closeOnSignIn = true, startOnEmail = true, purchases = ymix.purchases) { addingEmail = false }
    }
}

/** A claim refused for good. */
private val FINAL_REFUSALS = setOf("already_claimed", "not_licensed")
