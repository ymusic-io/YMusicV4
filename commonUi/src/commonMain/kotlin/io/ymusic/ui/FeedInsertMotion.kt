package io.ymusic.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.GlobalPositionAwareModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.round
import androidx.compose.ui.unit.toOffset
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * How a feed that takes [FeedInsert]s makes room for one that comes to results already on screen. Its entries carry
 * the modifiers that move them only while [armed], so that nothing else the feed does (a new page, a section opening,
 * a resize, a scroll) moves them. [shown] are the inserts to lay out: late ones are held back one frame, the one that
 * arms the entries where they stand, and come in the next ([landing]). A list's rows slide in the lazy list's own way;
 * a [grid]'s card pushed on changes rows, which the lazy list does not follow, so its cards and the items around its
 * rows glide from where they stood ([places]).
 */
@Stable
internal class InsertMotion(
    val shown: Map<String, FeedInsert>,
    val armed: Boolean,
    val landing: Boolean,
    val grid: Boolean,
    val places: GlidePlaces,
)

private class LaidOut(val load: Int, val inserts: Map<String, FeedInsert>, val keys: Set<String>)

private enum class InsertPhase { Still, Landing, Settling }

/** Null for a feed that takes no inserts. Those a [load]'s results come with, and a new load's, never land. */
@Composable
internal fun rememberInsertMotion(load: Int, inserts: Map<String, FeedInsert>?, grid: Boolean): InsertMotion? {
    if (inserts == null) return null
    val keys = remember(inserts) { inserts.values.mapTo(HashSet()) { it.key } }
    var laidOut by remember { mutableStateOf(LaidOut(load, inserts, keys)) }
    var phase by remember { mutableStateOf(InsertPhase.Still) }
    val late = laidOut.load == load && laidOut.keys != keys
    val current by rememberUpdatedState(inserts)
    LaunchedEffect(load, keys) {
        if (!late) {
            if (laidOut.load != load) laidOut = LaidOut(load, current, keys)
            phase = InsertPhase.Still
            return@LaunchedEffect
        }
        withFrameNanos {}
        laidOut = LaidOut(load, current, keys)
        phase = InsertPhase.Landing
        withFrameNanos {}
        phase = InsertPhase.Settling
        delay(INSERT_SETTLE_MS)
        phase = InsertPhase.Still
    }
    val places = remember { GlidePlaces() }
    val landing = !late && phase == InsertPhase.Landing
    places.keepsGone = landing
    val shown = if (late) laidOut.inserts else inserts
    val armed = late || phase != InsertPhase.Still
    return remember(shown, armed, landing, grid, places) { InsertMotion(shown, armed, landing, grid, places) }
}

private const val INSERT_SLIDE_MS = 280
private const val INSERT_FADE_MS = 200

/** The fade starts once the entries in the insert's place have mostly moved off. */
private const val INSERT_FADE_DELAY_MS = 120
private const val INSERT_SETTLE_MS = INSERT_FADE_DELAY_MS + INSERT_FADE_MS + 80L
private val InsertSlide: FiniteAnimationSpec<IntOffset> = tween(INSERT_SLIDE_MS, easing = FastOutSlowInEasing)
private val InsertGlide: FiniteAnimationSpec<Offset> = tween(INSERT_SLIDE_MS, easing = FastOutSlowInEasing)
private val InsertFadeIn: FiniteAnimationSpec<Float> = tween(INSERT_FADE_MS, delayMillis = INSERT_FADE_DELAY_MS, easing = LinearOutSlowInEasing)

/**
 * On the lazy item keyed [key] of a feed that takes inserts ([motion], null otherwise): it moves to its place when an
 * insert changes it, and one that is [inserted] fades in when it lands late.
 */
internal fun LazyItemScope.movesForInserts(motion: InsertMotion?, key: String, inserted: Boolean = false): Modifier = when {
    motion == null || !motion.armed -> Modifier
    motion.grid -> Modifier.glidesToPlace(motion, key)
    else -> Modifier.animateItem(fadeInSpec = if (inserted && motion.landing) InsertFadeIn else null, placementSpec = InsertSlide, fadeOutSpec = null)
}

