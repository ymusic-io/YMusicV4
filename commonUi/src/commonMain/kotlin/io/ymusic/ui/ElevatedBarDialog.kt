package io.ymusic.ui

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusManager
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.zIndex

/**
 * The app's standard picker/confirm dialog chrome (first used by the content-region picker): a
 * full-bleed [body] on [DesignColors.Surface], with the title and the button bar sitting on
 * [DesignColors.SurfaceElevated] behind a divider and casting a shadow onto the content when it can
 * scroll under them — the ElevatedBarColumn idiom. The body is bounded to a scrollable region; pass the
 * scroll edges of whatever scrollable it hosts ([androidx.compose.foundation.lazy.LazyListState] or a
 * [androidx.compose.foundation.ScrollState]) as [canScrollBackward]/[canScrollForward] so the shadows
 * follow it. [buttons] fills the bottom bar (right-aligned). [maxWidth] widens it past the 560dp
 * picker width for a dialog with more to lay out (the download options). [titleAction] sits at the
 * title bar's end (the equalizer's preset menu). [dismissOnClickOutside] false keeps it open on a
 * stray tap outside (a dialog holding a draft). [keyboardNav] lets Up/Down walk the focus stops that
 * don't use those keys themselves.
 */
@Composable
fun ElevatedBarDialog(
    title: String,
    onDismiss: () -> Unit,
    canScrollBackward: Boolean,
    canScrollForward: Boolean,
    buttons: @Composable RowScope.() -> Unit,
    maxWidth: Dp = 560.dp,
    titleAction: (@Composable () -> Unit)? = null,
    dismissOnClickOutside: Boolean = true,
    keyboardNav: Boolean = false,
    body: @Composable () -> Unit,
) {
    // The title/button bars sit a step above the body. On dark, the full SurfaceElevated lift (0x12 →
    // 0x1F) reads too strongly against the near-black body, so use the gentler SurfaceDim step there
    // (the divider + scroll shadow still delineate the bars); light keeps the usual elevated grey.
    val barColor = if (DesignColors.isDark) DesignColors.SurfaceDim else DesignColors.SurfaceElevated
    val wide = maxWidth > 560.dp
    // Dialog, not BasicAlertDialog: that one clamps its content to 560dp whatever the properties.
    val properties = if (wide) {
        wideDialogProperties(dismissOnClickOutside)
    } else {
        DialogProperties(usePlatformDefaultWidth = true, dismissOnClickOutside = dismissOnClickOutside)
    }
    Dialog(onDismissRequest = onDismiss, properties = properties) {
        DialogVolumeKeys()
        // Measured inside the Dialog: its constraints are the window. Outside, a caller in a scrolling
        // column has no height bound at all.
        BoxWithConstraints(if (wide) Modifier.safeDrawingPadding() else Modifier) {
            val windowHeight = this.maxHeight
            val bodyMax = if (windowHeight.value.isFinite() && windowHeight > 0.dp) {
                (windowHeight * 0.85f - 112.dp).coerceAtLeast(240.dp)
            } else {
                420.dp
            }
            // Read inside the Dialog: it has its own focus owner.
            val focusManager = LocalFocusManager.current
            // The title takes focus on open so a screen reader announces the dialog by name. It draws no
            // focus highlight, so once focus moves on it leaves the Tab order rather than become an
            // invisible stop.
            val titleFocus = remember { FocusRequester() }
            var titleHadFocus by remember { mutableStateOf(false) }
            var titleFocusable by remember { mutableStateOf(true) }
            LaunchedEffect(Unit) { titleFocus.requestFocus() }
            Surface(
                shape = RoundedCornerShape(4.dp),
                color = DesignColors.Surface,
                modifier = Modifier
                    .then(if (wide) Modifier.padding(horizontal = 24.dp) else Modifier)
                    .widthIn(min = 280.dp, max = maxWidth)
                    .then(if (keyboardNav) Modifier.onKeyEvent { arrowMovesFocus(it, focusManager) } else Modifier),
            ) {
                Column {
                    val topShadow by animateDpAsState(if (canScrollBackward) 6.dp else 0.dp)
                    Column(Modifier.fillMaxWidth().zIndex(1f).shadow(topShadow).background(barColor)) {
                        Row(
                            Modifier.fillMaxWidth().padding(start = 24.dp, end = if (titleAction != null) 16.dp else 24.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                title,
                                style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.Bold, color = DesignColors.Ink),
                                modifier = Modifier
                                    .weight(1f)
                                    .semantics { heading() }
                                    .focusRequester(titleFocus)
                                    .onFocusChanged {
                                        if (it.isFocused) titleHadFocus = true else if (titleHadFocus) titleFocusable = false
                                    }
                                    .focusProperties { canFocus = titleFocusable }
                                    .focusable()
                                    .padding(vertical = 16.dp),
                            )
                            titleAction?.invoke()
                        }
                        HorizontalDivider(color = DesignColors.Divider)
                    }
                    Box(Modifier.weight(1f, fill = false).heightIn(max = bodyMax)) { body() }
                    val bottomShadow by animateDpAsState(if (canScrollForward) 6.dp else 0.dp)
                    Column(Modifier.fillMaxWidth().zIndex(1f).shadow(bottomShadow).background(barColor)) {
                        HorizontalDivider(color = DesignColors.Divider)
                        Row(
                            Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 2.dp),
                            horizontalArrangement = Arrangement.End,
                            verticalAlignment = Alignment.CenterVertically,
                            content = buttons,
                        )
                    }
                }
            }
        }
    }
}

