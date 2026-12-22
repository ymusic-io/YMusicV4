package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.FavoriteBorder
import androidx.compose.material.icons.outlined.Headphones
import androidx.compose.material.icons.outlined.MusicNote
import androidx.compose.material.icons.outlined.People
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.retry
import io.ymusic.ui.resources.ymix_listening
import io.ymusic.ui.resources.ymix_station_by
import io.ymusic.ui.resources.ymix_station_likes
import io.ymusic.ui.resources.ymix_station_listened
import io.ymusic.ymix.YmixPlay
import io.ymusic.ymix.YmixStation
import org.jetbrains.compose.resources.stringResource

/** Sizes of the station screens' own parts (ST-*.dc.html); spacing comes from [DesignSpacing]. */
internal object StationMetrics {
    val CardCorner = 16.dp
    val ThumbCorner = 12.dp
    val SmallThumbCorner = 8.dp

    /** A station's own picture on phone lists: the playing video's thumbnail cropped square. */
    val PhoneThumb = 76.dp

    /** A station's picture on wide lists, 16:9. */
    val WideThumbWidth = 160.dp
    val CompactWideThumbWidth = 136.dp

    /** A video row's 16:9 thumbnail in Up next. */
    val RowThumbWidth = 56.dp
    val WideRowThumbWidth = 64.dp

    val BadgeHeight = 16.dp
    val BadgeCorner = 4.dp
    val StatIcon = 13.dp
    val NoteIcon = 12.dp
    val ChipHeight = 32.dp
    val ChipIcon = 16.dp
    val SearchFieldHeight = 40.dp
    val FabHeight = 44.dp
    val FabIcon = 20.dp
    val LikeHeight = 36.dp
    val MenuHit = 40.dp
    val MenuSpinner = 18.dp
    val AccountAvatar = 32.dp
    val StateIcon = 34.dp
    val PanelCorner = 18.dp

    /** Off the spacing scale: the boards' gap between a card's picture and its text. */
    val CardGap = 12.dp

    /** Off the spacing scale: the boards' inset of a station card's picture from its edge. */
    val CardPadding = 10.dp
    val BarSearchMaxWidth = 460.dp
    val Spinner = 28.dp
    val LiveDot = 8.dp
    val SpinnerStroke = 3.dp

    /** Lists split into two columns from this width; the station screen's columns need it with the rail expanded. */
    val TwoColumnsFrom = 600.dp

    /** The station screen's window widths: the player column beside the tabs, then three columns. */
    val PlayerTabsFrom = 890.dp

    /** A window wider than tall takes the player column beside the tabs from this narrower width. */
    val PlayerTabsLandscapeFrom = 710.dp
    val ThreeColumnsFrom = 1500.dp

    /** A window wider than tall and lower than this lays out as a phone in landscape: the player column needs more. */
    val LandscapeBelowHeight = 600.dp

    /** The square radio art: the phone's card, the player column's, and from [RadioArtLargeFrom] the large one. */
    val RadioArtPhone = 136.dp
    val RadioArt = 240.dp
    val RadioArtLarge = 280.dp
    val RadioArtLargeFrom = 1400.dp
    val RadioCorner = 22.dp
    val RadioProgressHeight = 5.dp
    val ArtShadow = 24.dp

    /** Now Playing's audio-only backdrop: the same blur and dim. */
    val BackdropBlur = 28.dp
    const val BackdropDim = 0.36f
    val PlayerColumnWidth = 440.dp
    const val PlayerColumnShare = 0.45f
    val PanelTabsWidth = 300.dp

    /** Landscape: the player side's share of the width (the rest is Up next | Chat), and its art's smallest size. */
    const val LandscapePlayerShare = 0.4f
    val RadioArtLandscapeMin = 88.dp

    /** Landscape's player side narrower than this drops the radio card's art. */
    val LandscapeArtFrom = 345.dp

    /** Landscape's player side from this height shows the player column (art over title) instead of the radio card. */
    val LandscapeColumnFrom = 360.dp

    /** The least chat a phone shows under the radio card on opening the chat tab; with less, the card collapses. */
    val PortraitChatMinShown = 240.dp
    val PinnedShadow = 12.dp
    const val Scrim = 0.35f
    const val CantPlayDim = 0.85f
}

