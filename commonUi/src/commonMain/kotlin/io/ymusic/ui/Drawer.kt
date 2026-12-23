package io.ymusic.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Tv
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.app_name
import io.ymusic.ui.resources.badge_premium
import io.ymusic.ui.resources.remote_play_menu
import io.ymusic.ui.resources.update_check
import io.ymusic.ui.resources.ymusic_logo_square
import org.jetbrains.compose.resources.painterResource
import org.jetbrains.compose.resources.stringResource

/** The premium badge's green chip (mockup values; dark counterparts keep the same relationships). */
private val BrandGreenInk: Color @Composable get() = if (DesignColors.isDark) Color(0xFF4ADE80) else Color(0xFF15803D)
private val BrandGreenBg: Color @Composable get() = if (DesignColors.isDark) Color(0xFF11301C) else Color(0xFFEAFAF0)
private val BrandGreenBorder: Color @Composable get() = if (DesignColors.isDark) Color(0xFF1D4A2C) else Color(0xFFCDEED9)

/** The logo, clipped to its disc here: clipped layer by layer, the rim's antialiasing compounds into a hard step. */
@Composable
internal fun AppLogo(size: Dp, modifier: Modifier = Modifier) {
    Image(
        painterResource(Res.drawable.ymusic_logo_square),
        contentDescription = null,
        modifier = modifier.size(size).clip(CircleShape),
    )
}

/** The sections the app's navigation lists, on both the drawer and the rail. */
internal fun listedSections(showCatalogue: Boolean, guest: Boolean, showCoffee: Boolean, showYmix: Boolean = false): List<AppSection> =
    AppSection.entries
        .filter { it != AppSection.Catalogue || showCatalogue }
        .filter { it != AppSection.Ymix || showYmix }
        .filter { it != AppSection.PlayAgain || !guest }
        .filter { it != AppSection.Coffee || showCoffee }

/** The navigation drawer (design/final/drawer.html): brand header + three nav sections. */
@Composable
fun AppDrawer(
    section: AppSection,
    appVersion: String?,
    onSelect: (AppSection) -> Unit,
    showCatalogue: Boolean = false,
    /** Lists ymix: the build has a ymix service and it last answered that ymix is on. */
    showYmix: Boolean = false,
    guest: Boolean = false,
    /** The updater: "Check for update" is highlighted while it has an update waiting. */
    updates: AppUpdates? = null,
    /** "Check for update", or null where the app cannot update itself (iOS). */
    onCheckUpdate: (() -> Unit)? = null,
    /** Shows the PREMIUM badge. */
    premium: Boolean = false,
    /** Lists Buy me a coffee ([coffeeListed]). */
    showCoffee: Boolean = false,
    websiteUrl: String = AppLinks(null).website,
    /** Whether the drawer is open: each opening lands keyboard focus on the current section's item. */
    open: Boolean = false,
    /** The window inset the drawer's parent pads at its start: the sheet reaches under it, or a closed drawer leaves only the parent, not the window. */
    startInset: Dp = 0.dp,
    /** "Play on TV", or null while the account has no other device to play on. */
    playOnTv: PlayOnTvEntry? = null,
) {
    ModalDrawerSheet(
        modifier = Modifier.offset(x = -startInset).width(DrawerSheetWidth + startInset),
        drawerContainerColor = DesignColors.Surface,
        drawerShape = RoundedCornerShape(0.dp),
        windowInsets = WindowInsets(0),
    ) {
        Column(Modifier.fillMaxHeight().padding(start = startInset)) {
            val updateStatus = updates?.status?.collectAsStateWithLifecycle()?.value
            val updateWaiting = updateStatus is AppUpdateStatus.Offered
            DrawerHeader(appVersion, premium, onCheckUpdate, updateWaiting, websiteUrl)
            HorizontalDivider(color = DesignColors.Divider)
            val listed = listedSections(showCatalogue, guest, showCoffee, showYmix)
            // Keyed on open: Material3's drawer keeps its content composed while closed.
            val activeItemFocus = remember { FocusRequester() }
            LaunchedEffect(open) {
                if (open && section in listed) activeItemFocus.requestFocus()
            }
            val playOnTvAfter = playOnTvAnchor(listed)
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).listKeyboardNavigation().padding(vertical = 8.dp)) {
                listed
                    .groupBy { it.group }
                    .entries
                    .forEachIndexed { index, (_, sections) ->
                        if (index > 0) {
                            HorizontalDivider(color = DesignColors.Divider, modifier = Modifier.padding(vertical = 4.dp))
                        }
                        sections.forEach { s ->
                            val active = s == section
                            DrawerItem(s, active = active, focusRequester = if (active) activeItemFocus else null) { onSelect(s) }
                            if (playOnTv != null && s == playOnTvAfter) PlayOnTvDrawerItem(playOnTv)
                        }
                    }
            }
        }
    }
}

@Composable
private fun DrawerHeader(appVersion: String?, premium: Boolean, onCheckUpdate: (() -> Unit)?, updateWaiting: Boolean, websiteUrl: String) {
    Column(Modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp, top = 16.dp, bottom = 13.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
            AppLogo(46.dp)
            Column {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        stringResource(Res.string.app_name),
                        style = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong),
                    )
                    if (premium) {
                        PremiumBadge()
                    }
                }
                appVersion?.let {
                    Text(
                        it,
                        style = TextStyle(fontSize = 11.sp, color = DesignColors.InkFaint),
                        modifier = Modifier.padding(top = 4.dp),
                    )
                }
            }
        }
        DrawerLinks(onCheckUpdate, updateWaiting, websiteUrl)
    }
}