/** On a grid's card keyed [key]: it glides to its cell when an insert changes it. */
internal fun Modifier.glidesForInserts(motion: InsertMotion?, key: String): Modifier =
    if (motion == null || !motion.armed) this else glidesToPlace(motion, key)

/** A grid's card composed in the landing frame fades in. */
@Composable
internal fun Modifier.fadesInOnLanding(motion: InsertMotion?): Modifier {
    if (motion == null) return this
    val alpha = remember { Animatable(if (motion.landing) 0f else 1f) }
    LaunchedEffect(alpha) { alpha.animateTo(1f, InsertFadeIn) }
    return graphicsLayer { this.alpha = alpha.value }
}

/** Where a grid feed's cards and items stand in the root, by key, each kept by the node that reported it. */
internal class GlidePlaces {
    private class Place(var owner: Any?, val at: IntOffset)

    private val standing = HashMap<String, Place>()

    /**
     * Set for the landing frame, in composition: the place of an element that goes stays for the one taking its key,
     * which the lazy list may compose after the old one is gone.
     */
    var keepsGone = false
        set(value) {
            if (field && !value) standing.values.removeAll { it.owner == null }
            field = value
        }

    fun of(key: String): IntOffset? = standing[key]?.at

    fun stand(key: String, owner: Any, at: IntOffset) {
        standing[key] = Place(owner, at)
    }

    fun leave(key: String, owner: Any) {
        val place = standing[key]?.takeIf { it.owner === owner } ?: return
        if (keepsGone) place.owner = null else standing.remove(key)
    }
}

/**
 * In [InsertMotion.landing]'s frame, glides to its place from where the element keyed [key] stood: this one before the
 * frame, or the one it replaces (a card composed anew in another row).
 */
private fun Modifier.glidesToPlace(motion: InsertMotion, key: String): Modifier = this then GlideElement(motion.places, key, motion.landing)

private data class GlideElement(val places: GlidePlaces, val key: String, val landing: Boolean) : ModifierNodeElement<GlideNode>() {
    override fun create() = GlideNode(places, key, landing)

    override fun update(node: GlideNode) = node.update(places, key, landing)
}

/** The shift is drawn, never laid out, so the place it reports is the one it glides to. */
private class GlideNode(private var places: GlidePlaces, private var key: String, private var landing: Boolean) :
    Modifier.Node(),
    GlobalPositionAwareModifierNode,
    DrawModifierNode {
    private var stood: IntOffset? = null
    private var shift = Offset.Zero
    private var gliding: Job? = null

    override fun onAttach() {
        stood = places.of(key)
    }

    override fun onDetach() {
        places.leave(key, this)
        gliding = null
        shift = Offset.Zero
    }

    fun update(places: GlidePlaces, key: String, landing: Boolean) {
        if (places !== this.places || key != this.key) {
            this.places.leave(this.key, this)
            this.places = places
            this.key = key
            stood = places.of(key)
        }
        this.landing = landing
    }

    override fun onGloballyPositioned(coordinates: LayoutCoordinates) {
        val now = coordinates.positionInRoot().round()
        val before = stood
        stood = now
        places.stand(key, this, now)
        if (landing && before != null && before != now) glideFrom(before - now)
    }

    private fun glideFrom(delta: IntOffset) {
        shift += delta.toOffset()
        invalidateDraw()
        gliding?.cancel()
        gliding = coroutineScope.launch {
            animate(Offset.VectorConverter, shift, Offset.Zero, animationSpec = InsertGlide) { value, _ ->
                shift = value
                invalidateDraw()
            }
        }
    }

    override fun ContentDrawScope.draw() {
        if (shift == Offset.Zero) {
            drawContent()
        } else {
            translate(shift.x, shift.y) { this@draw.drawContent() }
        }
    }
}