/** The boards' amber: a play that can't play here, a video blocked in some countries, the tickets warning. */
internal val CantPlayInk: Color @Composable get() = if (DesignColors.isDark) Color(0xFFF5C451) else Color(0xFF8A5A00)
internal val CantPlaySoft: Color @Composable get() = if (DesignColors.isDark) Color(0xFF3A2F12) else Color(0xFFFFF1CC)
internal val CantPlayNoteInk: Color @Composable get() = if (DesignColors.isDark) Color(0xFFF3E3B5) else Color(0xFF5C3D00)
internal val CantPlayOnPicture = Color(0xFFF5C451)

/** A country as a two-letter badge, never a flag. */
@Composable
internal fun CountryBadge(code: String, modifier: Modifier = Modifier) {
    Box(
        modifier.height(StationMetrics.BadgeHeight).clip(RoundedCornerShape(StationMetrics.BadgeCorner)).background(DesignColors.FieldPill)
            .padding(horizontal = DesignSpacing.Space4),
        contentAlignment = Alignment.Center,
    ) {
        ChipText(
            code,
            TextStyle(fontSize = 10.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkMuted, letterSpacing = 0.4.sp),
            inkMiddle = CAPS_INK_MIDDLE,
        )
    }
}

/** "by Linh" with the station's country badge. */
@Composable
internal fun CreatorLine(station: YmixStation, fontSize: Float = 12f, modifier: Modifier = Modifier) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2)) {
        Text(
            stringResource(Res.string.ymix_station_by, station.creator.nickname),
            style = TextStyle(fontSize = fontSize.sp, color = DesignColors.InkSoft),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f, fill = false),
        )
        station.country?.let { CountryBadge(it) }
    }
}

/** A station's picture: its playing video's thumbnail, cropped to the box. */
@Composable
internal fun StationThumb(station: YmixStation, modifier: Modifier, corner: Dp = StationMetrics.ThumbCorner) {
    VideoThumb(station.now?.videoId, modifier, corner)
}

@Composable
internal fun VideoThumb(videoId: String?, modifier: Modifier, corner: Dp = StationMetrics.SmallThumbCorner) {
    val shape = RoundedCornerShape(corner)
    Box(modifier.clip(shape).background(DesignColors.Placeholder)) {
        videoId?.let { ArtImage(ymixThumbnailUrl(it), shape) }
    }
}

/** A 16:9 [VideoThumb] [width] wide. */
@Composable
internal fun WideVideoThumb(videoId: String?, width: Dp, corner: Dp = StationMetrics.SmallThumbCorner) {
    VideoThumb(videoId, Modifier.size(width, width * 9 / 16), corner)
}

/** "♫ Snowman · WYS": what a station plays now. */
@Composable
internal fun NowPlayingLine(play: YmixPlay, fontSize: Float = 12f, modifier: Modifier = Modifier) {
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        Icon(Icons.Outlined.MusicNote, null, Modifier.size(StationMetrics.NoteIcon), tint = YmixAccentInk)
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(color = DesignColors.Ink)) { append(play.title) }
                if (play.channel.isNotEmpty()) {
                    withStyle(SpanStyle(color = DesignColors.InkSoft)) { append(" · ${play.channel}") }
                }
            },
            style = TextStyle(fontSize = fontSize.sp),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/**
 * A station's numbers with the boards' icons: people listening now, people who ever listened, likes. Read as one line;
 * a null one is left out.
 */
@Composable
internal fun StationStats(listening: Int?, listened: Int?, likes: Int?, modifier: Modifier = Modifier, fontSize: Float = 12f) {
    val listeningText = listening?.let { stringResource(Res.string.ymix_listening, formatCount(it)) }
    val listenedText = listened?.let { stringResource(Res.string.ymix_station_listened, compactCount(it)) }
    val likesText = likes?.let { stringResource(Res.string.ymix_station_likes, compactCount(it)) }
    val spoken = listOfNotNull(listeningText, listenedText, likesText).joinToString(", ")
    Row(
        modifier.clearAndSetSemantics { contentDescription = spoken },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
    ) {
        listening?.let { Stat(Icons.Outlined.Headphones, formatCount(it), fontSize, strong = true) }
        listened?.let { Stat(Icons.Outlined.People, compactCount(it), fontSize) }
        likes?.let { Stat(Icons.Outlined.FavoriteBorder, compactCount(it), fontSize) }
    }
}

