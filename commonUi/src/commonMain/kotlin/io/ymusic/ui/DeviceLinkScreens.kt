package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.dynamicengine.yt.ytLoginStatus
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.account_link_confirm
import io.ymusic.ui.resources.account_link_done
import io.ymusic.ui.resources.account_link_error_too_many
import io.ymusic.ui.resources.account_link_need_login
import io.ymusic.ui.resources.account_link_question
import io.ymusic.ui.resources.account_link_sas_hint
import io.ymusic.ui.resources.account_link_unlock_hint
import io.ymusic.ui.resources.device_link_done
import io.ymusic.ui.resources.device_link_empty_cookies
import io.ymusic.ui.resources.device_link_error_generic
import io.ymusic.ui.resources.device_link_error_payload
import io.ymusic.ui.resources.device_link_need_login
import io.ymusic.ui.resources.device_link_need_login_action
import io.ymusic.ui.resources.device_link_not_signed_in
import io.ymusic.ui.resources.device_link_open_camera
import io.ymusic.ui.resources.device_link_sas_hint
import io.ymusic.ui.resources.device_link_send
import io.ymusic.ui.resources.device_link_sending
import io.ymusic.ui.resources.device_link_title
import io.ymusic.ui.resources.device_link_unlock_hint
import io.ymusic.ui.resources.device_link_unlock_title
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.dialog_ok_done
import io.ymusic.ui.resources.settings_link_devices
import io.ymusic.ui.resources.settings_link_devices_hint
import io.ymusic.ui.resources.ymusic_account_row_signed_in
import io.ymusic.ymusicaccount.YmusicAccountRefusal
import io.ymusic.ymusicaccount.YmusicAccountState
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.StringResource
import org.jetbrains.compose.resources.getString
import org.jetbrains.compose.resources.stringResource
import projectcommon.log.captureUnlessEnvironmental

/**
 * Settings › Accounts › Link devices: scans the QR another device shows and, after a confirmation here, signs that
 * device in to what the QR asks for: this phone's YouTube sign-in, or its ymusic account ([ymix]; null reads such a
 * QR as not a link code). Which account must be signed in here is only asked once the QR is read.
 */
@Composable
internal fun LinkDevicesRow(graph: AppGraph, ymix: YmixServices?, youtubeSignedIn: Boolean, onYouTubeLogin: () -> Unit) {
    val scope = rememberCoroutineScope()
    val log = remember(graph) { graph.logger?.fork("device-link") }
    var scanning by remember { mutableStateOf(false) }
    var scanned by remember { mutableStateOf<ScannedLink?>(null) }
    var scanError by remember { mutableStateOf<UiText?>(null) }

    fun scan() {
        if (scanning) return
        scanning = true
        scanError = null
        scope.launch {
            try {
                val raw = graph.scanQrCode!!() ?: return@launch
                val link = parseLinkQr(raw)?.takeUnless { it is ScannedLink.Account && ymix == null }
                scanned = link
                if (link == null) scanError = UiText.Resource(Res.string.device_link_error_payload)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (failure: Throwable) {
                log?.captureUnlessEnvironmental(failure, "device-link scan failed")
                scanError = deviceLinkErrorText(failure)
            } finally {
                scanning = false
            }
        }
    }

    AccountsRow(
        leading = { Icon(Icons.Default.QrCodeScanner, null, tint = DesignColors.InkMuted) },
        title = stringResource(Res.string.settings_link_devices),
        subtitle = stringResource(Res.string.settings_link_devices_hint),
        onClick = ::scan,
    )
    scanError?.let { message ->
        LinkDialog(
            onDismiss = { scanError = null },
            buttons = { DialogSecondaryButton(stringResource(Res.string.dialog_cancel)) { scanError = null } },
        ) {
            LinkError(message)
            AccentButton(text = stringResource(Res.string.device_link_open_camera), enabled = !scanning, onClick = ::scan)
        }
    }
    when (val link = scanned) {
        is ScannedLink.YouTube -> YouTubeLinkDialog(
            graph,
            link,
            signedIn = youtubeSignedIn,
            onDismiss = { scanned = null },
            onLogin = {
                scanned = null
                onYouTubeLogin()
            },
        )
        is ScannedLink.Account -> ymix?.let { services -> AccountLinkDialog(graph, services, link.offer, onDismiss = { scanned = null }) }
        null -> Unit
    }
}

/** The link dialogs' frame: "Link devices" over a scrolling column of [content]. */
@Composable
private fun LinkDialog(onDismiss: () -> Unit, buttons: @Composable RowScope.() -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val scroll = rememberScrollState()
    ElevatedBarDialog(
        title = stringResource(Res.string.device_link_title),
        onDismiss = onDismiss,
        canScrollBackward = scroll.canScrollBackward,
        canScrollForward = scroll.canScrollForward,
        buttons = buttons,
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(scroll)
                .padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space16),
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
            content = content,
        )
    }
}

