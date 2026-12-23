package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.ymusic.remoteconfig.ApiService
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_back
import io.ymusic.ui.resources.device_link_error_generic
import io.ymusic.ui.resources.device_link_error_network
import io.ymusic.ui.resources.device_link_error_payload
import io.ymusic.ui.resources.device_link_error_timeout
import io.ymusic.ui.resources.signin_cookies_rejected
import io.ymusic.ui.resources.signin_or_paste
import io.ymusic.ui.resources.signin_paste_empty
import io.ymusic.ui.resources.signin_paste_label
import io.ymusic.ui.resources.signin_paste_no_cookie_body
import io.ymusic.ui.resources.signin_paste_no_cookie_ok
import io.ymusic.ui.resources.signin_paste_no_cookie_title
import io.ymusic.ui.resources.signin_paste_submit
import io.ymusic.ui.resources.signin_qr_sas_hint
import io.ymusic.ui.resources.signin_screen_title
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.jetbrains.compose.resources.getString
import org.jetbrains.compose.resources.stringResource
import projectcommon.log.captureUnlessEnvironmental

@Composable
fun CookieSignInScreen(
    /** The QR relay's service; null (no service url in this build) leaves only the paste flow working. */
    api: ApiService?,
    importCookies: suspend (List<SessionCookie>) -> Unit,
    loginStatus: suspend () -> Boolean,
    logger: Logger?,
    onComplete: () -> Unit,
    onBack: () -> Unit,
    /** How to copy cookies out of a browser; null drops the paste flow (a TV has nothing to paste with). */
    pasteGuide: (@Composable () -> Unit)? = null,
    /** A step shown after a successful sign-in, finishing with its callback; null completes at once. */
    afterSignIn: (@Composable (onDone: () -> Unit) -> Unit)? = null,
) {
    val scope = rememberCoroutineScope()
    val log = remember(logger) { logger?.fork("device-link") }
    val lock = remember { Mutex() }
    var pasteFlow by remember { mutableStateOf(false) }
    var offer by remember { mutableStateOf<DeviceLinkOffer?>(null) }
    var offerError by remember { mutableStateOf<String?>(null) }
    var qrAttempt by remember { mutableIntStateOf(0) }
    var qrEnded by remember { mutableStateOf(false) }
    var paste by remember { mutableStateOf("") }
    var pasteError by remember { mutableStateOf<String?>(null) }
    var noCookieDialog by remember { mutableStateOf(false) }
    var importing by remember { mutableStateOf(false) }
    var finished by remember { mutableStateOf(false) }
    var protecting by remember { mutableStateOf(false) }

    suspend fun finish(cookies: List<SessionCookie>) {
        lock.withLock {
            if (finished) return
            importing = true
            pasteError = null
            try {
                if (!cookies.looksSignedIn()) {
                    pasteError = getString(Res.string.signin_cookies_rejected)
                    return
                }
                importCookies(cookies)
                if (!loginStatus()) {
                    pasteError = getString(Res.string.signin_cookies_rejected)
                    return
                }
                finished = true
                if (afterSignIn != null) protecting = true else onComplete()
            } catch (c: CancellationException) {
                throw c
            } catch (t: Throwable) {
                log?.captureUnlessEnvironmental(t, "cookie import failed")
                pasteError = getString(Res.string.device_link_error_generic)
            } finally {
                if (!finished) importing = false
            }
        }
    }

    LaunchedEffect(qrAttempt) {
        var minted: DeviceLinkOffer? = null
        offer = null
        offerError = null
        pasteError = null
        qrEnded = false
        try {
            minted = createDeviceLinkOffer(api)
            offer = minted
            finish(awaitDeviceLinkCookies(api, minted))
        } catch (c: CancellationException) {
            throw c
        } catch (t: Throwable) {
            log?.log(Logger.Level.WARN, "device-link offer/poll failed", t)
            offerError = deviceLinkErrorText(t)
        } finally {
            if (!finished) qrEnded = true
            minted?.let { closeDeviceLink(api, it.id) }
        }
    }

    if (protecting && afterSignIn != null) {
        afterSignIn(onComplete)
        return
    }

    // Without touch the button that opened this screen is gone, so focus would fall to whatever comes first (the rail).
    val backFocus = remember { FocusRequester() }
    if (!platformUsesTouch) LaunchedEffect(Unit) { backFocus.requestFocus() }
    Column(Modifier.fillMaxSize().background(DesignColors.Surface)) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.Space8, vertical = DesignSpacing.Space4),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ActionIcon(
                Icons.AutoMirrored.Filled.ArrowBack,
                stringResource(Res.string.cd_back),
                modifier = Modifier.focusRequester(backFocus),
                onClick = {
                    if (pasteFlow) pasteFlow = false else onBack()
                },
            )
            Text(
                stringResource(Res.string.signin_screen_title),
                style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = DesignColors.Ink),
                modifier = Modifier.padding(start = DesignSpacing.Space8),
            )
        }
        BoxWithConstraints(Modifier.fillMaxSize().weight(1f)) {
            val viewportHeight = maxHeight
            val scroll = rememberScrollState()
            Column(
                Modifier.fillMaxSize().verticalScroll(scroll),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Column(
                    Modifier
                        .widthIn(max = DesignSpacing.FormMaxWidth)
                        .fillMaxWidth()
                        .heightIn(min = viewportHeight)
                        .padding(horizontal = DesignSpacing.MarginCompact, vertical = DesignSpacing.Space16),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16, Alignment.CenterVertically),
                ) {
                    if (pasteFlow) {
                        Text(
                            stringResource(Res.string.signin_or_paste),
                            style = TextStyle(
                                fontSize = 16.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = DesignColors.Ink,
                            ),
                            textAlign = TextAlign.Center,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        pasteGuide?.invoke()
                        AppTextField(
                            value = paste,
                            onValueChange = { paste = it; pasteError = null },
                            label = stringResource(Res.string.signin_paste_label),
                            singleLine = false,
                            isError = pasteError != null,
                            supportingText = pasteError,
                            modifier = Modifier.height(120.dp),
                        )
                        AccentButton(
                            text = stringResource(Res.string.signin_paste_submit),
                            enabled = paste.isNotBlank() && !importing,
                            onClick = {
                                scope.launch {
                                    val cookies = parseCookiePaste(paste)
                                    when {
                                        cookies.isEmpty() && looksLikeCurlPaste(paste) ->
                                            noCookieDialog = true
                                        cookies.isEmpty() ->
                                            pasteError = getString(Res.string.signin_paste_empty)
                                        else -> finish(cookies)
                                    }
                                }
                            },
                        )
                    } else {
                        DeviceLinkQrPanel(
                            payload = offer?.qrPayload?.takeUnless { finished || qrEnded },
                            opening = !qrEnded && !finished,
                            sas = offer?.takeUnless { qrEnded }?.let { deviceLinkSas(it.key) },
                            sasHint = stringResource(Res.string.signin_qr_sas_hint),
                            error = offerError ?: pasteError,
                            waiting = !finished && !importing,
                            onRetry = if (qrEnded && !finished && !importing) {
                                { qrAttempt++ }
                            } else {
                                null
                            },
                        )
                        if (pasteGuide != null) {
                            Text(
                                stringResource(Res.string.signin_or_paste),
                                style = TextStyle(fontSize = 13.sp, color = DesignColors.Accent),
                                textAlign = TextAlign.Center,
                                modifier = Modifier
                                    .bleed(DesignSpacing.Space8, 0.dp)
                                    .focusClip(RoundedCornerShape(6.dp))
                                    .clickable { pasteFlow = true }
                                    .padding(DesignSpacing.Space8),
                            )
                        }
                    }
                }
            }
        }
    }
    if (noCookieDialog) {
        ElevatedBarDialog(
            title = stringResource(Res.string.signin_paste_no_cookie_title),
            onDismiss = { noCookieDialog = false },
            canScrollBackward = false,
            canScrollForward = false,
            buttons = {
                TextButton(onClick = { noCookieDialog = false }) {
                    Text(stringResource(Res.string.signin_paste_no_cookie_ok), color = DesignColors.Accent)
                }
            },
        ) {
            Text(
                stringResource(Res.string.signin_paste_no_cookie_body),
                style = TextStyle(fontSize = 14.sp, color = DesignColors.Ink, lineHeight = 20.sp),
                modifier = Modifier.padding(
                    horizontal = DesignSpacing.DialogRowHorizontal,
                    vertical = DesignSpacing.Space16,
                ),
            )
        }
    }
}

private suspend fun deviceLinkErrorText(t: Throwable): String = when (t.message) {
    "network" -> getString(Res.string.device_link_error_network)
    "timeout" -> getString(Res.string.device_link_error_timeout)
    "bad-payload" -> getString(Res.string.device_link_error_payload)
    else -> getString(Res.string.device_link_error_generic)
}
