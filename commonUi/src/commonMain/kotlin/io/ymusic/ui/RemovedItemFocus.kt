package io.ymusic.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import io.ymusic.dynamicengine.yt.YtFeedItem

/** Finds where focus goes when the feed item holding it is removed from the page: to the next one left. */
@Stable
internal class RemovedItemFocus {
    /** What the row or card holding focus shows. */
    private var focused: State<YtFeedItem>? = null
    private var page: Pager.State.Ready? = null

    /** On [item]'s row or card. */
    @Composable
    fun item(item: YtFeedItem): Modifier {
        val shown = rememberUpdatedState(item)
        return remember(this) {
            Modifier.onFocusChanged { if (it.hasFocus) focused = shown else if (focused === shown) focused = null }
        }
    }

    /** The index on [next] to focus, past its last item when none is left after the removed one; null when the focused
     *  item is still on it. Asked before [next] is laid out: the removed row still holds focus then. */
    fun successorOn(next: Pager.State.Ready): Int? {
        val before = page
        page = next
        val removed = focused?.value ?: return null
        if (before == null || before.load != next.load || before.sections === next.sections) return null
        val listed = next.sections.flatMap { it.items }
        if (listed.any { it === removed }) return null
        val following = before.sections.flatMap { it.items }.dropWhile { it !== removed }
        if (following.isEmpty()) return null
        return listed.indexOfFirst { item -> following.any { it === item } }.takeIf { it >= 0 } ?: listed.size
    }
}
