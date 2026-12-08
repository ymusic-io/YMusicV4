package io.ymusic.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.PaintingStyle
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.player.Player
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.random.Random
import androidx.compose.ui.graphics.Canvas as BitmapCanvas

/**
 * The ymix screen's picture while a room plays here: a Windows Media Player "Ambience"-style feedback tunnel, added
 * (black = nothing) over what is drawn beneath it. Each
 * frame redraws the last one zoomed, turned and darkened toward the preset's colour around the art, then draws the
 * waveform being heard as rings in the art's rounded-square shape, just outside its edge ([AmbienceAnchor]), so the
 * wave seems to come out of the art; a bass hit kicks the zoom. The colours come from [thumbnailUrl]
 * ([thumbnailPalette]); the preset changes to a random one every [AMBIENCE_PRESET_MS], blended in. It draws at a low
 * resolution (blown up, the blur is part of the look) and only while the player plays and the window shows. The Rust
 * app's `ymix_ambience.rs` is the same renderer.
 */
@Composable
internal fun YmixAmbience(player: Player, thumbnailUrl: String?, anchor: AmbienceAnchor, modifier: Modifier = Modifier, strength: Float = 1f) {
    val status by player.status.collectAsStateWithLifecycle()
    val sampling = status.showsPause() && windowVisible()
    val cornerPx = with(LocalDensity.current) { anchor.corner.toPx() }
    val box = remember { arrayOfNulls<LayoutCoordinates>(1) }
    BoxWithConstraints(modifier.onGloballyPositioned { box[0] = it }) {
        val aspect = if (constraints.hasBoundedHeight && constraints.maxWidth > 0) {
            constraints.maxHeight.toFloat() / constraints.maxWidth
        } else {
            9f / 16f
        }
        val renderer = remember { AmbienceRenderer(Random.Default.nextLong()) }
        var shown by remember { mutableStateOf<ImageBitmap?>(null) }
        LaunchedEffect(renderer, aspect) { renderer.resize(aspect) }
        LaunchedEffect(renderer, strength) { renderer.strength = strength }
        val loader = LocalImageLoader.current
        LaunchedEffect(renderer, thumbnailUrl, loader) {
            val url = thumbnailUrl ?: return@LaunchedEffect
            val request = artImageRequest(url, AMBIENCE_THUMB_WIDTH, AMBIENCE_THUMB_HEIGHT)
            val thumbnail = loader?.let { it.peek(request) ?: it.loadOrNull(request) } ?: return@LaunchedEffect
            renderer.setPalette(withContext(Dispatchers.Default) { thumbnailPalette(thumbnail) })
        }
        LaunchedEffect(renderer, sampling) {
            if (!sampling) return@LaunchedEffect
            val wave = FloatArray(AMBIENCE_WAVE_SAMPLES)
            val levels = FloatArray(AMBIENCE_LEVELS)
            var last = 0L
            while (true) {
                val now = withFrameNanos { it }
                if (now - last < AMBIENCE_FRAME_NS) continue
                last = now
                // Native: waits on the audio threads' locks.
                val (waveCount, levelCount) = withContext(Dispatchers.Default) { player.pcmWave(wave) to player.pcmLevels(levels) }
                renderer.step(wave, waveCount, levels, levelCount, anchor.frameIn(box[0], renderer.width, renderer.height, cornerPx))
                shown = renderer.image
            }
        }
        Canvas(Modifier.matchParentSize()) {
            val image = shown ?: return@Canvas
            clipRect {
                drawImage(
                    image,
                    srcOffset = IntOffset.Zero,
                    srcSize = IntSize(image.width, image.height),
                    dstOffset = IntOffset.Zero,
                    dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()),
                    blendMode = BlendMode.Plus,
                    filterQuality = FilterQuality.Low,
                )
            }
        }
    }
}

/**
 * Where the art sits over a [YmixAmbience]: the art reports its layout through [Modifier.ambienceArt] and the rings
 * follow its edge. [corner] is the art's corner radius.
 */
internal class AmbienceAnchor(val corner: Dp) {
    var art: LayoutCoordinates? = null

    /**
     * The art in the renderer's pixels, for a [width] × [height] renderer stretched over [box] (its height is clamped,
     * so the two axes can scale apart); null until both are laid out.
     */
    fun frameIn(box: LayoutCoordinates?, width: Int, height: Int, cornerPx: Float): ArtFrame? {
        val art = art ?: return null
        if (box == null || !box.isAttached || !art.isAttached || box.size.width <= 0 || box.size.height <= 0 || height <= 0) return null
        val bounds = box.localBoundingBoxOf(art, clipBounds = false)
        val scaleX = width.toFloat() / box.size.width
        val scaleY = height.toFloat() / box.size.height
        return ArtFrame(bounds.center.x * scaleX, bounds.center.y * scaleY, bounds.width / 2 * scaleX, bounds.height / 2 * scaleY, cornerPx * min(scaleX, scaleY))
    }
}

