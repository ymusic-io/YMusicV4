package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.outlined.Block
import androidx.compose.material.icons.outlined.ConfirmationNumber
import androidx.compose.material.icons.outlined.MusicOff
import androidx.compose.material.icons.outlined.Public
import androidx.compose.material.icons.outlined.ReportProblem
import androidx.compose.material.icons.outlined.Schedule
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.IntrinsicMeasurable
import androidx.compose.ui.layout.IntrinsicMeasureScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LayoutModifier
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_clear
import io.ymusic.ui.resources.cd_close
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.ymix_blocked_in
import io.ymusic.ui.resources.ymix_choose_country
import io.ymusic.ui.resources.ymix_go_live
import io.ymusic.ui.resources.ymix_go_live_body
import io.ymusic.ui.resources.ymix_go_live_listed
import io.ymusic.ui.resources.ymix_go_live_stays
import io.ymusic.ui.resources.ymix_go_live_title
import io.ymusic.ui.resources.ymix_going_live_ticket
import io.ymusic.ui.resources.ymix_length_hours
import io.ymusic.ui.resources.ymix_length_minutes
import io.ymusic.ui.resources.ymix_not_music_skipped
import io.ymusic.ui.resources.ymix_search_countries
import io.ymusic.ui.resources.ymix_shop_you_have
import io.ymusic.ui.resources.ymix_unavailable_skipped
import io.ymusic.ymix.YmixStationVideo
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource

/** Sizes of the creator's screens' own parts (ST-create, ST-add, ST-mine, ST-host); spacing comes from [DesignSpacing]. */
internal object CreatorMetrics {
    val FieldHeight = 48.dp
    val FieldCorner = 12.dp
    val OutlinedPillHeight = 36.dp
    val PrimaryHeight = 52.dp
    val CompactPrimaryHeight = 44.dp
    val DialogButtonHeight = 40.dp
    val RowThumbWidth = 64.dp
    val AddThumbWidth = 72.dp
    val RoundButton = 36.dp
    val RoundIcon = 18.dp
    val FlagHeight = 20.dp
    val FlagIcon = 12.dp
    val LineIcon = 18.dp
    val LabelMinSize = 12.sp

    /** Off the spacing scale: a note's leading icon comes down this far to sit level with its first line's letters. */
    val NoteIconDrop = 1.dp

    /** The tablet editors' left card, and the tablet portrait footer's Go live. */
    const val LandscapeFormShare = 0.35f
    val PortraitPrimaryWidth = 280.dp
    val PortraitDraftWidth = 200.dp

    /** My stations on a tablet in landscape: the side column. */
    val MineSideWidth = 380.dp

    /** The tablets' Add videos dialog. */
    val AddDialogWidth = 680.dp
    val AddDialogHeight = 560.dp
    val TabHeight = 36.dp
    val TabCorner = 12.dp
    val CountryDialogHeight = 420.dp
}

/** "1 h 04 min" / "48 min". */
@Composable
internal fun lengthLabel(ms: Long): String {
    val minutes = (ms / 60_000).toInt()
    return if (minutes >= 60) {
        stringResource(Res.string.ymix_length_hours, minutes / 60, (minutes % 60).toString().padStart(2, '0'))
    } else {
        stringResource(Res.string.ymix_length_minutes, minutes)
    }
}

/** [text] with its first [bold] in bold: a title inside a translated sentence. */
@Composable
internal fun boldPart(text: String, bold: String): AnnotatedString = buildAnnotatedString {
    val at = text.indexOf(bold)
    if (at < 0 || bold.isEmpty()) {
        append(text)
        return@buildAnnotatedString
    }
    append(text.substring(0, at))
    pushStyle(SpanStyle(fontWeight = FontWeight.Bold, color = DesignColors.InkStrong))
    append(bold)
    pop()
    append(text.substring(at + bold.length))
}

/** A form label in capitals: "TITLE", "ON AIR". */
@Composable
internal fun CreatorLabel(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkMuted, letterSpacing = 0.6.sp),
        modifier = modifier.semantics { heading() },
    )
}