@Composable
internal fun PremiumBadge() {
    Text(
        stringResource(Res.string.badge_premium),
        style = TextStyle(
            fontSize = 9.sp,
            fontWeight = FontWeight.ExtraBold,
            letterSpacing = 0.54.sp,
            color = BrandGreenInk,
        ),
        modifier = Modifier
            .background(BrandGreenBg, RoundedCornerShape(5.dp))
            .border(1.dp, BrandGreenBorder, RoundedCornerShape(5.dp))
            .padding(horizontal = 6.dp, vertical = 2.dp),
    )
}

/** Text links under the logo, as in YMusicLegacy's drawer header; accent and a trailing dot while an update is waiting. */
@Composable
internal fun DrawerLinks(onCheckUpdate: (() -> Unit)?, updateWaiting: Boolean, websiteUrl: String) {
    val uriHandler = LocalUriHandler.current
    Column(Modifier.padding(top = DesignSpacing.Space8)) {
        if (onCheckUpdate != null) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                HeaderLink(stringResource(Res.string.update_check), highlighted = updateWaiting, onClick = onCheckUpdate)
                if (updateWaiting) {
                    Box(Modifier.size(DesignSpacing.Space8).background(DesignColors.Accent, CircleShape))
                }
            }
        }
        HeaderLink("ymusic.io") { uriHandler.openUri(websiteUrl) }
    }
}

@Composable
private fun HeaderLink(text: String, highlighted: Boolean = false, onClick: () -> Unit) {
    Text(
        text,
        style = TextStyle(
            fontSize = 12.sp,
            fontWeight = FontWeight.Bold,
            color = if (highlighted) DesignColors.Accent else DesignColors.InkSecondary,
        ),
        modifier = Modifier
            .focusClip(RoundedCornerShape(DesignSpacing.Space4))
            .clickable(onClick = onClick)
            .padding(DesignSpacing.Space4),
    )
}

@Composable
internal fun DrawerItem(
    section: AppSection,
    active: Boolean,
    focusRequester: FocusRequester? = null,
    iconStart: Dp = DrawerIconStart,
    onClick: () -> Unit,
) = DrawerRow(section.icon, stringResource(section.label), active, focusRequester, iconStart, onClick, brandMark = section == AppSection.Ymix)

/** The section "Play on TV" is listed under: ymix, or the last of ymix's group where ymix is not listed. */
internal fun playOnTvAnchor(listed: List<AppSection>): AppSection? =
    AppSection.Ymix.takeIf { it in listed } ?: listed.lastOrNull { it.group == AppSection.Ymix.group }

/** An action, never the current section: it opens the device picker over whatever section is up. */
@Composable
internal fun PlayOnTvDrawerItem(entry: PlayOnTvEntry, iconStart: Dp = DrawerIconStart) = DrawerRow(
    Icons.Outlined.Tv,
    stringResource(Res.string.remote_play_menu),
    active = false,
    focusRequester = null,
    iconStart = iconStart,
    onClick = entry.onClick,
    accent = entry.device != null,
    detail = entry.device,
)

@Composable
private fun DrawerRow(
    icon: ImageVector,
    label: String,
    active: Boolean,
    focusRequester: FocusRequester?,
    iconStart: Dp,
    onClick: () -> Unit,
    /** The label is the ymix mark, drawn as the ymix screen's title is. */
    brandMark: Boolean = false,
    /** Drawn in the accent colour: the row's action is on. */
    accent: Boolean = false,
    /** A second, smaller line under the label. */
    detail: String? = null,
) {
    val scheme = androidx.compose.material3.MaterialTheme.colorScheme
    val focusMod = if (focusRequester != null) Modifier.focusRequester(focusRequester) else Modifier
    Box(
        Modifier.fillMaxWidth().then(focusMod)
            .clickable(onClick = onClick)
            .semantics { selected = active }
            .background(if (active) scheme.primaryContainer else Color.Transparent),
    ) {
        if (active) {
            Box(
                Modifier
                    .align(Alignment.CenterStart)
                    .size(width = 3.dp, height = 33.dp)
                    .background(DesignColors.Accent, RoundedCornerShape(topEnd = 3.dp, bottomEnd = 3.dp)),
            )
        }
        Row(
            Modifier.fillMaxWidth().padding(start = iconStart, end = DrawerIconStart, top = 11.dp, bottom = 11.dp),
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                icon,
                null,
                Modifier.size(DrawerIconSize),
                tint = when {
                    active -> scheme.onPrimaryContainer
                    accent -> DesignColors.Accent
                    else -> DesignColors.Ink
                },
            )
            val labelStyle = when {
                active -> TextStyle(fontSize = 14.5.sp, fontWeight = FontWeight.ExtraBold, color = scheme.onPrimaryContainer)
                accent -> TextStyle(fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.Accent)
                else -> TextStyle(fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.InkStrong)
            }
            if (brandMark) {
                Box(Modifier.weight(1f).semantics(mergeDescendants = true) { contentDescription = label }) { YmixMark(DrawerBrandSize) }
            } else if (detail != null) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
                    Text(label, style = labelStyle)
                    Text(
                        detail,
                        style = TextStyle(fontSize = 12.sp, color = DesignColors.Accent),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            } else {
                Text(label, style = labelStyle, modifier = Modifier.weight(1f))
            }
        }
    }
}

private val DrawerSheetWidth = 300.dp

/** The ymix mark in a drawer row: a little over the labels' 14.5sp, as its Black weight reads smaller. */
private val DrawerBrandSize = 16.sp
internal val DrawerIconSize = DesignSpacing.Space24
private val DrawerIconStart = 20.dp
