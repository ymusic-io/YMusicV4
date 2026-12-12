package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.isSecondaryPressed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.ymix_rank_short
import io.ymusic.ui.resources.ymix_vote_count
import io.ymusic.ui.resources.ymix_vote_more
import io.ymusic.ui.resources.ymix_vote_n
import io.ymusic.ui.resources.ymix_vote_sheet_amount
import io.ymusic.ui.resources.ymix_vote_yours
import io.ymusic.ymix.YmixMe
import io.ymusic.ymix.YmixRoom
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource
import kotlin.math.roundToInt

/** Sizes of the vote sheet (VT-vote). */
private object VoteSheetMetrics {
    val ThumbWidth = 64.dp
    val ThumbHeight = 36.dp
    val ThumbCorner = 6.dp
    val ButtonHeight = 50.dp
    val Thumb = 26.dp
    val ThumbShadow = 4.dp
    val Track = 6.dp

    /** Off the spacing scale: the board's gap between the sheet's blocks. */
    val BlockGap = 18.dp
}

/** A right click (the secondary button) does [onClick], before any click handler under it sees the press. */
internal fun Modifier.secondaryClick(onClick: () -> Unit): Modifier = pointerInput(onClick) {
    awaitPointerEventScope {
        while (true) {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            if (event.type == PointerEventType.Press && event.buttons.isSecondaryPressed) {
                event.changes.forEach { it.consume() }
                onClick()
            }
        }
    }
}

/** The context-menu key (or Shift+F10) on the focused control does [onClick]. */
internal fun Modifier.menuKey(onClick: () -> Unit): Modifier = onKeyEvent { event ->
    if (event.type == KeyEventType.KeyDown && event.isMenuKey) {
        onClick()
        true
    } else {
        false
    }
}