@Composable
private fun LinkError(message: UiText) {
    Text(message.resolve(), style = TextStyle(fontSize = 13.sp, color = MaterialTheme.colorScheme.error))
}

@Composable
private fun LinkDone(text: String) {
    Text(text, style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.Ink))
}

/** The dialog's one button once there is nothing left to cancel. */
@Composable
private fun LinkCloseButton(done: Boolean, onDismiss: () -> Unit) {
    if (done) {
        TextButton(onClick = onDismiss) { Text(stringResource(Res.string.dialog_ok_done), color = DesignColors.Accent) }
    } else {
        DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss)
    }
}

/** A scanned YouTube sign-in QR: the matching code, then this phone's YouTube cookies go to the slot. */
@Composable
private fun YouTubeLinkDialog(
    graph: AppGraph,
    link: ScannedLink.YouTube,
    signedIn: Boolean,
    onDismiss: () -> Unit,
    onLogin: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val log = remember(graph) { graph.logger?.fork("device-link") }
    var busy by remember { mutableStateOf(false) }
    var done by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<UiText?>(null) }

    suspend fun send() {
        error = null
        busy = true
        try {
            val unlock = graph.confirmDeviceOwner ?: error("no-lock")
            val unlocked = unlock(
                getString(Res.string.device_link_unlock_title),
                getString(Res.string.device_link_unlock_hint),
            )
            if (!unlocked) return
            if (!graph.engines.ytLoginStatus()) {
                error = UiText.Resource(Res.string.device_link_not_signed_in)
                return
            }
            val cookies = graph.exportSessionCookies!!()
            if (!cookies.looksSignedIn()) {
                error = UiText.Resource(Res.string.device_link_empty_cookies)
                return
            }
            postDeviceLinkCookies(graph.api, link.id, link.key, cookies)
            done = true
        } catch (c: CancellationException) {
            throw c
        } catch (t: Throwable) {
            if (t.message == "no-lock") {
                log?.log(Logger.Level.WARN, "device-link send stopped: no screen lock", t)
            } else {
                log?.captureUnlessEnvironmental(t, "device-link send failed")
            }
            error = deviceLinkErrorText(t)
        } finally {
            if (!done) busy = false
        }
    }

    LinkDialog(onDismiss, buttons = { LinkCloseButton(done, onDismiss) }) {
        when {
            done -> LinkDone(stringResource(Res.string.device_link_done))
            busy -> LinkBusy(stringResource(Res.string.device_link_sending))
            !signedIn -> DeviceLinkNeedLogin(Res.string.device_link_need_login, onLogin)
            else -> {
                DeviceLinkSasBlock(deviceLinkSas(link.key), stringResource(Res.string.device_link_sas_hint))
                AccentButton(
                    text = stringResource(Res.string.device_link_send),
                    enabled = true,
                    onClick = { scope.launch { send() } },
                )
            }
        }
        error?.let { LinkError(it) }
    }
}

/**
 * A scanned ymusic sign-in QR: asks whether the device it names may sign in to this phone's ymusic account, then has
 * the service open a session for that device and puts its token in the slot. The phone's own session goes nowhere.
 */
