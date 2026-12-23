package io.ymusic.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.unit.dp
import io.ymusic.remoteconfig.ApiService
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.account_link_qr_sas_hint
import io.ymusic.ui.resources.device_link_error_network
import io.ymusic.ui.resources.device_link_error_no_lock
import io.ymusic.ui.resources.device_link_error_payload
import io.ymusic.ui.resources.device_link_error_timeout
import io.ymusic.ymusicaccount.YmusicAccountRefusal
import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import org.jetbrains.compose.resources.stringResource
import projectcommon.log.captureUnlessEnvironmental

/** What signing in to the ymusic account by QR takes of the app: the relay, and what this device is called. */
internal class AccountQrHost(val api: ApiService, val deviceName: (() -> String?)?)

/** Null (a build without the YMusic service) leaves the ymusic sign-in form without its QR. */
internal val LocalAccountQrHost = staticCompositionLocalOf<AccountQrHost?> { null }

/**
 * The QR beside a TV's ymusic sign-in form: this device shows a QR, a phone signed in to the account scans it in
 * Settings › Link devices and confirms, and the session it sends back signs this device in. [backFocus] is the
 * page's back arrow, which takes the focus so no field pops the TV's keyboard.
 */
@Composable
internal fun YmusicQrSignIn(accounts: YmusicAccounts, log: Logger?, backFocus: FocusRequester, onSignedIn: () -> Unit) {
    val host = LocalAccountQrHost.current ?: return
    var attempt by remember { mutableIntStateOf(0) }
    var offer by remember { mutableStateOf<AccountLinkOffer?>(null) }
    var error by remember { mutableStateOf<UiText?>(null) }
    var ended by remember { mutableStateOf(false) }
    var signingIn by remember { mutableStateOf(false) }

    LaunchedEffect(attempt) {
        var minted: AccountLinkOffer? = null
        offer = null
        error = null
        ended = false
        signingIn = false
        try {
            try {
                val name = host.deviceName?.let { read -> withContext(Dispatchers.IO) { read() } }
                minted = createAccountLinkOffer(host.api, accounts.device(), name)
                offer = minted
                val token = awaitAccountLinkToken(host.api, minted)
                signingIn = true
                accounts.signInWithToken(token)
            } finally {
                // Leaving the page ends the wait: the slot is given up all the same.
                minted?.let { withContext(NonCancellable) { closeDeviceLink(host.api, it.id) } }
            }
            onSignedIn()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (refusal: YmusicAccountRefusal) {
            error = linkErrorText(refusal)
            ended = true
        } catch (failure: Exception) {
            if (failure.relayFailure() != null) {
                log?.log(Logger.Level.WARN, "ymusic account: QR sign-in offer/poll failed", failure)
            } else {
                log?.captureUnlessEnvironmental(failure, "ymusic account: QR sign-in failed")
            }
            error = linkErrorText(failure)
            ended = true
        }
    }

    LaunchedEffect(Unit) { backFocus.requestFocus() }
    Column(
        Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space16),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        val shown = offer?.takeUnless { ended || signingIn }
        DeviceLinkQrPanel(
            payload = shown?.qrPayload,
            opening = !ended,
            sas = shown?.let { deviceLinkSas(it.key) },
            sasHint = stringResource(Res.string.account_link_qr_sas_hint),
            error = error?.resolve(),
            waiting = !ended && !signingIn,
            onRetry = if (ended) {
                { attempt++ }
            } else {
                null
            },
            qrSize = TvQrSize,
        )
    }
}

private val TvQrSize = 200.dp

/** The relay's own failure category ("network", "timeout", "bad-payload") or the phone's "no-lock"; null for any other failure. */
internal fun Throwable.relayFailure(): String? = (this as? IllegalStateException)?.message?.takeIf { it in RELAY_FAILURES }

/** A device-link failure for the user: the relay's categories in their own words, anything else as an account failure. */
internal fun linkErrorText(error: Throwable): UiText = when (error.relayFailure()) {
    "network" -> UiText.Resource(Res.string.device_link_error_network)
    "timeout" -> UiText.Resource(Res.string.device_link_error_timeout)
    "bad-payload" -> UiText.Resource(Res.string.device_link_error_payload)
    "no-lock" -> UiText.Resource(Res.string.device_link_error_no_lock)
    else -> accountErrorText(error)
}

private val RELAY_FAILURES = setOf("network", "timeout", "bad-payload", "no-lock")
