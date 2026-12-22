package io.ymusic.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Sync
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.LastBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.constrainHeight
import androidx.compose.ui.unit.constrainWidth
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.ymusic.player.PlayableItem
import io.ymusic.player.PlayerError
import io.ymusic.player.Progress
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.badge_live
import io.ymusic.ui.resources.up_next
import io.ymusic.ui.resources.ymix_live_now_for_everyone
import io.ymusic.ui.resources.ymix_sync
import io.ymusic.ui.resources.ymix_sync_with_everyone
import io.ymusic.ymix.YmixPlay
import kotlinx.coroutines.delay
import org.jetbrains.compose.resources.stringResource
import kotlin.math.roundToInt
import kotlin.time.TimeSource

/** The green dot before the ymix mark and before a room's listener count. */
internal val YmixDot: Dp = 6.dp

/** The ymix mark's green, whatever the accent: the logo stays the brand's. */
internal val YmixBrandGreen: Color @Composable get() = if (DesignColors.isDark) YmixGreenOnPicture else Color(0xFF13803B)

/** The mark's green over a picture or a dark chip, whatever the theme. */
internal val YmixGreenOnPicture = Color(0xFF4ADE80)

/** The ground of a ymix mark or button on the app's surface. */
internal val YmixGreenSoft: Color @Composable get() = YmixBrandGreen.copy(alpha = 0.14f)

/**
 * "y" + green "mix", the brand mark, drawn from its outlines ([YMIX_MARK_Y_PATH]) so it looks the same everywhere. [size]
 * is the font size it matches; the mark's box is its ink, so a row centres it on its letters. Beside running text it
 * goes by its baseline instead (`alignByBaseline`), which it reports as text does; with that text's [beside] the two
 * stand on one line on a 1x screen too. [ink] colours the "y" (white over a picture).
 */
@Composable
internal fun YmixMark(
    size: TextUnit,
    modifier: Modifier = Modifier,
    ink: Color = DesignColors.InkStrong,
    green: Color = YmixBrandGreen,
    beside: BaselineSlip? = null,
) {
    val em = with(LocalDensity.current) { size.toDp() }
    Spacer(
        modifier.size(em * (YMIX_MARK_WIDTH / YMIX_MARK_UNITS_PER_EM), em * (YMIX_MARK_HEIGHT / YMIX_MARK_UNITS_PER_EM))
            .layout { measurable, constraints ->
                val placeable = measurable.measure(constraints)
                val baseline = ymixMarkBaseline(placeable.height)
                layout(placeable.width, placeable.height, mapOf(FirstBaseline to baseline, LastBaseline to baseline)) { placeable.place(0, 0) }
            }
            .drawBehind {
                val unit = em.toPx() / YMIX_MARK_UNITS_PER_EM
                val drop = beside?.let { ymixMarkDrop(this.size.height, em.toPx()) + it.px } ?: 0f
                withTransform({
                    translate(top = (this.size.height - YMIX_MARK_HEIGHT * unit) / 2 + drop)
                    scale(unit, unit, Offset.Zero)
                }) {
                    drawPath(YmixMarkY, ink)
                    drawPath(YmixMarkMix, green)
                }
            },
    )
}

private fun ymixMarkBaseline(height: Int): Int = (height * (YMIX_MARK_BASELINE / YMIX_MARK_HEIGHT)).roundToInt()

/** How far below the middle of a [height] box the mark goes for its letters to stand on the whole pixel the box reports. */
private fun ymixMarkDrop(height: Float, em: Float): Float {
    val unit = em / YMIX_MARK_UNITS_PER_EM
    return ymixMarkBaseline(height.roundToInt()) - ((height - YMIX_MARK_HEIGHT * unit) / 2 + YMIX_MARK_BASELINE * unit)
}

private val YmixMarkY by lazy { PathParser().parsePathString(YMIX_MARK_Y_PATH).toPath() }
private val YmixMarkMix by lazy { PathParser().parsePathString(YMIX_MARK_MIX_PATH).toPath() }

/**
 * How many pixels below the baseline it reports a text is drawn. Skia rounds the line's height for the one and its
 * ascent for the other, so at some sizes the two are a pixel apart; the mark beside the text moves by as much.
 */
@Stable
internal class BaselineSlip {
    var px by mutableIntStateOf(0)
        private set

    fun read(layout: TextLayoutResult) {
        val reported = layout.firstBaseline
        px = (reported - layout.getCursorRect(0).top).roundToInt() - reported.roundToInt()
    }
}