/** The accent's filled pill: Go live, Create station. [busy] spins over the label, the pill keeping its width. */
@Composable
internal fun AccentPill(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    enabled: Boolean = true,
    busy: Boolean = false,
    height: Dp = CreatorMetrics.PrimaryHeight,
) {
    val active = enabled && !busy
    Row(
        modifier.height(height).focusClip(RoundedCornerShape(50)).background(if (enabled) YmixAccent else YmixAccent.copy(alpha = 0.35f))
            .clickable(enabled = active, role = Role.Button, onClick = onClick).padding(horizontal = DesignSpacing.Space16 + DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        val ink = if (enabled) OnYmixAccent else OnYmixAccent.copy(alpha = 0.55f)
        Box(contentAlignment = Alignment.Center) {
            Row(
                Modifier.alpha(if (busy) 0f else 1f),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
            ) {
                icon?.let { Icon(it, null, Modifier.size(CreatorMetrics.LineIcon + DesignSpacing.Space2), tint = ink) }
                ButtonLabel(text, TextStyle(fontSize = 15.sp, fontWeight = FontWeight.ExtraBold, color = ink))
            }
            if (busy) CircularProgressIndicator(Modifier.size(CreatorMetrics.RoundIcon), color = ink, strokeWidth = 2.dp)
        }
    }
}

/** An outlined pill: Add videos, Shuffle, Edit, Go live on a row; [busy] spins in place of the icon and takes no taps. */
@Composable
internal fun OutlinedPill(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, icon: ImageVector? = null, enabled: Boolean = true, busy: Boolean = false) {
    val shape = RoundedCornerShape(50)
    Row(
        modifier.height(CreatorMetrics.OutlinedPillHeight).focusClip(shape).border(1.dp, DesignColors.Outline, shape)
            .clickable(enabled = enabled && !busy, role = Role.Button, onClick = onClick).padding(horizontal = DesignSpacing.Space16 - DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 - DesignSpacing.Space2, Alignment.CenterHorizontally),
    ) {
        val ink = if (enabled) DesignColors.InkStrong else DesignColors.InkFaint
        if (busy) {
            CircularProgressIndicator(Modifier.size(CreatorMetrics.LineIcon - DesignSpacing.Space2), color = YmixAccent, strokeWidth = 2.dp)
        } else {
            icon?.let { Icon(it, null, Modifier.size(CreatorMetrics.LineIcon - DesignSpacing.Space2), tint = ink) }
        }
        ButtonLabel(text, TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = ink))
    }
}

/**
 * A button's label on one line. With less room than it needs it steps down as far as [CreatorMetrics.LabelMinSize],
 * and ends in an ellipsis only below that. Its least width is its width at that size, which is how a row of buttons
 * tells whether its labels fit before any is cut.
 */
@Composable
internal fun ButtonLabel(text: String, style: TextStyle, modifier: Modifier = Modifier) {
    val measurer = rememberTextMeasurer()
    val least = remember(text, style, measurer) {
        measurer.measure(text, style.copy(fontSize = CreatorMetrics.LabelMinSize), softWrap = false, maxLines = 1).size.width
    }
    Text(
        text,
        modifier.then(LeastWidth(least)),
        style = style,
        maxLines = 1,
        softWrap = false,
        overflow = TextOverflow.Ellipsis,
        autoSize = TextAutoSize.StepBased(minFontSize = CreatorMetrics.LabelMinSize, maxFontSize = style.fontSize),
    )
}

private data class LeastWidth(val width: Int) : LayoutModifier {
    override fun MeasureScope.measure(measurable: Measurable, constraints: Constraints): MeasureResult {
        val placeable = measurable.measure(constraints)
        return layout(placeable.width, placeable.height) { placeable.place(0, 0) }
    }

    override fun IntrinsicMeasureScope.minIntrinsicWidth(measurable: IntrinsicMeasurable, height: Int): Int = width
}

/**
 * Widths for buttons sharing [room]: what each [wants] where that fits; else each gives up the same share of what its
 * label can, down to its [least], so the labels step down together; below that the room is split by what they want.
 */