internal fun Modifier.ambienceArt(anchor: AmbienceAnchor): Modifier = onGloballyPositioned { anchor.art = it }

/** A rounded rectangle by its centre, half sizes and corner radius. */
internal data class ArtFrame(val centerX: Float, val centerY: Float, val halfWidth: Float, val halfHeight: Float, val corner: Float)

/** The feedback renderer, independent of Compose state; one frame per [step]. */
internal class AmbienceRenderer(seed: Long) {
    private val random = Random(seed)
    private var front: ImageBitmap? = null
    private var back: ImageBitmap? = null
    private var frontCanvas: BitmapCanvas? = null
    private var backCanvas: BitmapCanvas? = null
    private var palette = listOf(Color.White)
    private var current = AmbiencePreset.random(random, palette)
    private var target = current
    private var frames = 0
    private var kick = 0f
    private var bassAverage = 0f
    private var kickCooldown = 0

    /** Scales the wave's alpha: [AMBIENCE_PHONE_STRENGTH] on phones. */
    var strength = 1f

    /** How loud it is now, 0..1, smoothed: silence draws nothing. */
    private var energy = 0f
    private val ring = Path()
    private val ringSamples = FloatArray(AMBIENCE_RING_POINTS)
    private val outline = RoundedOutline()
    private val feedback = Paint().apply { filterQuality = FilterQuality.Low }
    private val clear = Paint().apply { color = Color.Black }
    private val glow = Paint().apply {
        style = PaintingStyle.Stroke
        strokeWidth = 4f
        blendMode = BlendMode.Plus
        isAntiAlias = true
    }
    private val core = Paint().apply {
        style = PaintingStyle.Stroke
        strokeWidth = 1.5f
        blendMode = BlendMode.Plus
        isAntiAlias = true
    }
    /** The thumbnail's colours: the preset leans to one, each ring takes the next. */
    fun setPalette(colors: List<Color>) {
        if (colors.isEmpty()) return
        palette = colors
        target = target.copy(color = colors[random.nextInt(colors.size)])
    }

    /** The last frame drawn; null before the first. */
    val image: ImageBitmap? get() = front

    val width: Int get() = AMBIENCE_WIDTH

    /** 0 before [resize]. */
    val height: Int get() = front?.height ?: 0

    /** Sizes the buffers for a box of height/width [aspect]; a new size starts from black. */
    fun resize(aspect: Float) {
        val height = (AMBIENCE_WIDTH * aspect).roundToInt().coerceIn(AMBIENCE_MIN_HEIGHT, AMBIENCE_MAX_HEIGHT)
        if (front?.height == height) return
        front = ImageBitmap(AMBIENCE_WIDTH, height).also { frontCanvas = BitmapCanvas(it) }
        back = ImageBitmap(AMBIENCE_WIDTH, height).also { backCanvas = BitmapCanvas(it) }
    }

    /** [art] is where the drawing starts from; null puts a square in the middle. */
    fun step(wave: FloatArray, waveCount: Int, levels: FloatArray, levelCount: Int, art: ArtFrame?) {
        val previous = front ?: return
        val next = back ?: return
        val previousCanvas = frontCanvas ?: return
        val canvas = backCanvas ?: return
        frames++
        if (frames % AMBIENCE_PRESET_FRAMES == 0) target = AmbiencePreset.random(random, palette)
        current = current.toward(target, AMBIENCE_BLEND)
        val bassBands = min(AMBIENCE_BASS_BANDS, levelCount)
        var bass = 0f
        for (band in 0 until bassBands) bass += levels[band]
        if (bassBands > 0) bass /= bassBands
        bassAverage = bassAverage * 0.95f + bass * 0.05f
        if (kickCooldown > 0) kickCooldown--
        if (bass > bassAverage * 1.35f && bass > 0.25f && kickCooldown == 0) {
            kick = 1f
            kickCooldown = 12
        }
        var square = 0f
        for (index in 0 until waveCount) square += wave[index] * wave[index]
        val loudness = if (waveCount > 0) kotlin.math.sqrt(square / waveCount) else 0f
        energy = energy * 0.8f + (loudness * AMBIENCE_LOUDNESS_GAIN).coerceIn(0f, 1f) * 0.2f
        val width = next.width.toFloat()
        val height = next.height.toFloat()
        val shortSide = min(width, height)
        val frame = art ?: ArtFrame(width / 2, height / 2, shortSide * 0.2f, shortSide * 0.2f, shortSide * 0.03f)
        canvas.drawRect(0f, 0f, width, height, clear)
        tunnel(canvas, previous, wave, waveCount, frame, shortSide)
        kick *= 0.85f
        front = next
        back = previous
        frontCanvas = canvas
        backCanvas = previousCanvas
    }