/**
 * One line of text in a chip or beside a dot, its ink centred in its own box. A text box centres the font's whole line
 * (ascent and descent), so letters ride low, by 2px at 12sp. This moves the text so the middle of its ink,
 * [inkMiddle] of the font size above the baseline, sits in the box's middle; the box keeps its size. The baseline is
 * the text layout's exact one: the rounded FirstBaseline is a pixel off at 1x. [style] needs its font size.
 */
@Composable
internal fun ChipText(
    text: String,
    style: TextStyle,
    modifier: Modifier = Modifier,
    overflow: TextOverflow = TextOverflow.Clip,
    beside: BaselineSlip? = null,
    inkMiddle: Float = INK_MIDDLE,
) {
    val baseline = remember { FloatArray(1) }
    Text(
        text,
        style = style,
        maxLines = 1,
        softWrap = false,
        overflow = overflow,
        onTextLayout = {
            baseline[0] = it.firstBaseline
            beside?.read(it)
        },
        modifier = modifier.layout { measurable, constraints ->
            val placeable = measurable.measure(constraints)
            val shift = placeable.height / 2f - (baseline[0] - style.fontSize.toPx() * inkMiddle)
            layout(placeable.width, placeable.height) { placeable.place(0, shift.roundToInt()) }
        },
    )
}

/** Where the middle of mixed-case text (ascenders and descenders) sits above the baseline, over the font size. */
private const val INK_MIDDLE = 0.30f

/** The same for capitals alone, which reach no lower than the baseline. */
internal const val CAPS_INK_MIDDLE = 0.36f

/**
 * The live dot of a playing room: the green dot sending out a fading ring every few seconds, like a radio on air. The
 * ring is drawn past the dot's bounds and only in the draw phase; between rings nothing animates, so no frames run.
 * Every dot keeps the same beat ([LiveRingEpoch]), so dots on one screen ring together.
 */
@Composable
internal fun YmixLiveDot(color: Color = YmixBrandGreen) {
    val ring = remember { Animatable(1f) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(LIVE_RING_PERIOD_MS - LiveRingEpoch.elapsedNow().inWholeMilliseconds % LIVE_RING_PERIOD_MS)
            ring.snapTo(0f)
            ring.animateTo(1f, tween(LIVE_RING_MS, easing = LinearOutSlowInEasing))
        }
    }
    Box(
        Modifier.size(YmixDot).drawBehind {
            val progress = ring.value
            if (progress < 1f) {
                val radius = size.minDimension / 2 * (1f + progress * (LIVE_RING_SCALE - 1f))
                drawCircle(color.copy(alpha = color.alpha * LIVE_RING_ALPHA * (1f - progress)), radius, style = Stroke(LIVE_RING_WIDTH.toPx()))
            }
            drawCircle(color)
        },
    )
}

private val LiveRingEpoch = TimeSource.Monotonic.markNow()
private const val LIVE_RING_MS = 1_400
private const val LIVE_RING_PERIOD_MS = 3_000L
private const val LIVE_RING_SCALE = 3.2f
private const val LIVE_RING_ALPHA = 0.8f
private val LIVE_RING_WIDTH = 1.5.dp

/** "• ymix" over the thumbnail of a song a station plays (the player's while following one, a station's among search results): the live dot and the mark on a dark chip. */
@Composable
internal fun YmixThumbTag(modifier: Modifier = Modifier) {
    Row(
        modifier.background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(4.dp))
            .padding(horizontal = DesignSpacing.Space4, vertical = DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
    ) {
        YmixLiveDot(YmixGreenOnPicture)
        YmixMark(10.sp, ink = Color.White, green = YmixGreenOnPicture)
    }
}

/**
 * A ymix room where a player names it: the green dot and the mark; ymix itself means live. Out of sync with the
 * followed station ([LocalLiveSync]) both are grey and the dot is still.
 */
@Composable
internal fun YmixLiveTag(style: TextStyle, modifier: Modifier = Modifier, beside: BaselineSlip? = null) {
    val outOfSync = LocalLiveSync.current != null
    // The dot goes down with the mark, so it stays on the middle of the letters.
    val onLine = if (beside == null) {
        Modifier
    } else {
        Modifier.drawWithContent {
            translate(top = ymixMarkDrop(size.height, style.fontSize.toPx()) + beside.px) { this@drawWithContent.drawContent() }
        }
    }
    Row(modifier.then(onLine), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        if (outOfSync) {
            Box(Modifier.size(YmixDot).background(DesignColors.InkFaint, CircleShape))
            YmixMark(style.fontSize, ink = DesignColors.InkFaint, green = DesignColors.InkFaint)
        } else {
            YmixLiveDot()
            YmixMark(style.fontSize)
        }
    }
}

