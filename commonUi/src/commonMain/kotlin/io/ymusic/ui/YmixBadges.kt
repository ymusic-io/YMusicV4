package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.ymix_badge_crown_donor
import io.ymusic.ui.resources.ymix_badge_diamond_donor
import io.ymusic.ui.resources.ymix_badge_gold_donor
import io.ymusic.ui.resources.ymix_badge_platinum_donor
import io.ymusic.ui.resources.ymix_badge_silver_donor
import io.ymusic.ui.resources.ymix_tier_crown
import io.ymusic.ui.resources.ymix_tier_diamond
import io.ymusic.ui.resources.ymix_tier_gold
import io.ymusic.ui.resources.ymix_tier_platinum
import io.ymusic.ui.resources.ymix_tier_silver
import io.ymusic.ymix.YmixBadge
import org.jetbrains.compose.resources.StringResource
import org.jetbrains.compose.resources.stringResource

/** Sizes of the badge chip (PB-chat, PB-account). */
internal object BadgeMetrics {
    val ChipHeight = 18.dp
    val ChipIcon = 11.dp
    val LargeChipHeight = 22.dp
    val LargeChipIcon = 12.dp

    /** Off the spacing scale: the chip's side padding, 6 small and 8 large. */
    val ChipPadding = 6.dp
}

/** A badge's colours: [ink] on [plate]. The dark ones are the boards'; light keeps the hue, darker on paler. */
internal class BadgeColors(val plate: Color, val ink: Color)

@Composable
internal fun badgeColors(badge: YmixBadge): BadgeColors = if (DesignColors.isDark) {
    when (badge) {
        YmixBadge.SILVER -> BadgeColors(Color(0xFF2A2F38), Color(0xFFC9D1DC))
        YmixBadge.GOLD -> BadgeColors(Color(0xFF3A2F12), Color(0xFFF5C451))
        YmixBadge.PLATINUM -> BadgeColors(Color(0xFF13302F), Color(0xFF8FE3DD))
        YmixBadge.DIAMOND -> BadgeColors(Color(0xFF132A3D), Color(0xFF7CC4FF))
        YmixBadge.CROWN -> BadgeColors(Color(0xFF2E1F3D), Color(0xFFC9A2FF))
    }
} else {
    when (badge) {
        YmixBadge.SILVER -> BadgeColors(Color(0xFFE6EAF0), Color(0xFF4F5968))
        YmixBadge.GOLD -> BadgeColors(Color(0xFFFBEFD0), Color(0xFF8A5F00))
        YmixBadge.PLATINUM -> BadgeColors(Color(0xFFDDF3F1), Color(0xFF136B66))
        YmixBadge.DIAMOND -> BadgeColors(Color(0xFFDDEDFB), Color(0xFF1C5E9E))
        YmixBadge.CROWN -> BadgeColors(Color(0xFFEFE6FB), Color(0xFF7139B8))
    }
}

/** The badge's short name, "Gold": the chat chip (in capitals). */
internal fun badgeNameResource(badge: YmixBadge): StringResource = when (badge) {
    YmixBadge.SILVER -> Res.string.ymix_tier_silver
    YmixBadge.GOLD -> Res.string.ymix_tier_gold
    YmixBadge.PLATINUM -> Res.string.ymix_tier_platinum
    YmixBadge.DIAMOND -> Res.string.ymix_tier_diamond
    YmixBadge.CROWN -> Res.string.ymix_tier_crown
}

@Composable
internal fun badgeName(badge: YmixBadge): String = stringResource(badgeNameResource(badge))

/** The badge's full name, "Gold donor": the account page and the thank-you. */
@Composable
internal fun badgeDonorName(badge: YmixBadge): String = stringResource(
    when (badge) {
        YmixBadge.SILVER -> Res.string.ymix_badge_silver_donor
        YmixBadge.GOLD -> Res.string.ymix_badge_gold_donor
        YmixBadge.PLATINUM -> Res.string.ymix_badge_platinum_donor
        YmixBadge.DIAMOND -> Res.string.ymix_badge_diamond_donor
        YmixBadge.CROWN -> Res.string.ymix_badge_crown_donor
    },
)

/** The boards' badge marks (24-unit outline paths): shield, star, hexagon, gem, crown. */
private fun badgePath(badge: YmixBadge): String = when (badge) {
    YmixBadge.SILVER -> "M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"
    YmixBadge.GOLD -> "M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"
    YmixBadge.PLATINUM -> "M12 2l8.5 5v10L12 22l-8.5-5V7z"
    YmixBadge.DIAMOND -> "M6 3h12l3 6-9 12L3 9zM3 9h18M9 3l3 6 3-6M12 9v12"
    YmixBadge.CROWN -> "M3 8l4.5 4L12 5l4.5 7L21 8l-2 11H5z"
}

private val badgeIcons = HashMap<Pair<YmixBadge, Boolean>, ImageVector>()

/** [badge]'s mark as an outline icon, tinted by [Icon]; [bold] for the small chip, where a thin line would vanish. */
internal fun badgeIcon(badge: YmixBadge, bold: Boolean = false): ImageVector = badgeIcons.getOrPut(badge to bold) {
    ImageVector.Builder(name = "badge-${badge.wire}", defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
        .addPath(
            pathData = addPathNodes(badgePath(badge)),
            fill = null,
            stroke = SolidColor(Color.Black),
            strokeLineWidth = if (bold) 2.4f else 1.9f,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round,
        )
        .build()
}

/**
 * The badge beside a name: [badge]'s mark and its name on its plate. In the chat its short name in capitals ("GOLD"),
 * [large] on the account header its full name ("Gold donor"); either way read as the full name.
 */
@Composable
internal fun BadgeChip(badge: YmixBadge, modifier: Modifier = Modifier, large: Boolean = false) {
    val colors = badgeColors(badge)
    val fullName = badgeDonorName(badge)
    val shown = if (large) fullName else badgeName(badge).uppercase()
    Row(
        modifier.height(if (large) BadgeMetrics.LargeChipHeight else BadgeMetrics.ChipHeight).clip(RoundedCornerShape(50)).background(colors.plate)
            .padding(horizontal = if (large) DesignSpacing.Space8 else BadgeMetrics.ChipPadding)
            .clearAndSetSemantics { contentDescription = fullName },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(if (large) DesignSpacing.Space4 else DesignSpacing.Space2 + DesignSpacing.Space2 / 2),
    ) {
        Icon(badgeIcon(badge, bold = true), null, Modifier.size(if (large) BadgeMetrics.LargeChipIcon else BadgeMetrics.ChipIcon), tint = colors.ink)
        Text(
            shown,
            style = TextStyle(fontSize = if (large) 11.sp else 10.sp, fontWeight = FontWeight.ExtraBold, letterSpacing = 0.3.sp, color = colors.ink),
            maxLines = 1,
        )
    }
}

/** [badge]'s mark on its round plate, [size] across. */
@Composable
internal fun BadgePlate(badge: YmixBadge, size: Dp, iconSize: Dp, modifier: Modifier = Modifier) {
    val colors = badgeColors(badge)
    Box(modifier.size(size).clip(CircleShape).background(colors.plate), contentAlignment = Alignment.Center) {
        Icon(badgeIcon(badge), null, Modifier.size(iconSize), tint = colors.ink)
    }
}

/** [line] with its first [part] in [style]. */
internal fun boldPart(line: String, part: String, style: SpanStyle) = buildAnnotatedString {
    val at = line.indexOf(part)
    if (at < 0) {
        append(line)
    } else {
        append(line.substring(0, at))
        withStyle(style) { append(part) }
        append(line.substring(at + part.length))
    }
}
