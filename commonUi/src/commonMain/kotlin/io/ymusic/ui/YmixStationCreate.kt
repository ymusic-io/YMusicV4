package io.ymusic.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.text.AnnotatedString
import io.ymusic.dynamicengine.yt.YtFeedItem
import io.ymusic.dynamicengine.yt.YtFeedPage
import io.ymusic.mediastore.model.Playlist
import io.ymusic.player.QueueState
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.ymix_sign_in
import io.ymusic.ui.resources.ymix_sign_in_to_create_body
import io.ymusic.ui.resources.ymix_sign_in_to_create_queue_body
import io.ymusic.ui.resources.ymix_sign_in_to_create_title
import io.ymusic.ymusicaccount.YmusicAccountState
import org.jetbrains.compose.resources.stringResource

/** A Create station from a playlist or the queue: where its videos come from ([origin]) and how to [read] them. */
internal class StationCreate(val origin: StationOrigin, val read: suspend () -> StationDraft)

/**
 * Create station from a YouTube playlist page, a Library playlist or the Now Playing queue (FP-from-*.dc.html). Signed
 * in to ymix, the ymix section opens on a new station's editor filled from it; signed out, [askSignIn] asks to sign in
 * first, and the section opens the editor once that sign-in went through.
 */
@Stable
internal class StationCreator(private val graph: AppGraph, private val ymix: YmixServices, private val openYmix: () -> Unit) {
    private val log = graph.logger?.fork("ymix-station-create")

    var askSignIn by mutableStateOf<StationCreate?>(null)
        private set

    fun fromQueue(queue: QueueState) = create(StationCreate(StationOrigin.Queue) { queueStationDraft(queue, graph.engines, log) })

    fun fromLibrary(playlist: Playlist) {
        val store = graph.mediaStore ?: return
        create(
            StationCreate(StationOrigin.Playlist(playlist.name)) {
                libraryStationDraft(playlist.name, store.playlistItemDetails(playlist.id).map { it.mediaItem }, graph.engines, log)
            },
        )
    }

    /** A YouTube playlist page titled [name]: the videos it shows ([first]); Load more reads the pages after [continuation]. */
    fun fromYouTube(name: String, first: List<YtFeedItem>, continuation: String?, fetch: suspend (continuation: String) -> YtFeedPage) =
        create(StationCreate(StationOrigin.Playlist(name)) { youtubeStationDraft(name, first, continuation, fetch, graph.engines, log) })

    fun signIn() {
        val create = askSignIn ?: return
        askSignIn = null
        ymix.stationsUi.pendingCreate = create
        openYmix()
    }

    fun dismiss() {
        askSignIn = null
    }

    private fun create(create: StationCreate) {
        if (ymix.accounts.state.value is YmusicAccountState.SignedIn) {
            ymix.stationsUi.openCreate(create)
            openYmix()
        } else {
            askSignIn = create
        }
    }
}

internal val LocalStationCreator = staticCompositionLocalOf<StationCreator?> { null }

/** Create station signed out (FP-from-playlist-signin.dc.html): Sign in opens the ymix section's sign-in. */
@Composable
internal fun StationSignInDialog(creator: StationCreator) {
    val create = creator.askSignIn ?: return
    val body = when (create.origin) {
        is StationOrigin.Playlist -> Res.string.ymix_sign_in_to_create_body
        StationOrigin.Queue -> Res.string.ymix_sign_in_to_create_queue_body
    }
    StationConfirmDialog(
        stringResource(Res.string.ymix_sign_in_to_create_title),
        AnnotatedString(stringResource(body)),
        stringResource(Res.string.ymix_sign_in),
        busy = false,
        onConfirm = creator::signIn,
        onDismiss = creator::dismiss,
    )
}
