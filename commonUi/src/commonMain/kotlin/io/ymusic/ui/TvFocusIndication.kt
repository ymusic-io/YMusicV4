package io.ymusic.ui

import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.interaction.FocusInteraction
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DelegatingNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.invalidateDraw
import kotlinx.coroutines.launch
import kotlin.math.abs

/**
 * A TV's focus, seen from across the room: [ripple] as everywhere else, plus a two-tone ring around the
 * focused control — [ring] outside, [halo] inside it, so it reads on pages and over video alike.
 */
internal class TvFocusIndication(
    private val ripple: IndicationNodeFactory,
    private val ring: Color,
    private val halo: Color,
) : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode =
        TvFocusNode(ripple.create(interactionSource), interactionSource, ring, halo)

    override fun equals(other: Any?): Boolean =
        other is TvFocusIndication && other.ripple == ripple && other.ring == ring && other.halo == halo

    override fun hashCode(): Int = (ripple.hashCode() * 31 + ring.hashCode()) * 31 + halo.hashCode()
}

private class TvFocusNode(
    rippleNode: DelegatableNode,
    private val interactionSource: InteractionSource,
    private val ring: Color,
    private val halo: Color,
) : DelegatingNode(), DrawModifierNode {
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
        val ringWidth = TvFocusRingWidth.toPx()
        val haloWidth = TvFocusHaloWidth.toPx()
        // A square control is an icon button, clipped to a circle: its ring is round too.
        val corner = if (abs(size.width - size.height) < 1f) size.minDimension / 2 else TvFocusRingCorner.toPx()
        drawRoundRect(
            ring,
            topLeft = Offset(ringWidth / 2, ringWidth / 2),
            size = Size(size.width - ringWidth, size.height - ringWidth),
            cornerRadius = CornerRadius(corner - ringWidth / 2),
            style = Stroke(ringWidth),
        )
        val inset = ringWidth + haloWidth / 2
        drawRoundRect(
            halo,
            topLeft = Offset(inset, inset),
            size = Size(size.width - inset * 2, size.height - inset * 2),
            cornerRadius = CornerRadius((corner - inset).coerceAtLeast(0f)),
            style = Stroke(haloWidth),
        )
    }
}

private val TvFocusRingWidth = DesignSpacing.Space2 + DesignSpacing.Space2 / 2
private val TvFocusHaloWidth = DesignSpacing.Space2 / 2
private val TvFocusRingCorner = DesignSpacing.Space8
