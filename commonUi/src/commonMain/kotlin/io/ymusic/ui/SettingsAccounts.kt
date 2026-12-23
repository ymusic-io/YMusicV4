package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.dynamicengine.yt.YtAccountInfo
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.settings_section_accounts
import io.ymusic.ui.resources.settings_youtube_account
import io.ymusic.ui.resources.signin_button
import io.ymusic.ui.resources.ymusic_account_row_signed_out
import io.ymusic.ui.resources.ymusic_account_title
import io.ymusic.ymusicaccount.YmusicAccountState
import kmpcommon.firstCodePoint
import kotlinx.coroutines.flow.MutableStateFlow
import org.jetbrains.compose.resources.stringResource

/** The YouTube sign-in as Settings shows it: [ready] is false until the start-up probe has answered. */
internal class YouTubeAccountUi(val ready: Boolean, val signedIn: Boolean, val account: YtAccountInfo?)

/**
 * Settings › Accounts: the YouTube account (opens Discover's Library; none in a guest launch), the ymusic account
 * (its pages; hidden while the ymix service says ymix is off) and, on a shell with a scanner, Link devices. Signed
 * out, an account's row offers Sign in.
 */
@Composable
internal fun AccountsSection(
    graph: AppGraph,
    youtube: YouTubeAccountUi,
    onYouTubeLogin: () -> Unit,
    onOpenYouTubeAccount: () -> Unit,
) {
    val ymix by graph.ymix.collectAsStateWithLifecycle()
    val ymixEnabled by remember(ymix) { ymix?.room?.enabled ?: MutableStateFlow(false) }.collectAsStateWithLifecycle()
    val services = ymix?.takeIf { ymixEnabled }
    val linksDevices = graph.exportSessionCookies != null && graph.scanQrCode != null &&
        graph.confirmDeviceOwner != null && graph.api != null
    if (graph.guest && services == null && !linksDevices) return
    SettingsSection(Res.string.settings_section_accounts) {
        if (!graph.guest) YouTubeAccountRow(youtube, onYouTubeLogin, onOpenYouTubeAccount)
        services?.let { key(it) { YmusicAccountRow(graph, it) } }
        if (linksDevices) LinkDevicesRow(graph, services, youtube.signedIn, onYouTubeLogin)
    }
}

@Composable
private fun YouTubeAccountRow(youtube: YouTubeAccountUi, onLogin: () -> Unit, onOpen: () -> Unit) {
    val account = youtube.account
    val title = stringResource(Res.string.settings_youtube_account)
    when {
        !youtube.ready -> AccountsRow(
            leading = { YouTubeMark() },
            title = title,
            trailing = { CircularProgressIndicator(Modifier.size(18.dp), color = DesignColors.Accent, strokeWidth = 2.dp) },
            onClick = null,
        )
        !youtube.signedIn -> AccountsRow(leading = { YouTubeMark() }, title = title, trailing = { SignInPill() }, onClick = onLogin)
        else -> AccountsRow(
            leading = {
                val fallback: @Composable BoxScope.() -> Unit = { InitialAvatar(account?.name, DesignColors.Ink, DesignColors.OnInk) }
                if (account != null && account.thumbs.isNotEmpty()) ThumbImage(account.thumbs, CircleShape, fallback) else fallback()
            },
            title = title,
            subtitle = account?.name?.ifBlank { null },
            detail = (account?.email ?: account?.handle)?.ifBlank { null },
            onClick = onOpen,
        )
    }
}

@Composable
private fun YmusicAccountRow(graph: AppGraph, services: YmixServices) {
    var open by remember { mutableStateOf(false) }
    val state by services.accounts.state.collectAsStateWithLifecycle()
    val me by services.room.me.collectAsStateWithLifecycle()
    val title = stringResource(Res.string.ymusic_account_title)
    when (val current = state) {
        is YmusicAccountState.SignedIn -> {
            val badge = me?.badge
            AccountsRow(
                leading = {
                    InitialAvatar(
                        current.account.nickname,
                        badge?.let { badgeColors(it).ink } ?: YmixAccent,
                        if (badge != null) DesignColors.Surface else OnYmixAccent,
                    )
                },
                title = title,
                subtitle = current.account.nickname,
                subtitleEnd = badge?.let { { BadgeChip(it) } },
                onClick = { open = true },
            )
        }
        YmusicAccountState.SignedOut -> AccountsRow(
            leading = {
                Box(Modifier.matchParentSize().background(YmixAccentSoft, CircleShape), contentAlignment = Alignment.Center) {
                    Icon(Icons.Filled.Person, null, tint = YmixAccent)
                }
            },
            title = title,
            subtitle = stringResource(Res.string.ymusic_account_row_signed_out),
            trailing = { SignInPill() },
            onClick = { open = true },
        )
    }
    if (open) {
        YmusicAccountDialog(services.accounts, graph.logger, closeOnSignIn = false, purchases = services.purchases, onDismiss = { open = false })
    }
}

/** A row of the Accounts group: a [leading] picture, [title] over [subtitle] (with [subtitleEnd] after it) over [detail], then [trailing]. */
@Composable
internal fun AccountsRow(
    leading: @Composable BoxScope.() -> Unit,
    title: String,
    subtitle: String? = null,
    subtitleEnd: (@Composable () -> Unit)? = null,
    detail: String? = null,
    trailing: (@Composable () -> Unit)? = null,
    onClick: (() -> Unit)?,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(horizontal = DesignSpacing.SettingsRowHorizontal, vertical = DesignSpacing.SettingsRowVertical),
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(AccountsMetrics.Leading).a11ySilent(), contentAlignment = Alignment.Center, content = leading)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
            val secondary = TextStyle(fontSize = 12.sp, color = DesignColors.InkSecondary)
            Text(title, style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.Ink))
            if (subtitle != null) {
                Row(horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        subtitle,
                        style = secondary,
                        maxLines = if (subtitleEnd != null || detail != null) 1 else 2,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    subtitleEnd?.invoke()
                }
            }
            if (detail != null) Text(detail, style = secondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        trailing?.invoke()
    }
}

private object AccountsMetrics {
    val Leading = 40.dp
    val MarkCorner = 10.dp
    val MarkIcon = 26.dp
}

/** Drawn inside the row's own tap area: it shows what a tap does, and is no target of its own. */
@Composable
private fun SignInPill() {
    val shape = RoundedCornerShape(50)
    Text(
        stringResource(Res.string.signin_button),
        style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.Accent),
        maxLines = 1,
        modifier = Modifier.clip(shape).border(1.dp, DesignColors.Accent, shape)
            .padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space8),
    )
}

@Composable
private fun BoxScope.YouTubeMark() {
    Box(
        Modifier.matchParentSize().background(Color(0xFFFF0000), RoundedCornerShape(AccountsMetrics.MarkCorner)),
        contentAlignment = Alignment.Center,
    ) {
        Icon(Icons.Filled.PlayArrow, null, Modifier.size(AccountsMetrics.MarkIcon), tint = Color.White)
    }
}

@Composable
private fun BoxScope.InitialAvatar(name: String?, fill: Color, ink: Color) {
    Box(Modifier.matchParentSize().background(fill, CircleShape), contentAlignment = Alignment.Center) {
        val initial = name?.firstCodePoint()?.uppercase()
        if (initial != null) {
            Text(initial, style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.ExtraBold, color = ink))
        } else {
            Icon(Icons.Filled.Person, null, tint = ink)
        }
    }
}
