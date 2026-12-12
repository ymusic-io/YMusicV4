package io.ymusic.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.ymusic.player.Progress
import io.ymusic.ymix.YmixPlay
import kotlinx.coroutines.delay
import kotlin.math.roundToInt
import kotlin.time.TimeSource

/** The green dot before the ymix mark and before a room's listener count. */
internal val YmixDot: Dp = 6.dp

/** The ymix mark's green, whatever the accent: the logo stays the brand's. */
internal val YmixBrandGreen: Color @Composable get() = if (DesignColors.isDark) Color(0xFF4ADE80) else Color(0xFF13803B)

/**
 * "y" + green "mix", the brand mark, drawn from its outlines ([YMIX_MARK_Y_PATH]) so it looks the same everywhere. [size]
 * is the font size it matches; the mark's box is its ink, so a row centres it on its letters. [ink] colours the "y"
 * (white over a picture).
 */
@Composable
internal fun YmixMark(size: TextUnit, modifier: Modifier = Modifier, ink: Color = DesignColors.InkStrong) {
    val green = YmixBrandGreen
    val mark = remember(ink, green) { ymixMarkVector(ink, green) }
    val em = with(LocalDensity.current) { size.toDp() }
    Image(
        rememberVectorPainter(mark),
        contentDescription = null,
        modifier = modifier.size(em * (YMIX_MARK_WIDTH / YMIX_MARK_UNITS_PER_EM), em * (YMIX_MARK_HEIGHT / YMIX_MARK_UNITS_PER_EM)),
    )
}

private fun ymixMarkVector(ink: Color, green: Color): ImageVector =
    ImageVector.Builder(
        name = "ymix",
        defaultWidth = (YMIX_MARK_WIDTH / YMIX_MARK_UNITS_PER_EM).dp,
        defaultHeight = (YMIX_MARK_HEIGHT / YMIX_MARK_UNITS_PER_EM).dp,
        viewportWidth = YMIX_MARK_WIDTH,
        viewportHeight = YMIX_MARK_HEIGHT,
    ).addPath(addPathNodes(YMIX_MARK_Y_PATH), fill = SolidColor(ink))
        .addPath(addPathNodes(YMIX_MARK_MIX_PATH), fill = SolidColor(green))
        .build()

/**
 * One line of text in a chip or beside a dot, its ink centred in its own box. A text box centres the font's whole line
 * (ascent and descent), so letters ride low, by 2px at 12sp. This moves the text so the middle of its ink,
 * [INK_MIDDLE] of the font size above the baseline, sits in the box's middle; the box keeps its size. The baseline is
 * the text layout's exact one: the rounded FirstBaseline is a pixel off at 1x. [style] needs its font size.
 */
@Composable
internal fun ChipText(text: String, style: TextStyle, modifier: Modifier = Modifier) {
    val baseline = remember { FloatArray(1) }
    Text(
        text,
        style = style,
        maxLines = 1,
        softWrap = false,
        onTextLayout = { baseline[0] = it.firstBaseline },
        modifier = modifier.layout { measurable, constraints ->
            val placeable = measurable.measure(constraints)
            val shift = placeable.height / 2f - (baseline[0] - style.fontSize.toPx() * INK_MIDDLE)
            layout(placeable.width, placeable.height) { placeable.place(0, shift.roundToInt()) }
        },
    )
}

/** Where the middle of mixed-case text (ascenders and descenders) sits above the baseline, over the font size. */
private const val INK_MIDDLE = 0.30f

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

/** "• ymix" over a thumbnail while following a room: the live dot and the mark on a dark chip. */
@Composable
internal fun YmixThumbTag(modifier: Modifier = Modifier) {
    Row(
        modifier.background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(4.dp))
            .padding(horizontal = DesignSpacing.Space4, vertical = DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
    ) {
        YmixLiveDot()
        YmixMark(10.sp, ink = Color.White)
    }
}

/** A ymix room in a seek bar's duration slot: the green dot and the mark; ymix itself means live. */
@Composable
internal fun YmixLiveTag(style: TextStyle) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        YmixLiveDot()
        YmixMark(style.fontSize)
    }
}

/** The followed room's play the player is on (null otherwise): its trim is left out of the shown progress. */
internal val LocalLivePlay = compositionLocalOf<YmixPlay?> { null }

/**
 * [this] as shown while following a room: the play's skipped intro and outro left out, so the progress runs over the
 * trimmed length as if they were not there. Unchanged otherwise.
 */
@Composable
internal fun Progress.liveShown(): Progress = trimmedFor(livePlayShown())

/** The play [liveShown] trims by, read in composition for a progress read later (a draw-phase lambda). */
@Composable
internal fun livePlayShown(): YmixPlay? = LocalLivePlay.current?.takeIf { LocalLiveLocked.current }

internal fun Progress.trimmedFor(play: YmixPlay?): Progress {
    if (play == null || (play.skipStartMs == 0L && play.skipEndMs == 0L)) return this
    val length = play.playableMs.coerceAtLeast(1)
    return copy(
        positionMs = (positionMs - play.skipStartMs).coerceIn(0, length),
        durationMs = length,
        bufferedPositionMs = (bufferedPositionMs - play.skipStartMs).coerceIn(0, length),
    )
}

/** A player's artist line; under [LocalLiveLocked] the ymix tag comes first, unless [tag] is false (the tag is elsewhere). */
@Composable
internal fun PlayerArtistLine(text: String?, style: TextStyle, tag: Boolean = true) {
    if (!tag || !LocalLiveLocked.current) {
        text?.let { Text(it, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        return
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        YmixLiveTag(style)
        text?.let { Text("· $it", style = style, maxLines = 1, overflow = TextOverflow.Ellipsis) }
    }
}