/**
 * A heading in a station's list of songs, which starts at the live one: [live] is the mark, "LIVE" lit and "now, for
 * everyone" over that song, else "Up next" over the rest. The text is centred in the line; the mark and the lit word
 * stand on its baseline.
 */
@Composable
internal fun StationListHeading(live: Boolean, modifier: Modifier = Modifier) {
    val text = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkSoft)
    val slip = remember { BaselineSlip() }
    val litSlip = remember { BaselineSlip() }
    Layout(
        content = {
            if (live) {
                YmixMark(12.sp, beside = slip)
                ChipText(
                    stringResource(Res.string.badge_live),
                    TextStyle(fontSize = 11.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.Surface),
                    Modifier.background(YmixBrandGreen, RoundedCornerShape(4.dp)).padding(horizontal = LitWordInsetX, vertical = LitWordInsetY),
                    beside = litSlip,
                )
            }
            Text(
                stringResource(if (live) Res.string.ymix_live_now_for_everyone else Res.string.up_next),
                style = text,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                onTextLayout = slip::read,
            )
        },
        modifier = modifier.fillMaxWidth().padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space8, bottom = DesignSpacing.Space4)
            .heightIn(min = StationListHeadingLine).semantics { heading() },
    ) { measurables, constraints ->
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val mark = measurables.getOrNull(measurables.size - 3)?.measure(loose)
        val lit = measurables.getOrNull(measurables.size - 2)?.measure(loose)
        val litX = mark?.let { it.width + DesignSpacing.Space4.roundToPx() } ?: 0
        val wordsX = lit?.let { litX + it.width + (DesignSpacing.Space8 - DesignSpacing.Space2).roundToPx() } ?: 0
        val words = measurables.last().measure(loose.copy(maxWidth = (constraints.maxWidth - wordsX).coerceAtLeast(0)))
        val height = constraints.constrainHeight(maxOf(words.height, lit?.height ?: 0, mark?.height ?: 0))
        val wordsY = Alignment.CenterVertically.align(words.height, height)
        val baseline = wordsY + words[FirstBaseline]
        layout(constraints.constrainWidth(wordsX + words.width), height) {
            mark?.placeRelative(0, baseline - mark[FirstBaseline])
            lit?.placeRelative(litX, baseline - lit[FirstBaseline] + slip.px - litSlip.px)
            words.placeRelative(wordsX, wordsY)
        }
    }
}

/** The badge's height, so both headings are as tall. */
private val StationListHeadingLine = 20.dp

/** Off the spacing scale: the lit word's plate hugs its 11sp caps, between the scale's steps on both sides. */
private val LitWordInsetX = 5.dp
private val LitWordInsetY = 1.5.dp

/** The heading row [index] of a station's list carries when the list starts at the live song ([startsLive]). */
@Composable
internal fun StationRowHeading(index: Int, startsLive: Boolean) {
    if (startsLive && index <= 1) StationListHeading(live = index == 0)
}

/** The followed room's play the player is on (null otherwise): its trim is left out of the shown progress. */
internal val LocalLivePlay = compositionLocalOf<YmixPlay?> { null }

/** The station the player follows, as the players name it. */
@Immutable
internal data class LiveStation(val id: String, val title: String, val creator: String)

/** The station the player follows (null otherwise): the players name it where they name the artist. */
internal val LocalLiveStation = compositionLocalOf<LiveStation?> { null }

/** Why the followed station's live song can't play here, while it is the live one. Null otherwise. */
internal val LocalLiveCantPlay = compositionLocalOf<PlayerError?> { null }

/** A player's artist line: the followed station's title, else [artist]. */
@Composable
internal fun liveArtistText(artist: String?): String? = LocalLiveStation.current?.title ?: artist

/**
 * [this] as shown while following a room: the play's skipped intro and outro left out, so the progress runs over the
 * trimmed length as if they were not there. Unchanged otherwise.
 */
@Composable
internal fun Progress.liveShown(): Progress = trimmedFor(livePlayShown())

/** The play [liveShown] trims by, read in composition for a progress read later (a draw-phase lambda). */
@Composable
internal fun livePlayShown(): YmixPlay? = LocalLivePlay.current?.takeIf { LocalLiveFollowing.current }