internal fun sharedWidths(room: Int, wants: IntArray, least: IntArray): IntArray = when {
    wants.sum() <= room -> wants
    least.sum() <= room -> {
        val give = (wants.sum() - least.sum()).coerceAtLeast(1)
        val spare = room - least.sum()
        IntArray(wants.size) { least[it] + (spare.toLong() * (wants[it] - least[it]) / give).toInt() }
    }
    else -> IntArray(wants.size) { (room.toLong() * wants[it] / wants.sum().coerceAtLeast(1)).toInt() }
}

/**
 * Two buttons side by side, [gap] apart. With [fill] they spread over the width in equal halves, and one that needs
 * more than its half takes it from the other's spare room; without it each is as wide as its label. Where the two
 * need more than the width they share it ([sharedWidths]). Where even their smallest labels don't fit, the second
 * goes under the first.
 */
@Composable
internal fun ButtonPair(modifier: Modifier = Modifier, gap: Dp = StationMetrics.CardGap, fill: Boolean = true, content: @Composable () -> Unit) {
    Layout(content, modifier) { measurables, constraints ->
        val (first, second) = measurables
        val space = gap.roundToPx()
        val loose = Constraints(maxWidth = constraints.maxWidth)
        val wants = intArrayOf(first.maxIntrinsicWidth(Constraints.Infinity), second.maxIntrinsicWidth(Constraints.Infinity))
        val least = intArrayOf(first.minIntrinsicWidth(Constraints.Infinity), second.minIntrinsicWidth(Constraints.Infinity))
        val room = if (constraints.hasBoundedWidth) (constraints.maxWidth - space).coerceAtLeast(0) else wants.sum()
        if (least.sum() > room) {
            val each = if (fill) Constraints.fixedWidth(constraints.maxWidth) else loose
            val top = first.measure(each)
            val bottom = second.measure(each)
            return@Layout layout(maxOf(top.width, bottom.width), top.height + space + bottom.height) {
                top.placeRelative(0, 0)
                bottom.placeRelative(0, top.height + space)
            }
        }
        val half = room / 2
        val firstWidth = when {
            wants.sum() > room -> sharedWidths(room, wants, least)[0]
            !fill -> wants[0]
            wants[0] > half -> wants[0]
            wants[1] > room - half -> room - wants[1]
            else -> half
        }
        val secondWidth = if (fill || wants.sum() > room) room - firstWidth else wants[1]
        val start = first.measure(Constraints.fixedWidth(firstWidth))
        val end = second.measure(Constraints.fixedWidth(secondWidth))
        val height = maxOf(start.height, end.height)
        layout(firstWidth + space + secondWidth, height) {
            start.placeRelative(0, (height - start.height) / 2)
            end.placeRelative(firstWidth + space, (height - end.height) / 2)
        }
    }
}

/** A playlist row's flags from the service's check: blocked somewhere, unable to play anywhere, or not music. */
@Composable
internal fun VideoFlags(state: YmixStationVideo.State, blockedIn: List<String>, modifier: Modifier = Modifier) {
    when {
        state == YmixStationVideo.State.UNAVAILABLE -> Flag(
            Icons.Outlined.ReportProblem,
            stringResource(Res.string.ymix_unavailable_skipped),
            RefusalInk,
            RefusalInk.copy(alpha = 0.16f),
            modifier,
        )
        state == YmixStationVideo.State.NOT_MUSIC -> Flag(
            Icons.Outlined.MusicOff,
            stringResource(Res.string.ymix_not_music_skipped),
            DesignColors.InkSecondary,
            DesignColors.FieldPill,
            modifier,
        )
        blockedIn.isNotEmpty() -> Flag(
            Icons.Outlined.Block,
            pluralStringResource(Res.plurals.ymix_blocked_in, blockedIn.size, blockedIn.size),
            CantPlayInk,
            CantPlaySoft,
            modifier,
        )
    }
}

