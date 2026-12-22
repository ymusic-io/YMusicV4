package io.ymusic.ui

import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.interaction.FocusInteraction
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusEventModifierNode
import androidx.compose.ui.focus.FocusState
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.isSimple
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DelegatingNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.TraversableNode
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.node.requireLayoutCoordinates
import androidx.compose.ui.node.traverseAncestors
import androidx.compose.ui.platform.InspectorInfo
import kotlinx.coroutines.launch
import kotlin.math.abs

/**
 * A TV's focus, seen from across the room: [ripple] as everywhere else, plus a two-tone ring around the
 * focused control — [ring] outside, [halo] inside it, so it reads on pages and over video alike. The ring
 * follows the shape the control declares with [focusShape].
 */
internal class TvFocusIndication(
    private val ripple: IndicationNodeFactory,
    val ring: Color,
    val halo: Color,
) : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode =
        TvFocusNode(ripple.create(interactionSource), interactionSource, ring, halo)

    override fun equals(other: Any?): Boolean =
        other is TvFocusIndication && other.ripple == ripple && other.ring == ring && other.halo == halo

    override fun hashCode(): Int = (ripple.hashCode() * 31 + ring.hashCode()) * 31 + halo.hashCode()
}

/**
 * [shape] is the outline of the focusable control on this box: a TV draws its focus ring along it. Without
 * one the ring is a rounded rectangle, a circle on a square control.
 */
internal fun Modifier.focusShape(shape: Shape): Modifier = this then FocusShapeElement(shape)

/** [clip] for a focusable control: clipped to [shape], and its focus ring follows it ([focusShape]). */
internal fun Modifier.focusClip(shape: Shape): Modifier = clip(shape).focusShape(shape)

/**
 * A TV's focus ring along [shape] while the next focusable holds focus, for a control that runs its own
 * indication: [LocalIndication] never reaches it. Nothing off a TV.
 */
@Composable
internal fun Modifier.tvFocusRing(shape: Shape): Modifier {
    val tv = LocalIndication.current as? TvFocusIndication ?: return this
    return this then TvFocusRingElement(shape, tv.ring, tv.halo)
}

private data class FocusShapeElement(val shape: Shape) : ModifierNodeElement<FocusShapeNode>() {
    override fun create() = FocusShapeNode(shape)

    override fun update(node: FocusShapeNode) {
        node.shape = shape
    }

    override fun InspectorInfo.inspectableProperties() {
        name = "focusShape"
        properties["shape"] = shape
    }
}

private open class FocusShapeNode(var shape: Shape) :
    Modifier.Node(),
    TraversableNode {
    override val traverseKey: Any get() = FocusShapeKey

    /** Whether this node draws the ring of the focusable on its box itself. */
    open val drawsRing: Boolean get() = false
}

private object FocusShapeKey

private data class TvFocusRingElement(val shape: Shape, val ring: Color, val halo: Color) : ModifierNodeElement<TvFocusRingNode>() {
    override fun create() = TvFocusRingNode(shape, ring, halo)

    override fun update(node: TvFocusRingNode) {
        val changed = node.shape != shape || node.ring != ring || node.halo != halo
        node.shape = shape
        node.ring = ring
        node.halo = halo
        if (changed) node.invalidateDraw()
    }

    override fun InspectorInfo.inspectableProperties() {
        name = "tvFocusRing"
        properties["shape"] = shape
    }
}

private class TvFocusRingNode(shape: Shape, var ring: Color, var halo: Color) :
    FocusShapeNode(shape),
    FocusEventModifierNode,
    DrawModifierNode {
    private var focused = false

    override val drawsRing: Boolean get() = true

    override fun onFocusEvent(focusState: FocusState) {
        if (focusState.isFocused == focused) return
        focused = focusState.isFocused
        invalidateDraw()
    }

    override fun ContentDrawScope.draw() {
        drawContent()
        if (focused) drawTvFocusRing(shape, ring, halo)
    }
}

