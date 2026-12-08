package io.ymusic.ui

import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalFocusManager
import kotlinx.coroutines.flow.distinctUntilChanged

/** Which row of a lazy list holds focus: set by [focusedRow] on each row. */
@Stable
internal class FocusedRow {
    var key: Any? by mutableStateOf(null)
}

/**
 * Clears focus once the row of [list] that holds it is entirely out of view. A lazy list keeps a focused row composed
 * off screen and places it right next to the visible rows, so `animateItem` slides it one slot on every scroll step and
 * it re-enters mid-slide. Rows report focus with [focusedRow].
 */
@Composable
internal fun rememberFocusReleasedOffScreen(list: LazyListState): FocusedRow {
    val row = remember(list) { FocusedRow() }
    val focusManager = LocalFocusManager.current
    LaunchedEffect(list, row) {
        snapshotFlow {
            val key = row.key ?: return@snapshotFlow false
            val layout = list.layoutInfo
            val item = layout.visibleItemsInfo.firstOrNull { it.key == key } ?: return@snapshotFlow true
            item.offset + item.size <= layout.viewportStartOffset || item.offset >= layout.viewportEndOffset
        }.distinctUntilChanged().collect { away -> if (away) focusManager.clearFocus() }
    }
    return row
}

/** Reports to [row] while this lazy row (keyed [key]) or anything inside it holds focus. */
internal fun Modifier.focusedRow(row: FocusedRow, key: Any): Modifier = onFocusChanged { state ->
    if (state.hasFocus) {
        row.key = key
    } else if (row.key == key) {
        row.key = null
    }
}