    private fun tunnel(canvas: BitmapCanvas, previous: ImageBitmap, wave: FloatArray, waveCount: Int, frame: ArtFrame, shortSide: Float) {
        val time = frames / AMBIENCE_FPS
        val centerX = frame.centerX
        val centerY = frame.centerY
        val decay = current.decay
        feedback.colorFilter = ColorFilter.colorMatrix(
            ColorMatrix(
                floatArrayOf(
                    decay * (AMBIENCE_TINT_BASE + (1f - AMBIENCE_TINT_BASE) * current.color.red), 0f, 0f, 0f, 0f,
                    0f, decay * (AMBIENCE_TINT_BASE + (1f - AMBIENCE_TINT_BASE) * current.color.green), 0f, 0f, 0f,
                    0f, 0f, decay * (AMBIENCE_TINT_BASE + (1f - AMBIENCE_TINT_BASE) * current.color.blue), 0f, 0f,
                    0f, 0f, 0f, 1f, 0f,
                ),
            ),
        )
        val zoom = current.zoom + 0.02f * kick
        canvas.save()
        canvas.translate(centerX, centerY)
        canvas.rotate(current.spin * (1f + kick))
        canvas.scale(zoom, zoom)
        canvas.translate(-centerX, -centerY)
        canvas.drawImageRect(previous, IntOffset.Zero, IntSize(previous.width, previous.height), IntOffset.Zero, IntSize(previous.width, previous.height), feedback)
        canvas.restore()
        if (energy < AMBIENCE_SILENCE) return
        val first = palette.indexOf(target.color).coerceAtLeast(0)
        for (index in 0 until current.rings) {
            val color = if (index == 0) current.color else palette[(first + index) % palette.size]
            glow.color = color.copy(alpha = 0.06f * energy * strength)
            core.color = lerpColor(color, Color.White, 0.1f).copy(alpha = 0.35f * energy * strength)
            val gap = (current.ringGap + index * AMBIENCE_RING_SPACING + 0.03f * kick) * shortSide
            val phase = time * 0.02f * (if (index % 2 == 0) 1f else -1f)
            outlinePath(ring, ringSamples, outline, wave, waveCount, frame, gap, current.ringAmp * shortSide, phase)
            canvas.drawPath(ring, glow)
            canvas.drawPath(ring, core)
        }
    }
}

/**
 * A closed loop of [AMBIENCE_RING_POINTS] points along [frame]'s outline grown by [gap], each pushed along the
 * outline's normal by the waveform's samples (never inside the art). [phase] (0..1) slides the samples around it.
 * [samples] (one per point) and [outline] are scratch, reused every frame.
 */
private fun outlinePath(
    path: Path,
    samples: FloatArray,
    outline: RoundedOutline,
    wave: FloatArray,
    count: Int,
    frame: ArtFrame,
    gap: Float,
    amplitude: Float,
    phase: Float,
) {
    path.reset()
    val points = AMBIENCE_RING_POINTS
    val bucket = max(1, count / points)
    for (point in 0 until points) {
        samples[point] = if (count <= 0) {
            0f
        } else {
            var sum = 0f
            val start = min(point * bucket, count - 1)
            val end = min(start + bucket, count)
            for (index in start until end) sum += wave[index]
            sum / (end - start)
        }
    }
    // The last points ease into the first, so the loop closes without a step.
    for (index in 0 until AMBIENCE_RING_SEAM) {
        val point = points - AMBIENCE_RING_SEAM + index
        val weight = (index + 1f) / (AMBIENCE_RING_SEAM + 1f)
        samples[point] = samples[point] * (1f - weight) + samples[0] * weight
    }
    outline.set(frame.centerX, frame.centerY, frame.halfWidth + gap, frame.halfHeight + gap, frame.corner + gap)
    for (point in 0 until points) {
        outline.locate(((point.toFloat() / points + phase).mod(1f)) * outline.length)
        val push = max(-gap, samples[point].coerceIn(-1f, 1f) * amplitude)
        val x = outline.x + outline.normalX * push
        val y = outline.y + outline.normalY * push
        if (point == 0) path.moveTo(x, y) else path.lineTo(x, y)
    }
    path.close()
}