@Composable
private fun Flag(icon: ImageVector, text: String, ink: Color, ground: Color, modifier: Modifier) {
    Row(
        modifier.height(CreatorMetrics.FlagHeight).clip(RoundedCornerShape(50)).background(ground).padding(horizontal = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
    ) {
        Icon(icon, null, Modifier.size(CreatorMetrics.FlagIcon), tint = ink)
        Text(text, style = TextStyle(fontSize = 11.sp, fontWeight = FontWeight.Bold, color = ink), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A video's 16:9 thumbnail with its title and "channel · 3:57" beside it, then [extra] under them. */
@Composable
internal fun RowScope.VideoLines(title: String, line: String, modifier: Modifier = Modifier, titleInk: Color = DesignColors.InkStrong, extra: @Composable () -> Unit = {}) {
    Column(modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
        Text(title, style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = titleInk), maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (line.isNotEmpty()) Text(line, style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft, fontFeatureSettings = "tnum"), maxLines = 1, overflow = TextOverflow.Ellipsis)
        extra()
    }
}

/** "3:51 · Taylor Swift", as a row of the player's queue has it. */
internal fun lengthAndChannel(channel: String, durationMs: Long?): String =
    listOfNotNull(durationMs?.takeIf { it > 0 }?.let(::clockLabel), channel.takeIf { it.isNotEmpty() }).joinToString(" · ")

/**
 * Go live? (ST-golive*.dc.html): the station [title] goes on air for everyone, and until when; then Cancel and Go live.
 * When it takes a ticket ([liveCost]), that and the account's bought [tickets] (null while not known).
 */
@Composable
internal fun GoLiveDialog(title: String, liveCost: Int, tickets: Int?, busy: Boolean, onConfirm: () -> Unit, onDismiss: () -> Unit) {
    ElevatedBarDialog(
        title = stringResource(Res.string.ymix_go_live_title),
        onDismiss = { if (!busy) onDismiss() },
        canScrollBackward = false,
        canScrollForward = false,
        titleAction = { ActionIcon(Icons.Default.Close, stringResource(Res.string.cd_close), onClick = { if (!busy) onDismiss() }) },
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel), enabled = !busy, onClick = onDismiss)
            Spacer(Modifier.width(DesignSpacing.Space8))
            AccentPill(stringResource(Res.string.ymix_go_live), onConfirm, busy = busy, height = CreatorMetrics.DialogButtonHeight)
        },
    ) {
        Column(
            Modifier.padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space16),
            verticalArrangement = Arrangement.spacedBy(StationMetrics.CardGap),
        ) {
            Text(boldPart(stringResource(Res.string.ymix_go_live_body, title), title), style = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, color = DesignColors.Ink))
            if (liveCost > 0) {
                DialogFactLine(
                    Icons.Outlined.ConfirmationNumber,
                    stringResource(Res.string.ymix_going_live_ticket),
                    note = tickets?.let { pluralStringResource(Res.plurals.ymix_shop_you_have, it, formatCount(it)) },
                )
            }
            DialogFactLine(Icons.Outlined.Schedule, stringResource(Res.string.ymix_go_live_stays))
            DialogFactLine(Icons.Outlined.Public, stringResource(Res.string.ymix_go_live_listed))
        }
    }
}

/** A dialog's line led by [icon], with [note] under it. */
@Composable
internal fun DialogFactLine(icon: ImageVector, text: String, note: String? = null) {
    Row(horizontalArrangement = Arrangement.spacedBy(StationMetrics.CardGap)) {
        Icon(icon, null, Modifier.padding(top = DesignSpacing.Space2).size(CreatorMetrics.LineIcon), tint = DesignColors.InkSoft)
        Column {
            Text(text, style = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, color = DesignColors.Ink))
            note?.let { Text(it, style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, color = DesignColors.InkSoft)) }
        }
    }
}

/** A yes-or-no about a station (Stop, Delete): [body], then Cancel and [confirm]. */
@Composable
internal fun StationConfirmDialog(
    title: String,
    body: AnnotatedString,
    confirm: String,
    busy: Boolean,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    ElevatedBarDialog(
        title = title,
        onDismiss = { if (!busy) onDismiss() },
        canScrollBackward = false,
        canScrollForward = false,
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel), enabled = !busy, onClick = onDismiss)
            Spacer(Modifier.width(DesignSpacing.Space8))
            AccentPill(confirm, onConfirm, busy = busy, height = CreatorMetrics.DialogButtonHeight)
        },
    ) {
        Text(
            body,
            style = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, color = DesignColors.Ink),
            modifier = Modifier.padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space16),
        )
    }
}