internal fun Progress.trimmedFor(play: YmixPlay?): Progress {
    if (play == null || (play.skipStartMs == 0L && play.skipEndMs == 0L)) return this
    val length = play.playableMs.coerceAtLeast(1)
    return copy(
        positionMs = (positionMs - play.skipStartMs).coerceIn(0, length),
        durationMs = length,
        bufferedPositionMs = (bufferedPositionMs - play.skipStartMs).coerceIn(0, length),
    )
}

/** A player's artist line; under [LocalLiveFollowing] the ymix tag comes first, unless [tag] is false (the tag is elsewhere). */
@Composable
internal fun PlayerArtistLine(text: String?, style: TextStyle, tag: Boolean = true) {
    if (!tag || !LocalLiveFollowing.current) {
        text?.let { Text(it, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        return
    }
    val slip = remember { BaselineSlip() }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        YmixLiveTag(style, Modifier.alignByBaseline(), beside = slip)
        text?.let {
            Text("· $it", Modifier.alignByBaseline(), style = style, maxLines = 1, overflow = TextOverflow.Ellipsis, onTextLayout = slip::read)
        }
    }
}

/**
 * The live tag stands in for a player's duration: following a voting room, or a station while [current] is its live
 * song. Out of sync on that song the tag is grey and syncs.
 */
@Composable
internal fun liveTagShown(current: PlayableItem?): Boolean {
    if (!LocalLiveFollowing.current) return false
    return LocalLiveSync.current == null || current?.videoId()?.let { it == LocalLiveHead.current } == true
}

/** "⟳ ymix sync" in Now Playing's queue header while out of sync with the followed station: back to its live song. */
@Composable
internal fun YmixSyncChip(onClick: () -> Unit, fontSize: TextUnit, modifier: Modifier = Modifier) {
    Row(
        modifier.focusClip(RoundedCornerShape(50)).background(YmixGreenSoft).clickable(role = Role.Button, onClick = onClick)
            .a11yActionLabel(stringResource(Res.string.ymix_sync_with_everyone))
            .padding(horizontal = DesignSpacing.Space8, vertical = DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val icon = with(LocalDensity.current) { fontSize.toDp() } + DesignSpacing.Space2
        YmixSyncLabel(fontSize, icon, DesignSpacing.Space4, DesignColors.InkStrong, YmixBrandGreen)
    }
}

/**
 * "⟳ ymix sync" over the dimmed picture of a station the player is out of sync with. [stacked] over a small picture:
 * the word under the mark, so no language's is wider than the picture.
 */
@Composable
internal fun YmixSyncButton(onClick: () -> Unit, stacked: Boolean = false) {
    val ground = Modifier.background(Color.Black.copy(alpha = 0.7f)).clickable(role = Role.Button, onClick = onClick)
        .a11yActionLabel(stringResource(Res.string.ymix_sync_with_everyone))
    if (stacked) {
        Column(
            Modifier.focusClip(RoundedCornerShape(SyncStackedCorner)).then(ground).padding(horizontal = DesignSpacing.Space8, vertical = DesignSpacing.Space8),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Default.Sync, null, Modifier.padding(end = DesignSpacing.Space4).size(20.dp), tint = YmixGreenOnPicture)
                YmixMark(15.sp, ink = Color.White, green = YmixGreenOnPicture)
            }
            SyncWord(15.sp, Color.White)
        }
        return
    }
    Row(
        Modifier.focusClip(RoundedCornerShape(50)).then(ground).padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        YmixSyncLabel(15.sp, 20.dp, DesignSpacing.Space8, Color.White, YmixGreenOnPicture)
    }
}

private val SyncStackedCorner = 14.dp

/** The sync icon, the mark and the word; the screen reader's label is the button's own. */
@Composable
private fun YmixSyncLabel(fontSize: TextUnit, icon: Dp, iconGap: Dp, ink: Color, green: Color) {
    Icon(Icons.Default.Sync, null, Modifier.padding(end = iconGap).size(icon), tint = green)
    val slip = remember { BaselineSlip() }
    Row {
        YmixMark(fontSize, Modifier.padding(end = DesignSpacing.Space4).alignByBaseline(), ink = ink, green = green, beside = slip)
        SyncWord(fontSize, ink, Modifier.alignByBaseline(), slip)
    }
}

@Composable
private fun SyncWord(fontSize: TextUnit, ink: Color, modifier: Modifier = Modifier, beside: BaselineSlip? = null) {
    ChipText(
        stringResource(Res.string.ymix_sync),
        TextStyle(fontSize = fontSize, fontWeight = FontWeight.Bold, color = ink),
        modifier.clearAndSetSemantics {},
        overflow = TextOverflow.Ellipsis,
        beside = beside,
    )
}
