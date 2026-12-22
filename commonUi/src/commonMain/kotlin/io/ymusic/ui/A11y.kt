package io.ymusic.ui

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.SemanticsModifierNode
import androidx.compose.ui.platform.InspectorInfo
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.SemanticsPropertyReceiver
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.AnnotatedString
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.a11y_duration_hours
import io.ymusic.ui.resources.a11y_duration_minutes
import io.ymusic.ui.resources.a11y_duration_seconds
import org.jetbrains.compose.resources.pluralStringResource
import kotlin.math.roundToInt

/** A length in words, "1 hour 5 minutes 3 seconds": a clock like "1:05:03" reads digit by digit. */
@Composable
internal fun spokenDuration(ms: Long): String {
    val total = (ms / 1000).coerceAtLeast(0)
    val h = (total / 3600).toInt()
    val m = (total % 3600 / 60).toInt()
    val s = (total % 60).toInt()
    return listOfNotNull(
        if (h > 0) pluralStringResource(Res.plurals.a11y_duration_hours, h, h) else null,
        if (m > 0) pluralStringResource(Res.plurals.a11y_duration_minutes, m, m) else null,
        if (s > 0 || total == 0L) pluralStringResource(Res.plurals.a11y_duration_seconds, s, s) else null,
    ).joinToString(" ")
}

/** [clock] ("3:45", "1:02:03") in words; null when it is no clock. */
@Composable
internal fun spokenClock(clock: String): String? = clockMillis(clock)?.let { spokenDuration(it) }

internal fun clockMillis(clock: String): Long? {
    val parts = clock.trim().split(':')
    if (parts.size !in 2..3 || parts.any { part -> part.isEmpty() || part.length > 4 || part.any { it !in '0'..'9' } }) return null
    return parts.fold(0L) { total, part -> total * 60 + part.toLong() } * 1000
}

/** The length of an item that carries both: [ms] when known, else its [clock] badge in words. */
@Composable
internal fun spokenLength(ms: Long?, clock: String?): String? =
    ms?.takeIf { it > 0 }?.let { spokenDuration(it) } ?: clock?.let { spokenClock(it) }

/** [a11ySlider] for TalkBack and VoiceOver: [value] is the spoken state, and their adjust gestures
 *  arrive as setProgress. The range moves in whole percents so a playing track doesn't churn it. */
internal fun Modifier.rangeSliderSemantics(
    label: String?,
    value: String,
    fraction: Float,
    enabled: Boolean,
    onSet: (Float) -> Unit,
): Modifier = semantics {
    if (label != null) contentDescription = label
    stateDescription = value
    progressBarRangeInfo = ProgressBarRangeInfo((fraction.coerceIn(0f, 1f) * 100).roundToInt() / 100f, 0f..1f)
    if (enabled) {
        setProgress { target ->
            onSet(target.coerceIn(0f, 1f))
            true
        }
    } else {
        disabled()
    }
}

/**
 * [a11ySlider] that keyboard users can also reach and move: focusable, and the arrow keys along its
 * axis step [fraction] by [step] (up / toward the end raises); the other two arrows stay with focus
 * navigation, so Left/Right walk an equalizer's faders.
 */
internal fun Modifier.adjustable(
    label: String?,
    value: String,
    fraction: Float,
    step: Float,
    enabled: Boolean,
    interactionSource: MutableInteractionSource,
    vertical: Boolean = false,
    rtl: Boolean = false,
    onSet: (Float) -> Unit,
): Modifier = a11ySlider(label, value, fraction, enabled, onSet)
    .onKeyEvent { event ->
        if (event.hasCommandModifier) return@onKeyEvent false
        val toward = when (event.key) {
            Key.DirectionUp -> if (vertical) 1f else return@onKeyEvent false
            Key.DirectionDown -> if (vertical) -1f else return@onKeyEvent false
            Key.DirectionRight -> if (vertical) return@onKeyEvent false else if (rtl) -1f else 1f
            Key.DirectionLeft -> if (vertical) return@onKeyEvent false else if (rtl) 1f else -1f
            else -> return@onKeyEvent false
        }
        if (!enabled || event.type != KeyEventType.KeyDown) return@onKeyEvent false
        onSet((fraction + toward * step).coerceIn(0f, 1f))
        true
    }
    .focusable(enabled, interactionSource)