private fun arrowMovesFocus(event: KeyEvent, focusManager: FocusManager): Boolean {
    if (event.type != KeyEventType.KeyDown || event.hasCommandModifier) return false
    return when (event.key) {
        Key.DirectionDown -> focusManager.moveFocus(FocusDirection.Next)
        Key.DirectionUp -> focusManager.moveFocus(FocusDirection.Previous)
        else -> false
    }
}

/** A dialog's secondary action (Cancel, Not now, Later, Reset): secondary ink, so only the primary action carries the accent. */
@Composable
fun DialogSecondaryButton(text: String, enabled: Boolean = true, onClick: () -> Unit) {
    TextButton(
        onClick = onClick,
        enabled = enabled,
        colors = ButtonDefaults.textButtonColors(contentColor = DesignColors.InkSecondary),
    ) { Text(text) }
}

/**
 * A leave dialog's three buttons on one line: the first at the start, the other two at the end, their labels stepping down
 * together in a narrow dialog ([sharedWidths]). Where even the smallest don't fit, the last goes on a line of its own.
 */
@Composable
internal fun LeaveButtons(modifier: Modifier, content: @Composable () -> Unit) {
    Layout(content, modifier) { measurables, constraints ->
        val room = constraints.maxWidth
        val wants = IntArray(measurables.size) { measurables[it].maxIntrinsicWidth(Constraints.Infinity) }
        val least = IntArray(measurables.size) { measurables[it].minIntrinsicWidth(Constraints.Infinity) }
        val oneLine = least.sum() <= room
        val widths = if (oneLine) {
            sharedWidths(room, wants, least)
        } else {
            sharedWidths(room, wants.copyOf(2), least.copyOf(2)) + minOf(wants[2], room)
        }
        val (first, second, last) = measurables.mapIndexed { index, measurable -> measurable.measure(Constraints.fixedWidth(widths[index])) }
        val top = maxOf(first.height, second.height, if (oneLine) last.height else 0)
        layout(room, if (oneLine) top else top + last.height) {
            first.placeRelative(0, (top - first.height) / 2)
            if (oneLine) {
                second.placeRelative(room - last.width - second.width, (top - second.height) / 2)
                last.placeRelative(room - last.width, (top - last.height) / 2)
            } else {
                second.placeRelative(room - second.width, (top - second.height) / 2)
                last.placeRelative(room - last.width, top)
            }
        }
    }
}

/** A text button of [LeaveButtons]: as wide as its label and padding, the label stepping down with the others'. */
@Composable
internal fun LeaveAction(text: String, ink: Color, enabled: Boolean, alignment: Alignment, busy: Boolean = false, onClick: () -> Unit) {
    Box(
        Modifier.padding(vertical = DesignSpacing.Space4).height(CreatorMetrics.DialogButtonHeight).focusClip(RoundedCornerShape(50))
            .clickable(enabled = enabled && !busy, role = Role.Button, onClick = onClick).padding(horizontal = DesignSpacing.Space8 + DesignSpacing.Space4),
        contentAlignment = alignment,
    ) {
        ButtonLabel(
            text,
            MaterialTheme.typography.labelLarge.copy(color = if (enabled || busy) ink else DesignColors.InkFaint),
            Modifier.alpha(if (busy) 0f else 1f),
        )
        if (busy) CircularProgressIndicator(Modifier.size(CreatorMetrics.RoundIcon), color = ink, strokeWidth = 2.dp)
    }
}

/**
 * Properties for a dialog wider than the platform default. Android must not fit the decor to system
 * windows: that path caps the window height with screen-coordinate insets on API < 30, which collapses
 * a dialog of a freeform window placed low on the screen (Samsung DeX) to a sliver.
 */
internal expect fun wideDialogProperties(dismissOnClickOutside: Boolean): DialogProperties