/** A rounded rectangle's outline walked by distance, clockwise from the top edge's left end; [set] reshapes it in place. */
private class RoundedOutline {
    private var radius = 0f
    private var straightX = 0f
    private var straightY = 0f
    private var arc = 0f
    private var left = 0f
    private var right = 0f
    private var top = 0f
    private var bottom = 0f
    var length = 0f
        private set

    /** The point [locate] found, and its outward normal. */
    var x = 0f
        private set
    var y = 0f
        private set
    var normalX = 0f
        private set
    var normalY = 0f
        private set

    fun set(centerX: Float, centerY: Float, halfWidth: Float, halfHeight: Float, corner: Float) {
        radius = corner.coerceIn(0f, min(halfWidth, halfHeight))
        straightX = 2 * (halfWidth - radius)
        straightY = 2 * (halfHeight - radius)
        arc = PI.toFloat() / 2 * radius
        left = centerX - halfWidth + radius
        right = centerX + halfWidth - radius
        top = centerY - halfHeight + radius
        bottom = centerY + halfHeight - radius
        length = 2 * straightX + 2 * straightY + 4 * arc
    }

    fun locate(distance: Float) {
        var rest = distance
        if (rest < straightX) return point(left + rest, top - radius, 0f, -1f)
        rest -= straightX
        if (rest < arc) return corner(right, top, -90f, rest)
        rest -= arc
        if (rest < straightY) return point(right + radius, top + rest, 1f, 0f)
        rest -= straightY
        if (rest < arc) return corner(right, bottom, 0f, rest)
        rest -= arc
        if (rest < straightX) return point(right - rest, bottom + radius, 0f, 1f)
        rest -= straightX
        if (rest < arc) return corner(left, bottom, 90f, rest)
        rest -= arc
        if (rest < straightY) return point(left - radius, bottom - rest, -1f, 0f)
        rest -= straightY
        corner(left, top, 180f, rest.coerceAtMost(arc))
    }

    private fun point(x: Float, y: Float, normalX: Float, normalY: Float) {
        this.x = x
        this.y = y
        this.normalX = normalX
        this.normalY = normalY
    }

    private fun corner(x: Float, y: Float, fromDegrees: Float, along: Float) {
        val angle = (fromDegrees * PI.toFloat() / 180f) + if (radius > 0f) along / radius else 0f
        val normalX = cos(angle)
        val normalY = sin(angle)
        point(x + normalX * radius, y + normalY * radius, normalX, normalY)
    }
}

private fun lerpColor(from: Color, to: Color, fraction: Float) = Color(
    red = from.red + (to.red - from.red) * fraction,
    green = from.green + (to.green - from.green) * fraction,
    blue = from.blue + (to.blue - from.blue) * fraction,
)

/** One look: how the tunnel moves, how long trails last, and the rings' colour and shape. */
internal data class AmbiencePreset(
    val zoom: Float,
    /** Degrees per frame. */
    val spin: Float,
    val decay: Float,
    val color: Color,
    /** From the art's edge; fractions of the box's short side. */
    val ringGap: Float,
    val ringAmp: Float,
    val rings: Int,
) {
    fun toward(other: AmbiencePreset, fraction: Float) = AmbiencePreset(
        zoom = zoom + (other.zoom - zoom) * fraction,
        spin = spin + (other.spin - spin) * fraction,
        decay = decay + (other.decay - decay) * fraction,
        color = lerpColor(color, other.color, fraction),
        ringGap = ringGap + (other.ringGap - ringGap) * fraction,
        ringAmp = ringAmp + (other.ringAmp - ringAmp) * fraction,
        rings = other.rings,
    )

    companion object {
        fun random(random: Random, palette: List<Color>) = AmbiencePreset(
            zoom = 1.018f + random.nextFloat() * 0.017f,
            spin = (random.nextFloat() * 2f - 1f) * 0.4f,
            decay = 0.78f + random.nextFloat() * 0.06f,
            color = palette[random.nextInt(palette.size)],
            ringGap = 0.005f + random.nextFloat() * 0.02f,
            ringAmp = 0.05f + random.nextFloat() * 0.09f,
            rings = 1 + random.nextInt(2),
        )
    }
}

/**
 * Up to [PALETTE_SIZE] glow colours from a thumbnail: its pixels grouped into [HUE_BINS] hues, weighted by how vivid
 * they are (dark and grey ones left out), the strongest groups averaged and lifted to a bright, saturated tone. White
 * for a picture with no colour.
 */