/** A non-interactive node read as [spoken] instead of its visible text and children. */
internal fun Modifier.spokenAs(spoken: String): Modifier = this then LabelSemanticsElement(spoken, LabelSemantics.ClearedText)

/**
 * [label] for a clickable row that merges its children; those must be [a11ySilent]. Never
 * contentDescription here: Android moves a merging node's description onto a separate unclickable
 * node with the row's unclipped bounds, which TalkBack reads as plain text once the row is partly hidden.
 */
internal fun Modifier.a11yRowLabel(label: String): Modifier = textLabel(label)

/** [label] as the node's semantics text. */
internal fun Modifier.textLabel(label: String): Modifier = this then LabelSemanticsElement(label, LabelSemantics.Text)

/** [label] as the node's content description. */
internal fun Modifier.contentDescriptionLabel(label: String): Modifier =
    this then LabelSemanticsElement(label, LabelSemantics.ContentDescription)

private enum class LabelSemantics { Text, ContentDescription, ClearedText }

/** Equal for an equal label, unlike a `semantics {}` lambda: a composable handed the modifier can still skip. */
private data class LabelSemanticsElement(val label: String, val kind: LabelSemantics) : ModifierNodeElement<LabelSemanticsNode>() {
    override fun create() = LabelSemanticsNode(label, kind)

    override fun update(node: LabelSemanticsNode) {
        node.label = label
        node.kind = kind
    }

    override fun InspectorInfo.inspectableProperties() {
        name = if (kind == LabelSemantics.ClearedText) "clearAndSetSemantics" else "semantics"
        properties["label"] = label
    }
}

private class LabelSemanticsNode(var label: String, var kind: LabelSemantics) :
    Modifier.Node(),
    SemanticsModifierNode {
    override val shouldClearDescendantSemantics: Boolean get() = kind == LabelSemantics.ClearedText

    override fun SemanticsPropertyReceiver.applySemantics() {
        when (kind) {
            LabelSemantics.ContentDescription -> contentDescription = label
            LabelSemantics.Text, LabelSemantics.ClearedText -> text = AnnotatedString(label)
        }
    }
}

/** A node a screen reader skips: its text and children are already in an ancestor's label. */
internal fun Modifier.a11ySilent(): Modifier = clearAndSetSemantics {}

/**
 * A ring along [shape] while the next focusable (a clickable after this) holds focus: D-pad and keyboard users must
 * see it. White here, a TV's own ring there ([tvFocusRing]).
 */
@Composable
internal fun Modifier.focusRing(shape: Shape): Modifier {
    if (LocalIndication.current is TvFocusIndication) return tvFocusRing(shape)
    var focused by remember { mutableStateOf(false) }
    return onFocusChanged { focused = it.isFocused }
        .then(if (focused) Modifier.border(FocusRingWidth, DesignColors.InkStrong, shape) else Modifier)
}

/**
 * [focusRing] for an item a mouse click also focuses (desktop focuses on click): the ring shows for focus that
 * the keyboard or a remote moved or acted on, not after a pointer press, until the next key.
 */
@Composable
internal fun Modifier.keyboardFocusRing(shape: Shape): Modifier {
    if (LocalIndication.current is TvFocusIndication) return tvFocusRing(shape)
    var focused by remember { mutableStateOf(false) }
    var pressed by remember { mutableStateOf(false) }
    return pointerInput(Unit) {
        awaitPointerEventScope {
            while (true) {
                if (awaitPointerEvent(PointerEventPass.Initial).type == PointerEventType.Press) pressed = true
            }
        }
    }
        .onPreviewKeyEvent {
            pressed = false
            false
        }
        .onFocusChanged {
            focused = it.isFocused
            if (!it.isFocused) pressed = false
        }
        .then(if (focused && !pressed) Modifier.border(FocusRingWidth, DesignColors.InkStrong, shape) else Modifier)
}

private val FocusRingWidth = DesignSpacing.Space2 + DesignSpacing.Space2 / 2
