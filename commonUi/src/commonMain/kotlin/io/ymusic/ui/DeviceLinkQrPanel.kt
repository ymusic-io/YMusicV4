package io.ymusic.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.account_link_qr_hint
import io.ymusic.ui.resources.cd_device_link_qr
import io.ymusic.ui.resources.retry
import io.ymusic.ui.resources.signin_qr_title
import io.ymusic.ui.resources.signin_qr_waiting
import org.jetbrains.compose.resources.stringResource

internal val DeviceLinkQrSize = 220.dp

/**
 * The QR a phone scans to sign this device in, as the rows of a centred column: what to do, the code ([payload],
 * a spinner while the slot opens with [opening]), the matching code [sas] with [sasHint], then how the wait goes:
 * [error], or "Waiting for the phone…" while [waiting]. [onRetry] offers a new code once this one ended. [qrSize] is
 * the room the code takes, held while there is none.
 */
@Composable
internal fun DeviceLinkQrPanel(
    payload: String?,
    opening: Boolean,
    sas: String?,
    sasHint: String,
    error: String?,
    waiting: Boolean,
    onRetry: (() -> Unit)?,
    qrSize: Dp = DeviceLinkQrSize,
) {
    Text(
        stringResource(Res.string.signin_qr_title),
        style = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.Ink),
        textAlign = TextAlign.Center,
        modifier = Modifier.fillMaxWidth(),
    )
    Text(
        stringResource(Res.string.account_link_qr_hint),
        style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted),
        textAlign = TextAlign.Center,
        modifier = Modifier.fillMaxWidth(),
    )
    val qrCd = stringResource(Res.string.cd_device_link_qr)
    Box(Modifier.fillMaxWidth().height(qrSize), contentAlignment = Alignment.Center) {
        if (payload != null) {
            DeviceLinkQrCode(
                payload,
                Modifier.size(qrSize).padding(DesignSpacing.Space8).semantics { contentDescription = qrCd },
            )
        } else if (opening) {
            CircularProgressIndicator(Modifier.size(28.dp), color = DesignColors.Accent)
        }
    }
    Column(
        Modifier.fillMaxWidth(),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Text(
            sas ?: "000\u00a0000",
            style = TextStyle(
                fontSize = 28.sp,
                fontWeight = FontWeight.Bold,
                fontFamily = FontFamily.Monospace,
                letterSpacing = 2.sp,
                color = if (sas != null) DesignColors.Ink else Color.Transparent,
            ),
            textAlign = TextAlign.Center,
            // Announced with its hint when it appears; the blank placeholder only holds the room.
            modifier = if (sas != null) {
                Modifier.semantics {
                    contentDescription = "$sas. $sasHint"
                    liveRegion = LiveRegionMode.Polite
                }
            } else {
                Modifier.clearAndSetSemantics {}
            },
        )
        Text(
            sasHint,
            style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted),
            textAlign = TextAlign.Center,
        )
    }
    Column(Modifier.fillMaxWidth().heightIn(min = 20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        when {
            error != null -> Text(
                error,
                style = TextStyle(fontSize = 13.sp, color = MaterialTheme.colorScheme.error),
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Assertive },
            )
            waiting -> Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
            ) {
                CircularProgressIndicator(Modifier.size(16.dp), color = DesignColors.Accent, strokeWidth = 2.dp)
                Text(
                    stringResource(Res.string.signin_qr_waiting),
                    style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted),
                    modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
        }
        if (onRetry != null) {
            TextButton(onClick = onRetry) {
                Icon(Icons.Default.Refresh, contentDescription = null, tint = DesignColors.Accent, modifier = Modifier.size(18.dp))
                Text(
                    stringResource(Res.string.retry),
                    color = DesignColors.Accent,
                    modifier = Modifier.padding(start = DesignSpacing.Space8),
                )
            }
        }
    }
}