internal fun thumbnailPalette(thumbnail: ImageBitmap): List<Color> {
    val pixels = IntArray(thumbnail.width * thumbnail.height)
    thumbnail.readPixels(pixels)
    val weights = FloatArray(HUE_BINS)
    val sums = Array(HUE_BINS) { FloatArray(3) }
    for (pixel in pixels) {
        val red = (pixel shr 16 and 0xFF) / 255f
        val green = (pixel shr 8 and 0xFF) / 255f
        val blue = (pixel and 0xFF) / 255f
        val high = max(red, max(green, blue))
        val low = min(red, min(green, blue))
        if (high < 0.15f) continue
        val saturation = (high - low) / high
        if (saturation < 0.2f) continue
        val bin = (hueOf(red, green, blue, high, low) * HUE_BINS).toInt().coerceIn(0, HUE_BINS - 1)
        val weight = saturation * high
        weights[bin] += weight
        sums[bin][0] += red * weight
        sums[bin][1] += green * weight
        sums[bin][2] += blue * weight
    }
    val strongest = weights.maxOrNull() ?: 0f
    if (strongest <= 0f) return listOf(Color.White)
    return weights.indices
        .filter { weights[it] >= strongest * 0.1f }
        .sortedByDescending { weights[it] }
        .take(PALETTE_SIZE)
        .map { bin -> glowColor(sums[bin][0] / weights[bin], sums[bin][1] / weights[bin], sums[bin][2] / weights[bin]) }
}

/** Hue in 0..1. */
private fun hueOf(red: Float, green: Float, blue: Float, high: Float, low: Float): Float {
    val span = high - low
    if (span <= 0f) return 0f
    val sixth = when (high) {
        red -> ((green - blue) / span).mod(6f)
        green -> (blue - red) / span + 2f
        else -> (red - green) / span + 4f
    }
    return sixth / 6f
}

/** The same hue at least 0.55 saturated and 0.9 bright, so it glows on black. */
private fun glowColor(red: Float, green: Float, blue: Float): Color {
    val high = max(red, max(green, blue))
    val low = min(red, min(green, blue))
    val hue = hueOf(red, green, blue, high, low)
    val saturation = if (high > 0f) max((high - low) / high, 0.55f) else 0f
    val value = max(high, 0.9f)
    val chroma = value * saturation
    val sixth = hue * 6f
    val second = chroma * (1f - kotlin.math.abs(sixth.mod(2f) - 1f))
    val (r, g, b) = when (sixth.toInt().coerceIn(0, 5)) {
        0 -> Triple(chroma, second, 0f)
        1 -> Triple(second, chroma, 0f)
        2 -> Triple(0f, chroma, second)
        3 -> Triple(0f, second, chroma)
        4 -> Triple(second, 0f, chroma)
        else -> Triple(chroma, 0f, second)
    }
    val offset = value - chroma
    return Color(r + offset, g + offset, b + offset)
}

/** On a phone's small picture the wave stands out more: it is drawn fainter there. */
internal const val AMBIENCE_PHONE_STRENGTH = 0.85f

private const val AMBIENCE_WIDTH = 320
private const val AMBIENCE_MIN_HEIGHT = 120
private const val AMBIENCE_MAX_HEIGHT = 640
private const val AMBIENCE_FPS = 30f
private const val AMBIENCE_FRAME_NS = 1_000_000_000L / 30 - 2_000_000L
private const val AMBIENCE_PRESET_MS = 24_000
private const val AMBIENCE_PRESET_FRAMES = (AMBIENCE_PRESET_MS / 1000) * 30
private const val AMBIENCE_BLEND = 0.015f
private const val AMBIENCE_THUMB_WIDTH = 96
private const val AMBIENCE_THUMB_HEIGHT = 54
private const val HUE_BINS = 12
private const val PALETTE_SIZE = 3
private const val AMBIENCE_WAVE_SAMPLES = 1024
private const val AMBIENCE_LEVELS = 40
private const val AMBIENCE_BASS_BANDS = 5
private const val AMBIENCE_RING_POINTS = 128
private const val AMBIENCE_RING_SEAM = 8
private const val AMBIENCE_RING_SPACING = 0.03f
private const val AMBIENCE_LOUDNESS_GAIN = 4f
private const val AMBIENCE_SILENCE = 0.02f

/** The feedback keeps this much of the channels the preset's colour lacks: trails turn toward that colour as they fade. */
private const val AMBIENCE_TINT_BASE = 0.8f