@Composable
private fun AccountLinkDialog(graph: AppGraph, ymix: YmixServices, offer: AccountLinkOffer, onDismiss: () -> Unit) {
    val scope = rememberCoroutineScope()
    val log = remember(graph) { graph.logger?.fork("device-link") }
    val accounts = ymix.accounts
    val state by accounts.state.collectAsStateWithLifecycle()
    var busy by remember { mutableStateOf(false) }
    var done by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<UiText?>(null) }
    var signingIn by remember { mutableStateOf(false) }

    suspend fun confirm() {
        error = null
        busy = true
        try {
            val unlock = graph.confirmDeviceOwner ?: error("no-lock")
            val unlocked = unlock(
                getString(Res.string.device_link_unlock_title),
                getString(Res.string.account_link_unlock_hint),
            )
            if (!unlocked) return
            val token = accounts.createDeviceSession(offer.device, offer.name)
            try {
                postAccountLinkToken(graph.api, offer, token)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (failure: Throwable) {
                // The session reached no device: it is ended instead of left open on the service.
                accounts.endDeviceSession(token)
                throw failure
            }
            done = true
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (refusal: YmusicAccountRefusal) {
            error = if (refusal.reason == "too_many") UiText.Resource(Res.string.account_link_error_too_many) else accountErrorText(refusal)
        } catch (failure: Throwable) {
            if (failure.relayFailure() != null) {
                log?.log(Logger.Level.WARN, "account-link send failed", failure)
            } else {
                log?.captureUnlessEnvironmental(failure, "account-link send failed")
            }
            error = linkErrorText(failure)
        } finally {
            busy = false
        }
    }

    val account = (state as? YmusicAccountState.SignedIn)?.account
    LinkDialog(
        onDismiss,
        buttons = {
            LinkCloseButton(done, onDismiss)
            if (account != null && !done) {
                TextButton(onClick = { scope.launch { confirm() } }, enabled = !busy) {
                    Text(stringResource(Res.string.account_link_confirm), color = if (busy) DesignColors.InkSoft else DesignColors.Accent)
                }
            }
        },
    ) {
        val strong = SpanStyle(fontWeight = FontWeight.Bold, color = DesignColors.Ink)
        Text(
            boldPart(stringResource(Res.string.account_link_question, offer.name), offer.name, strong),
            style = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, color = DesignColors.Ink),
        )
        when {
            done -> LinkDone(stringResource(Res.string.account_link_done))
            account == null -> DeviceLinkNeedLogin(Res.string.account_link_need_login) { signingIn = true }
            else -> {
                Text(
                    boldPart(stringResource(Res.string.ymusic_account_row_signed_in, account.nickname), account.nickname, strong),
                    style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted),
                )
                DeviceLinkSasBlock(deviceLinkSas(offer.key), stringResource(Res.string.account_link_sas_hint))
                if (busy) LinkBusy(null)
            }
        }
        error?.let { LinkError(it) }
    }
    if (signingIn) {
        YmusicAccountDialog(accounts, graph.logger, closeOnSignIn = true, purchases = ymix.purchases, onDismiss = { signingIn = false })
    }
}

@Composable
private fun LinkBusy(text: String?) {
    Row(
        Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8, Alignment.CenterHorizontally),
    ) {
        CircularProgressIndicator(Modifier.size(18.dp), color = DesignColors.Accent, strokeWidth = 2.dp)
        text?.let { Text(it, style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted)) }
    }
}

/** [sentence] with its "click here to sign in" part as the link to [onLogin]. */
@Composable
private fun DeviceLinkNeedLogin(sentence: StringResource, onLogin: () -> Unit) {
    val action = stringResource(Res.string.device_link_need_login_action)
    val line = stringResource(sentence, action)
    val start = line.indexOf(action)
    val text = buildAnnotatedString {
        if (start < 0) {
            append(line)
            return@buildAnnotatedString
        }
        append(line.substring(0, start))
        withLink(
            LinkAnnotation.Clickable(
                tag = "login",
                styles = TextLinkStyles(
                    style = SpanStyle(
                        color = DesignColors.Accent,
                        fontWeight = FontWeight.SemiBold,
                        textDecoration = TextDecoration.Underline,
                    ),
                ),
                linkInteractionListener = { onLogin() },
            ),
        ) {
            append(action)
        }
        append(line.substring(start + action.length))
    }
    Text(text, style = TextStyle(fontSize = 13.sp, color = MaterialTheme.colorScheme.error))
}

@Composable
internal fun AccentButton(text: String, enabled: Boolean, onClick: () -> Unit) {
    Box(
        Modifier
            .fillMaxWidth()
            .background(
                if (enabled) DesignColors.Accent else DesignColors.Accent.copy(alpha = 0.4f),
                RoundedCornerShape(8.dp),
            )
            .focusRing(RoundedCornerShape(8.dp))
            .clickable(enabled = enabled, onClick = onClick)
            .padding(vertical = 14.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text.uppercase(),
            style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = DesignColors.OnAccent),
        )
    }
}

@Composable
private fun DeviceLinkSasBlock(code: String, hint: String) {
    Column(
        Modifier.fillMaxWidth(),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Text(
            code,
            style = TextStyle(
                fontSize = 28.sp,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                letterSpacing = 2.sp,
                color = DesignColors.Ink,
            ),
            textAlign = TextAlign.Center,
        )
        Text(
            hint,
            style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted),
            textAlign = TextAlign.Center,
        )
    }
}

private fun deviceLinkErrorText(error: Throwable): UiText = if (error.relayFailure() != null) linkErrorText(error) else UiText.Resource(Res.string.device_link_error_generic)
