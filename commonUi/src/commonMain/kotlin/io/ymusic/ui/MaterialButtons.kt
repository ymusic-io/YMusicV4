package io.ymusic.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LocalMinimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import androidx.compose.material3.Button as MaterialButton
import androidx.compose.material3.DropdownMenuItem as MaterialDropdownMenuItem
import androidx.compose.material3.IconButton as MaterialIconButton
import androidx.compose.material3.OutlinedButton as MaterialOutlinedButton
import androidx.compose.material3.TextButton as MaterialTextButton

/*
 * Material's buttons and menu item under their own names, for the app to use in their place (never import Material's):
 * a Material control runs its own ripple, which LocalIndication never reaches, so a TV's focus ring is added here.
 */

/** Material's filled button, with a focus ring along its [shape]: the ripple's focus tint does not show on the fill. */
@Composable
fun Button(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shape: Shape = ButtonDefaults.shape,
    colors: ButtonColors = ButtonDefaults.buttonColors(),
    contentPadding: PaddingValues = ButtonDefaults.ContentPadding,
    content: @Composable RowScope.() -> Unit,
) = FocusRinged(shape, modifier, keyboardRing = true) { ringed ->
    MaterialButton(onClick, ringed, enabled, shape, colors, contentPadding = contentPadding, content = content)
}

@Composable
fun OutlinedButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    shape: Shape = ButtonDefaults.outlinedShape,
    colors: ButtonColors = ButtonDefaults.outlinedButtonColors(),
    border: BorderStroke? = ButtonDefaults.outlinedButtonBorder(enabled),
    contentPadding: PaddingValues = ButtonDefaults.ContentPadding,
    content: @Composable RowScope.() -> Unit,
) = FocusRinged(shape, modifier) { ringed ->
    MaterialOutlinedButton(onClick, ringed, enabled, shape, colors, border = border, contentPadding = contentPadding, content = content)
}

@Composable
fun TextButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    colors: ButtonColors = ButtonDefaults.textButtonColors(),
    content: @Composable RowScope.() -> Unit,
) = FocusRinged(ButtonDefaults.textShape, modifier) { ringed ->
    MaterialTextButton(onClick, ringed, enabled, colors = colors, content = content)
}

@Composable
fun IconButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable () -> Unit,
) = FocusRinged(CircleShape, modifier) { ringed ->
    MaterialIconButton(onClick, ringed, enabled, content = content)
}

@Composable
fun DropdownMenuItem(
    text: @Composable () -> Unit,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    leadingIcon: @Composable (() -> Unit)? = null,
    trailingIcon: @Composable (() -> Unit)? = null,
    enabled: Boolean = true,
) = MaterialDropdownMenuItem(text, onClick, modifier.tvFocusRing(TvFocusDefaultShape), leadingIcon, trailingIcon, enabled)

/**
 * [button] with a TV's focus ring along [shape], on the button's own box: Material pads a small button to the
 * touch size inside its modifier, so that padding moves out, before the ring. [keyboardRing] is [focusRing] off a TV.
 */
@Composable
private fun FocusRinged(shape: Shape, modifier: Modifier, keyboardRing: Boolean = false, button: @Composable (Modifier) -> Unit) {
    if (LocalIndication.current !is TvFocusIndication) {
        button(if (keyboardRing) modifier.focusRing(shape) else modifier)
    } else {
        CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides 0.dp) {
            button(modifier.touchSizePadded().tvFocusRing(shape))
        }
    }
}

/** Material's `minimumInteractiveComponentSize`, which reads the local this file zeroes. */
private fun Modifier.touchSizePadded(): Modifier = layout { measurable, constraints ->
    val placeable = measurable.measure(constraints)
    val width = maxOf(placeable.width, DesignSpacing.Space48.roundToPx())
    val height = maxOf(placeable.height, DesignSpacing.Space48.roundToPx())
    layout(width, height) { placeable.place(((width - placeable.width) / 2f).roundToInt(), ((height - placeable.height) / 2f).roundToInt()) }
}