/**
 * How many tickets go on [target] (VT-vote): the song with its rank, votes and how many are the account's, a slider from
 * 1 to the tickets held, and "Vote N tickets". A bottom sheet on touch; a dialog with a pointer and keyboard.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun VoteSheet(room: YmixRoom, target: VoteSheetTarget, me: YmixMe?, clock: YmixClock, onDismiss: () -> Unit) {
    val state by room.state.collectAsStateWithLifecycle()
    val held = (me?.tickets(clock.now) ?: 0).coerceAtLeast(1)
    var amount by remember { mutableIntStateOf(1) }
    val chosen = amount.coerceIn(1, held)
    val rank = state.top.indexOfFirst { it.videoId == target.videoId }.takeIf { it >= 0 }
    val count = rank?.let { state.top[it].score } ?: state.watched[target.videoId]?.score
    val info = VoteSheetInfo(target.title, target.videoId, rank?.let { it + 1 }, count, state.myVotes.ticketsOn(target.videoId), held)
    val vote = {
        target.submit(chosen)
        onDismiss()
    }
    if (platformUsesTouch) {
        ModalBottomSheet(
            onDismissRequest = onDismiss,
            sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
            containerColor = DesignColors.SurfaceElevated,
        ) {
            Column(
                Modifier.fillMaxWidth().navigationBarsPadding()
                    .padding(start = DesignSpacing.Space16 + DesignSpacing.Space4, end = DesignSpacing.Space16 + DesignSpacing.Space4, bottom = DesignSpacing.Space24),
                verticalArrangement = Arrangement.spacedBy(VoteSheetMetrics.BlockGap),
            ) {
                VoteSheetBody(info, chosen) { amount = it }
                Row(horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space2)) {
                    SheetButton(stringResource(Res.string.dialog_cancel), filled = false, modifier = Modifier.weight(1f), onClick = onDismiss)
                    SheetButton(pluralStringResource(Res.plurals.ymix_vote_n, chosen, chosen), filled = true, modifier = Modifier.weight(2f), onClick = vote)
                }
            }
        }
    } else {
        ElevatedBarDialog(
            title = stringResource(Res.string.ymix_vote_more),
            onDismiss = onDismiss,
            canScrollBackward = false,
            canScrollForward = false,
            maxWidth = 440.dp,
            buttons = {
                DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss)
                TextButton(onClick = vote) { Text(pluralStringResource(Res.plurals.ymix_vote_n, chosen, chosen), color = YmixAccent) }
            },
        ) {
            Column(
                Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space16),
                verticalArrangement = Arrangement.spacedBy(VoteSheetMetrics.BlockGap),
            ) {
                VoteSheetBody(info, chosen) { amount = it }
            }
        }
    }
}

/** What the sheet shows of the song: its [rank] and [count] when the room has them, and [mine] of those. */
internal class VoteSheetInfo(val title: String, val videoId: String, val rank: Int?, val count: Int?, val mine: Int, val held: Int)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun VoteSheetBody(info: VoteSheetInfo, amount: Int, onAmount: (Int) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16 - DesignSpacing.Space4)) {
        Box(
            Modifier.size(VoteSheetMetrics.ThumbWidth, VoteSheetMetrics.ThumbHeight).clip(RoundedCornerShape(VoteSheetMetrics.ThumbCorner))
                .background(DesignColors.Placeholder),
        ) {
            ArtImage(ymixThumbnailUrl(info.videoId), RoundedCornerShape(VoteSheetMetrics.ThumbCorner))
        }
        Column(Modifier.weight(1f)) {
            Text(
                info.title,
                style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val yours = if (info.mine > 0) pluralStringResource(Res.plurals.ymix_vote_yours, info.mine, info.mine) else null
            val parts = listOfNotNull(
                info.rank?.let { stringResource(Res.string.ymix_rank_short, it) },
                info.count?.let { pluralStringResource(Res.plurals.ymix_vote_count, it, formatCount(it)) },
                yours,
            )
            if (parts.isNotEmpty()) {
                val line = parts.joinToString(" · ")
                Text(
                    if (yours != null) boldPart(line, yours, SpanStyle(fontWeight = FontWeight.SemiBold, color = YmixAccent)) else AnnotatedString(line),
                    style = TextStyle(fontSize = 12.sp, color = DesignColors.InkMuted),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            formatCount(amount),
            style = TextStyle(fontSize = 52.sp, lineHeight = 52.sp, fontWeight = FontWeight.Black, color = DesignColors.InkStrong, fontFeatureSettings = "tnum"),
        )
        Text(
            pluralStringResource(Res.plurals.ymix_vote_sheet_amount, amount, formatCount(info.held)),
            style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted, textAlign = TextAlign.Center),
        )
    }
    if (info.held > 1) {
        val label = stringResource(Res.string.ymix_vote_more)
        Column(verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
            val track = DesignColors.Outline
            val fill = YmixAccent
            val thumb = DesignColors.InkStrong
            Slider(
                value = amount.toFloat(),
                onValueChange = { onAmount(it.roundToInt().coerceIn(1, info.held)) },
                valueRange = 1f..info.held.toFloat(),
                modifier = Modifier.fillMaxWidth().semantics { contentDescription = label },
                thumb = {
                    Box(Modifier.size(VoteSheetMetrics.Thumb).shadow(VoteSheetMetrics.ThumbShadow, CircleShape).clip(CircleShape).background(thumb))
                },
                track = { slider ->
                    val range = slider.valueRange.endInclusive - slider.valueRange.start
                    val fraction = if (range <= 0f) 0f else ((slider.value - slider.valueRange.start) / range).coerceIn(0f, 1f)
                    Box(Modifier.fillMaxWidth().height(VoteSheetMetrics.Track).clip(RoundedCornerShape(50)).background(track)) {
                        Box(Modifier.fillMaxHeight().fillMaxWidth(fraction).clip(RoundedCornerShape(50)).background(fill))
                    }
                },
            )
            Row(Modifier.fillMaxWidth()) {
                val ends = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft, fontFeatureSettings = "tnum")
                Text("1", style = ends, modifier = Modifier.weight(1f))
                Text(formatCount(info.held), style = ends)
            }
        }
    }
}

@Composable
private fun SheetButton(text: String, filled: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(50)
    Box(
        modifier.height(VoteSheetMetrics.ButtonHeight).clip(shape)
            .then(if (filled) Modifier.background(YmixAccent) else Modifier.border(1.dp, DesignColors.Outline, shape))
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = DesignSpacing.Space16),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            style = TextStyle(fontSize = 15.sp, fontWeight = if (filled) FontWeight.ExtraBold else FontWeight.Bold, color = if (filled) OnYmixAccent else DesignColors.InkStrong),
            maxLines = 1,
        )
    }
}