private class TvFocusNode(
    rippleNode: DelegatableNode,
    private val interactionSource: InteractionSource,
    private val ring: Color,
    private val halo: Color,
) : DelegatingNode(),
    DrawModifierNode {
    private var focused = false

    init {
        delegate(rippleNode)
    }

    override fun onAttach() {
        coroutineScope.launch {
            var focusCount = 0
            interactionSource.interactions.collect { interaction ->
                when (interaction) {
                    is FocusInteraction.Focus -> focusCount++
                    is FocusInteraction.Unfocus -> focusCount--
                }
                val now = focusCount > 0
                if (now != focused) {
                    focused = now
                    invalidateDraw()
                }
            }
        }
    }

    override fun ContentDrawScope.draw() {
        drawContent()
        if (!focused) return
        var declared: FocusShapeNode? = null
        var ringDrawn = false
        traverseAncestors(FocusShapeKey) { node ->
            if (node !is FocusShapeNode || !node.isOnBoxOf(this@TvFocusNode)) return@traverseAncestors false
            if (declared == null) declared = node
            ringDrawn = node.drawsRing
            !ringDrawn
        }
        if (ringDrawn) return
        val shape = declared?.shape ?: if (abs(size.width - size.height) < 1f) CircleShape else TvFocusDefaultShape
        drawTvFocusRing(shape, ring, halo)
    }
}

/** A shape declared on an ancestor layout is the ancestor's: only one on the very box [node] draws on counts. */
private fun FocusShapeNode.isOnBoxOf(node: DelegatableNode): Boolean {
    val own = requireLayoutCoordinates()
    val other = node.requireLayoutCoordinates()
    if (!own.isAttached || !other.isAttached) return false
    if (abs(own.size.width - other.size.width) > 1 || abs(own.size.height - other.size.height) > 1) return false
    val offset = other.localPositionOf(own, Offset.Zero)
    return abs(offset.x) <= 1f && abs(offset.y) <= 1f
}

/** [ring] along the inside of [shape]'s outline, [halo] inside the ring: neither is cut by a clip to [shape]. */
private fun DrawScope.drawTvFocusRing(shape: Shape, ring: Color, halo: Color) {
    val ringWidth = TvFocusRingWidth.toPx()
    val haloWidth = TvFocusHaloWidth.toPx()
    when (val outline = shape.createOutline(size, layoutDirection, this)) {
        is Outline.Rectangle -> {
            strokeInside(RoundRect(outline.rect), ring, ringWidth / 2, ringWidth)
            strokeInside(RoundRect(outline.rect), halo, ringWidth + haloWidth / 2, haloWidth)
        }
        is Outline.Rounded -> {
            strokeInside(outline.roundRect, ring, ringWidth / 2, ringWidth)
            strokeInside(outline.roundRect, halo, ringWidth + haloWidth / 2, haloWidth)
        }
        is Outline.Generic -> clipPath(outline.path) {
            drawPath(outline.path, halo, style = Stroke((ringWidth + haloWidth) * 2))
            drawPath(outline.path, ring, style = Stroke(ringWidth * 2))
        }
    }
}

private fun DrawScope.strokeInside(outline: RoundRect, color: Color, inset: Float, width: Float) {
    if (outline.width <= inset * 2 || outline.height <= inset * 2) return
    val inner = RoundRect(
        left = outline.left + inset,
        top = outline.top + inset,
        right = outline.right - inset,
        bottom = outline.bottom - inset,
        topLeftCornerRadius = outline.topLeftCornerRadius.shrunkBy(inset),
        topRightCornerRadius = outline.topRightCornerRadius.shrunkBy(inset),
        bottomRightCornerRadius = outline.bottomRightCornerRadius.shrunkBy(inset),
        bottomLeftCornerRadius = outline.bottomLeftCornerRadius.shrunkBy(inset),
    )
    if (inner.isSimple) {
        drawRoundRect(color, Offset(inner.left, inner.top), Size(inner.width, inner.height), inner.topLeftCornerRadius, Stroke(width))
    } else {
        drawPath(Path().apply { addRoundRect(inner) }, color, style = Stroke(width))
    }
}

private fun CornerRadius.shrunkBy(inset: Float) = CornerRadius((x - inset).coerceAtLeast(0f), (y - inset).coerceAtLeast(0f))

private val TvFocusRingWidth = DesignSpacing.Space2 + DesignSpacing.Space2 / 2
private val TvFocusHaloWidth = DesignSpacing.Space2 / 2
internal val TvFocusDefaultShape = RoundedCornerShape(DesignSpacing.Space8)