@Composable
private fun Stat(icon: ImageVector, text: String, fontSize: Float, strong: Boolean = false) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        Icon(icon, null, Modifier.size(StationMetrics.StatIcon), tint = DesignColors.InkSoft)
        Text(
            text,
            style = TextStyle(
                fontSize = fontSize.sp,
                fontWeight = if (strong) FontWeight.Bold else FontWeight.Normal,
                color = if (strong) DesignColors.InkStrong else DesignColors.InkSoft,
                fontFeatureSettings = "tnum",
            ),
            maxLines = 1,
        )
    }
}

/** A station card's ground: the settings card fill with a hairline. */
@Composable
internal fun Modifier.stationCardGround(): Modifier {
    val shape = RoundedCornerShape(StationMetrics.CardCorner)
    return focusClip(shape).background(DesignColors.SettingsCard).border(1.dp, DesignColors.Divider, shape)
}

/** A count as the station lists show it: 940, 2.1k, 48k, 312k, 1.2M (a decimal below 100 of the unit, cut, not rounded up). */
internal fun compactCount(count: Int): String {
    fun scaled(value: Double, unit: String): String {
        val text = if (value < 100) ((value * 10).toLong() / 10.0).toString().removeSuffix(".0") else value.toLong().toString()
        return text + unit
    }
    return when {
        count < 1_000 -> count.toString()
        count < 1_000_000 -> scaled(count / 1_000.0, "k")
        else -> scaled(count / 1_000_000.0, "M")
    }
}

/** How the station list lays out: a phone's one column, or a tablet's two (ST-list-tablet-*.dc.html). */
internal enum class StationListLayout { Phone, TabletPortrait, TabletLandscape }

/** How the station screen lays out (F-*.dc.html). */
internal enum class StationLayout { Portrait, Landscape, PlayerTabs, ThreeColumns }

/**
 * The station screen's layout for a screen measured at [size], by the window's size; the column layouts only with
 * [StationMetrics.TwoColumnsFrom] of the screen left with the rail expanded ([railStableWidth]).
 */
@Composable
internal fun stationLayout(size: DpSize): StationLayout {
    val container = LocalWindowInfo.current.containerSize
    val window = if (container.width > 0) with(LocalDensity.current) { container.toSize().toDpSize() } else size
    val columns = railStableWidth(size.width) >= StationMetrics.TwoColumnsFrom
    return when {
        window.width > window.height && window.height < StationMetrics.LandscapeBelowHeight -> StationLayout.Landscape
        !columns -> StationLayout.Portrait
        window.width >= StationMetrics.ThreeColumnsFrom -> StationLayout.ThreeColumns
        window.width >= StationMetrics.PlayerTabsFrom -> StationLayout.PlayerTabs
        window.width > window.height && window.width >= StationMetrics.PlayerTabsLandscapeFrom -> StationLayout.PlayerTabs
        else -> StationLayout.Portrait
    }
}

/** [stationListLayout] of a screen measured at [size], its width read as if the rail were expanded ([railStableWidth]). */
@Composable
@ReadOnlyComposable
internal fun stationScreenLayout(size: DpSize): StationListLayout = stationListLayout(DpSize(railStableWidth(size.width), size.height))

internal fun stationListLayout(size: DpSize): StationListLayout = when {
    size.width < StationMetrics.TwoColumnsFrom -> StationListLayout.Phone
    size.width > size.height -> StationListLayout.TabletLandscape
    else -> StationListLayout.TabletPortrait
}

/** The window's size until the screen measured its own. */
@Composable
internal fun rememberScreenSize(): MutableState<DpSize> {
    val window = LocalWindowInfo.current.containerSize
    val density = LocalDensity.current
    return remember { mutableStateOf(with(density) { window.toSize().toDpSize() }) }
}

@Composable
internal fun ListSpinner() {
    CircularProgressIndicator(Modifier.size(StationMetrics.Spinner), color = YmixAccent, strokeWidth = StationMetrics.SpinnerStroke)
}

/** A list's whole page saying why it is empty, with Retry when [onRetry]. */
@Composable
internal fun ListMessage(text: String, onRetry: (() -> Unit)?) {
    Column(
        Modifier.fillMaxSize().padding(DesignSpacing.Space24),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(text, style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted, textAlign = TextAlign.Center))
        onRetry?.let { TextButton(onClick = it) { Text(stringResource(Res.string.retry), color = YmixAccentInk) } }
    }
}