/** Every country by name, [yours] first, filtered as typed; a tap picks it. */
@Composable
internal fun CountryPickerDialog(selected: String?, yours: String?, onPick: (String) -> Unit, onDismiss: () -> Unit) {
    var query by remember { mutableStateOf("") }
    val names = StationCountries.associateWith { countryDisplayName(it) }
    val sorted = remember(names) { names.entries.sortedBy { it.value.lowercase() }.map { it.key } }
    val ordered = remember(sorted, yours) { yours?.takeIf { it in names }?.let { listOf(it) + (sorted - it) } ?: sorted }
    val needle = query.trim().lowercase()
    val shown = if (needle.isEmpty()) ordered else ordered.filter { names.getValue(it).lowercase().contains(needle) || it.lowercase() == needle }
    val list = rememberLazyListState()
    ElevatedBarDialog(
        title = stringResource(Res.string.ymix_choose_country),
        onDismiss = onDismiss,
        canScrollBackward = list.canScrollBackward,
        canScrollForward = list.canScrollForward,
        buttons = { DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss) },
    ) {
        Column(Modifier.fillMaxWidth().heightIn(max = CreatorMetrics.CountryDialogHeight)) {
            CreatorSearchField(
                query,
                { query = it },
                stringResource(Res.string.ymix_search_countries),
                Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space16, bottom = DesignSpacing.Space8),
            )
            LazyColumn(state = list) {
                items(shown, key = { it }) { code ->
                    Row(
                        Modifier.fillMaxWidth().clickable(role = Role.Button) { onPick(code) }
                            .padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.DialogRowVertical),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16 - DesignSpacing.Space4),
                    ) {
                        CountryBadge(code)
                        Text(
                            names.getValue(code),
                            style = TextStyle(fontSize = 15.sp, fontWeight = if (code == selected) FontWeight.Bold else FontWeight.Normal, color = DesignColors.InkStrong),
                            modifier = Modifier.weight(1f),
                        )
                        if (code == selected) Icon(Icons.Default.Check, null, Modifier.size(CreatorMetrics.LineIcon), tint = YmixAccentInk)
                    }
                }
            }
        }
    }
}

/** The boards' round search field without its text: the glass, then [content]; with [onClick] a button. */
@Composable
internal fun SearchFieldFrame(
    modifier: Modifier = Modifier,
    icon: ImageVector = Icons.Outlined.Search,
    onClick: (() -> Unit)? = null,
    content: @Composable RowScope.() -> Unit,
) {
    val shape = RoundedCornerShape(50)
    Row(
        modifier.fillMaxWidth().height(StationMetrics.SearchFieldHeight).focusClip(shape).background(DesignColors.FieldPill).border(1.dp, DesignColors.Divider, shape)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(start = DesignSpacing.Space16 - DesignSpacing.Space2, end = DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space2),
    ) {
        Icon(icon, null, Modifier.size(CreatorMetrics.LineIcon), tint = DesignColors.InkMuted)
        content()
    }
}

/** The boards' round search field: the glass, the text, and a clear button while it holds any. */
@Composable
internal fun CreatorSearchField(
    value: String,
    onValue: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    icon: ImageVector = Icons.Outlined.Search,
    onSubmit: () -> Unit = {},
) {
    SearchFieldFrame(modifier, icon) {
        BasicTextField(
            value = value,
            onValueChange = onValue,
            singleLine = true,
            textStyle = TextStyle(fontSize = 15.sp, color = DesignColors.InkStrong),
            cursorBrush = SolidColor(DesignColors.Accent),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { onSubmit() }),
            modifier = Modifier.weight(1f).tvTextFieldDpad(singleLine = true),
            decorationBox = { inner ->
                Box(contentAlignment = Alignment.CenterStart) {
                    if (value.isEmpty()) Text(placeholder, style = TextStyle(fontSize = 15.sp, color = DesignColors.InkFaint), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    inner()
                }
            },
        )
        if (value.isNotEmpty()) {
            ActionIcon(Icons.Default.Close, stringResource(Res.string.cd_clear), iconSize = CreatorMetrics.LineIcon, hitSize = CreatorMetrics.RoundButton, tint = DesignColors.InkMuted) { onValue("") }
        }
    }
}
