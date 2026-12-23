package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.PlaylistPlay
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Album
import androidx.compose.material.icons.filled.Category
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.NewReleases
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PlaylistRemove
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.Whatshot
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.InputMode
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalInputModeManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.offset
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.mediastore.BetterMediaStore
import io.ymusic.mediastore.model.MediaStoreBucket
import io.ymusic.mediastore.model.MediaStoreItem
import io.ymusic.mediastore.model.Playlist
import io.ymusic.mediastore.model.PlaylistItemDetail
import io.ymusic.settings.AppSettings
import io.ymusic.settings.SettingsStore
import io.ymusic.settings.flow
import io.ymusic.settings.put
import io.ymusic.ui.playhistory.PlayHistoryStore
import io.ymusic.ui.playhistory.mediaItemsByPlayHistoryCodes
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.add_to_playlist_new
import io.ymusic.ui.resources.cd_add_to_playlist
import io.ymusic.ui.resources.cd_back
import io.ymusic.ui.resources.delete_from_disk_confirm
import io.ymusic.ui.resources.delete_from_disk_message
import io.ymusic.ui.resources.delete_from_disk_title
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.downloads_action_select
import io.ymusic.ui.resources.library_add_folder
import io.ymusic.ui.resources.library_crumb_root
import io.ymusic.ui.resources.library_empty
import io.ymusic.ui.resources.library_empty_folder
import io.ymusic.ui.resources.library_folder
import io.ymusic.ui.resources.library_no_albums
import io.ymusic.ui.resources.library_no_artists
import io.ymusic.ui.resources.library_no_genres
import io.ymusic.ui.resources.library_no_songs
import io.ymusic.ui.resources.library_rescan
import io.ymusic.ui.resources.library_scan_folder
import io.ymusic.ui.resources.library_scanning
import io.ymusic.ui.resources.library_scanning_count
import io.ymusic.ui.resources.library_tab_albums
import io.ymusic.ui.resources.library_tab_artists
import io.ymusic.ui.resources.library_tab_folders
import io.ymusic.ui.resources.library_tab_genres
import io.ymusic.ui.resources.library_tab_playlists
import io.ymusic.ui.resources.library_tab_songs
import io.ymusic.ui.resources.library_unavailable
import io.ymusic.ui.resources.menu_delete_playlist
import io.ymusic.ui.resources.menu_download_location
import io.ymusic.ui.resources.menu_exclude_folder
import io.ymusic.ui.resources.menu_go_to_album
import io.ymusic.ui.resources.menu_go_to_artist
import io.ymusic.ui.resources.menu_include_folder
import io.ymusic.ui.resources.menu_play
import io.ymusic.ui.resources.menu_remove
import io.ymusic.ui.resources.menu_remove_folder
import io.ymusic.ui.resources.menu_remove_from_disk
import io.ymusic.ui.resources.menu_remove_from_playlist
import io.ymusic.ui.resources.menu_rename
import io.ymusic.ui.resources.menu_show_in_folder
import io.ymusic.ui.resources.n_songs
import io.ymusic.ui.resources.playlist_create_confirm
import io.ymusic.ui.resources.playlist_create_title
import io.ymusic.ui.resources.playlist_delete_message
import io.ymusic.ui.resources.playlist_delete_title
import io.ymusic.ui.resources.playlist_name_exists
import io.ymusic.ui.resources.playlist_name_hint
import io.ymusic.ui.resources.playlist_new
import io.ymusic.ui.resources.playlist_recent_play
import io.ymusic.ui.resources.playlist_recent_play_desc
import io.ymusic.ui.resources.playlist_recently_added
import io.ymusic.ui.resources.playlist_recently_added_desc
import io.ymusic.ui.resources.playlist_remove_selected_message
import io.ymusic.ui.resources.playlist_remove_selected_title
import io.ymusic.ui.resources.playlist_rename_confirm
import io.ymusic.ui.resources.playlist_rename_title
import io.ymusic.ui.resources.playlist_top_tracks
import io.ymusic.ui.resources.playlist_top_tracks_desc
import io.ymusic.ui.resources.queue_last
import io.ymusic.ui.resources.queue_next
import io.ymusic.ui.resources.shuffle_all
import io.ymusic.ui.resources.sort_date_added
import io.ymusic.ui.resources.sort_date_created
import io.ymusic.ui.resources.sort_last_added
import io.ymusic.ui.resources.sort_manual
import io.ymusic.ui.resources.sort_name
import io.ymusic.ui.resources.sort_track_number
import io.ymusic.ui.resources.sort_type
import io.ymusic.ui.resources.unknown_album
import io.ymusic.ui.resources.unknown_artist
import io.ymusic.ui.resources.unknown_genre
import io.ymusic.ui.resources.ymix_create_station
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.jetbrains.compose.resources.StringResource
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource
import projectcommon.error.TechnicalException
import projectcommon.error.errorCode

/** [key] is what a restart resumes by: fixed, shared with the Rust app, never renamed. */
private enum class LibraryTab(val key: String, val label: StringResource) {
    Folders("folders", Res.string.library_tab_folders),
    Playlists("playlists", Res.string.library_tab_playlists),
    Songs("songs", Res.string.library_tab_songs),
    Artists("artists", Res.string.library_tab_artists),
    Albums("albums", Res.string.library_tab_albums),
    Genres("genres", Res.string.library_tab_genres),
}

/** Everything the tabs render from, reloaded on any items/buckets change. Identity doubles as the
 *  change tick the per-tab loaders key their LaunchedEffects on. */
private class LibraryContent(
    val songs: List<MediaStoreItem>,
    val hasBuckets: Boolean,
) {
    val isEmpty get() = songs.isEmpty() && !hasBuckets
}

/** This list, with [previous]'s instance when equal, else [previous]'s equal elements in place of fresh copies:
 *  rows skip by identity, so a reload that changed a few rows recomposes only those. */
private fun <T> List<T>.reusing(previous: List<T>?, id: (T) -> Any): List<T> {
    if (previous == null) return this
    if (this == previous) return previous
    val byId = previous.associateBy(id)
    return map { fresh -> byId[id(fresh)]?.takeIf { it == fresh } ?: fresh }
}

/** A song's "Show in folder" action, provided by [LibraryScreen] over its tabs — jumps to the
 *  Folders tab and opens the song's bucket. Null outside the Library tabs (e.g. the search screen),
 *  which hides the menu item. */
internal val LocalLibraryReveal = compositionLocalOf<((MediaStoreItem) -> Unit)?> { null }

/** "Reveal in Finder" / "… in File Explorer" for a local file or folder uri, with its label; null
 *  where the platform has no file manager to reveal in (mobile), which hides the menu item. */
internal val LocalRevealInFileManager = compositionLocalOf<RevealInFileManager?> { null }

internal class RevealInFileManager(val label: StringResource, val reveal: (uri: String) -> Unit)

/** A song's "Remove from disk" REQUEST — opens [LibraryScreen]'s confirm dialog; nothing is
 *  deleted until the user confirms there. Null (no shell delete hook) hides the menu item. */
internal val LocalLibraryDelete = compositionLocalOf<((MediaStoreItem) -> Unit)?> { null }

/** A song's "Add to playlist" REQUEST — opens [LibraryScreen]'s playlist picker for this song.
 *  Provided over the Library tabs; null elsewhere hides the menu item. */
internal val LocalAddToPlaylist = compositionLocalOf<((MediaStoreItem) -> Unit)?> { null }

/** A song's "Remove from playlist" action — provided only inside an opened user playlist, so the menu
 *  item shows there and nowhere else. */
internal val LocalPlaylistRemove = compositionLocalOf<((MediaStoreItem) -> Unit)?> { null }

/** A song's "Remove" action on Library Top tracks — drops the local watch-time row. Null elsewhere. */
internal val LocalRemoveFromPlayHistory = compositionLocalOf<((MediaStoreItem) -> Unit)?> { null }

/** The Library tab row's [AppBarSlot]: a tab's selection bar takes the tab row's place, and holds the Library on that tab. */
private val LocalLibraryTabRowSlot = staticCompositionLocalOf<AppBarSlot?> { null }

/** The local library over [AppGraph.mediaStore]: an empty state with the scan action until the first
 *  scan lands, then the Folders/Playlists/Songs/Artists/Albums/Genres tabs. Styled with
 *  design/final/library.html's chips + section-header + list-row language (the account half of that
 *  mockup lands with sign-in). */
@Composable
fun LibraryScreen(graph: AppGraph, coordinator: PlaybackCoordinator) {
    val store = graph.mediaStore
    if (store == null) {
        CenteredBox {
            Text(stringResource(Res.string.library_unavailable), color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        return
    }

    val content by remember(store) {
        var previousSongs: List<MediaStoreItem>? = null
        merge(store.itemsChanges(), store.bucketsChanges())
            .onStart { emit(Unit) }
            .conflate()
            // A running scan fires change events per file/folder; the pause coalesces the storm to
            // a few reloads per second (conflate holds the latest while we wait + load).
            .map {
                delay(200)
                // childBuckets(null) (roots only, indexed) — NOT allBuckets(), which loads every
                // bucket row (145k on a Downloads scan) just to test non-empty and stalls the UI.
                val songs = store.allItems().reusing(previousSongs) { it.id }
                previousSongs = songs
                LibraryContent(songs, store.childBuckets(null).isNotEmpty())
            }
            .flowOn(Dispatchers.Default)
    }.collectAsStateWithLifecycle(initialValue = null)

    // App-level so a scan survives leaving the Library screen and still notifies on completion.
    val scanController = LocalScanController.current

    val loaded = content
    when {
        loaded == null -> CenteredBox { CircularProgressIndicator() }
        loaded.isEmpty -> EmptyLibrary(graph.scanLibraryFolder, scanController)
        else -> {
            // Download location (a Library folder, root or nested) — the Folders tab marks it and its
            // menu re-designates it. Only meaningful when the shell can download.
            val dlScope = rememberCoroutineScope()
            val snackbar = LocalSnackbar.current
            val downloadLocationRaw by remember(graph) { graph.settings.flow(AppSettings.downloadLocation) }.collectAsStateWithLifecycle()
            val downloadLocation: String? = downloadLocationRaw.takeIf { graph.downloads != null && it.isNotBlank() }
            val onToggleDownloadLocation: ((MediaStoreBucket) -> Unit)? = if (graph.downloads == null) {
                null
            } else {
                { bucket ->
                    val target = bucket.uri.toString()
                    dlScope.launch {
                        if (downloadLocationRaw == target) {
                            graph.settings.put(AppSettings.downloadLocation, "")
                        } else {
                            assignDownloadFolder(graph, target, snackbar)
                        }
                    }
                }
            }
            var tab by rememberSaveable {
                val saved = graph.settings.flow(AppSettings.lastLibraryTab).value
                mutableStateOf(LibraryTab.entries.firstOrNull { it.key == saved } ?: LibraryTab.Folders)
            }
            LaunchedEffect(tab) { graph.settings.put(AppSettings.lastLibraryTab, tab.key) }
            // A multi-select (the Songs tab's, an opened playlist's or folder's) holds the Library on its tab until it ends.
            val songSelection = rememberMultiSelection<Long>()
            val tabRowSlot = remember { AppBarSlot() }
            val songsSort = rememberSortState("songs", graph.settings)
            val sortedSongs by remember(loaded.songs, songsSort) { derivedStateOf { songsSort.sort(loaded.songs, songSortOptions) } }
            // Keyed on membership: a re-sort keeps what Select all restores.
            val songIdSet = remember(loaded.songs) { loaded.songs.mapTo(HashSet()) { it.id } }
            LaunchedEffect(songIdSet) {
                songSelection.retain(songIdSet)
                songSelection.forgetSelectAll()
            }
            LaunchedEffect(tab) { if (tab != LibraryTab.Songs) songSelection.abandon() }
            val selectingSongs = tab == LibraryTab.Songs && songSelection.active
            val tabRowReplacement = tabRowSlot.replacement
            val holdingTab = selectingSongs || tabRowReplacement != null
            val selectTab: (LibraryTab) -> Unit = { if (!holdingTab) tab = it }
            val revealTab: (LibraryTab) -> Unit = {
                songSelection.abandon()
                tab = it
            }
            val currentSelectTab by rememberUpdatedState(selectTab)
            val currentHoldingTab by rememberUpdatedState(holdingTab)
            DisposableEffect(Unit) {
                val entries = LibraryTab.entries
                val remove = GlobalShortcutActions.pushTabHandler { i ->
                    if (currentHoldingTab) return@pushTabHandler false
                    entries.getOrNull(i - 1)?.let { currentSelectTab(it); true } ?: false
                }
                onDispose { remove() }
            }
            var songSelectionDialog by remember { mutableStateOf<SongSelectionDialog?>(null) }
            songSelectionDialog?.let { dialog ->
                val dismiss = { songSelectionDialog = null }
                val finish = {
                    songSelectionDialog = null
                    dialog.onDone()
                }
                when (dialog) {
                    is SongSelectionDialog.AddToPlaylist ->
                        AddToPlaylistDialog(store, dialog.songs, onDismiss = dismiss, onAdded = dialog.onDone)
                    is SongSelectionDialog.Delete -> DeleteSelectedFilesDialog(
                        graph,
                        dialog.targets,
                        fallbackCode = "E50013",
                        log = { itemId -> graph.logger?.fork("library", mapOf("itemId" to itemId.toString())) },
                        afterDelete = {},
                        onDismiss = dismiss,
                        onDone = finish,
                    )
                }
            }
            // A song's "Show in folder" jump: the bucket to open, consumed by the Folders tab once
            // it composes, then cleared.
            var revealBucket by remember { mutableStateOf<Long?>(null) }
            val reveal: (MediaStoreItem) -> Unit = { item ->
                item.bucketId?.let { revealBucket = it }
                revealTab(LibraryTab.Folders)
            }
            // A cross-section reveal (Downloads → "Reveal in Library"): open the requested folder here
            // and clear the request so it fires once.
            val folderReveal = LocalLibraryFolderReveal.current
            LaunchedEffect(folderReveal?.value) {
                val bucketId = folderReveal?.value ?: return@LaunchedEffect
                revealBucket = bucketId
                revealTab(LibraryTab.Folders)
                folderReveal.value = null
            }
            // "Go to artist/album" from anywhere: open that group's tab drilled into it, then clear the request.
            val groupReveal = LocalLibraryGroupReveal.current
            var revealGroup by remember { mutableStateOf<LibraryGroupReveal?>(null) }
            LaunchedEffect(groupReveal?.value) {
                val request = groupReveal?.value ?: return@LaunchedEffect
                revealGroup = request
                revealTab(
                    when (request.kind) {
                        LibraryGroupKind.Artist -> LibraryTab.Artists
                        LibraryGroupKind.Album -> LibraryTab.Albums
                    },
                )
                groupReveal.value = null
            }
            // Keeps each tab's saveable state (folder path, scroll) while another tab is showing.
            val tabStateHolder = rememberSaveableStateHolder()
            // Live swipe progress (−1..1) so the underline tracks the drag, not just the commit.
            var tabDrag by remember { mutableFloatStateOf(0f) }
            Column(Modifier.fillMaxSize()) {
                // The tab row is pinned under the app bar and elevates with it (one continuous
                // surface); each tab's sort/breadcrumb scroll away with the content below.
                ElevatedBarColumn {
                    if (selectingSongs) {
                        val canDelete = LocalSongActions.current?.canDelete == true
                        SongSelectionBar(
                            songSelection,
                            sortedSongs,
                            coordinator,
                            onAddToPlaylist = { selected ->
                                songSelectionDialog = SongSelectionDialog.AddToPlaylist(selected, songSelection::end)
                            },
                            onDelete = if (canDelete) {
                                { selected ->
                                    val targets = selected.associateBy { it.id }
                                    songSelectionDialog = SongSelectionDialog.Delete(targets) { songSelection.endRemoving(targets.keys) }
                                }
                            } else {
                                null
                            },
                        )
                    } else if (tabRowReplacement != null) {
                        tabRowReplacement()
                    } else {
                        LibraryTabRow(tab, { tabDrag }, onSelect = selectTab)
                    }
                    HorizontalDivider(color = DesignColors.Divider)
                }
                Box(Modifier.weight(1f)) {
                    CompositionLocalProvider(LocalLibraryReveal provides reveal) {
                        val openDrawer = LocalOpenNavDrawer.current
                        SwipeTabSwitcher(
                            tab,
                            LibraryTab.entries,
                            onSelect = selectTab,
                            onDragProgress = { tabDrag = it },
                            leadingEdgeReserve = NavDrawerEdgeReserve,
                            onLeadingEdgeSwipe = openDrawer,
                            swipeEnabled = !holdingTab,
                        ) { current ->
                            tabStateHolder.SaveableStateProvider(current.name) {
                                when (current) {
                                    // Its songs are already shown in their folder: no "Show in folder".
                                    LibraryTab.Folders -> CompositionLocalProvider(
                                        LocalLibraryReveal provides null,
                                        LocalLibraryTabRowSlot provides tabRowSlot,
                                    ) {
                                        FoldersTab(
                                            store,
                                            loaded,
                                            coordinator,
                                            graph.scanLibraryFolder,
                                            graph.rescanLibrary,
                                            scanController,
                                            revealBucket,
                                            onRevealHandled = { revealBucket = null },
                                            downloadLocation = downloadLocation,
                                            onToggleDownloadLocation = onToggleDownloadLocation,
                                            settings = graph.settings,
                                            openSelectionDialog = { songSelectionDialog = it },
                                        )
                                    }
                                    LibraryTab.Playlists -> CompositionLocalProvider(LocalLibraryTabRowSlot provides tabRowSlot) {
                                        PlaylistsTab(store, graph, loaded, coordinator, graph.playHistory) { songSelectionDialog = it }
                                    }
                                    LibraryTab.Songs -> if (loaded.songs.isEmpty()) {
                                        EmptyState(stringResource(Res.string.library_no_songs), onReload = null)
                                    } else {
                                        val songs = sortedSongs
                                        SongList(
                                            songs,
                                            coordinator,
                                            selection = songSelection,
                                            header = {
                                                SortBar(songSortOptions.map { it.label }, songsSort) {
                                                    LibraryChip(stringResource(Res.string.shuffle_all), selected = false, icon = Icons.Default.Shuffle) {
                                                        coordinator.playLocal(songs, songs.indices.random(), shuffle = true)
                                                    }
                                                }
                                            },
                                        )
                                    }
                                    LibraryTab.Artists -> if (loaded.songs.isEmpty()) {
                                        EmptyState(stringResource(Res.string.library_no_artists), onReload = null)
                                    } else {
                                        GroupedList(
                                            loaded.songs,
                                            Icons.Default.Person,
                                            stringResource(Res.string.unknown_artist),
                                            coordinator,
                                            sortId = "artists",
                                            settings = graph.settings,
                                            reveal = revealGroup?.takeIf { it.kind == LibraryGroupKind.Artist },
                                            onRevealHandled = { revealGroup = null },
                                        ) { it.artist }
                                    }
                                    LibraryTab.Albums -> if (loaded.songs.isEmpty()) {
                                        EmptyState(stringResource(Res.string.library_no_albums), onReload = null)
                                    } else {
                                        GroupedList(
                                            loaded.songs,
                                            Icons.Default.Album,
                                            stringResource(Res.string.unknown_album),
                                            coordinator,
                                            sortId = "albums",
                                            settings = graph.settings,
                                            reveal = revealGroup?.takeIf { it.kind == LibraryGroupKind.Album },
                                            onRevealHandled = { revealGroup = null },
                                        ) { it.album }
                                    }
                                    LibraryTab.Genres -> if (loaded.songs.isEmpty()) {
                                        EmptyState(stringResource(Res.string.library_no_genres), onReload = null)
                                    } else {
                                        GroupedList(
                                            loaded.songs,
                                            Icons.Default.Category,
                                            stringResource(Res.string.unknown_genre),
                                            coordinator,
                                            sortId = "genres",
                                            settings = graph.settings,
                                        ) { it.genre }
                                    }
                                }
                            }
                        }
                    }
                    ScanProgressLine(scanController, Modifier.align(Alignment.TopCenter))
                }
            }
        }
    }
}

/** First-open state: nothing indexed yet — just the scan call-to-action. */
@Composable
private fun EmptyLibrary(scan: ScanAction?, controller: ScanController?) {
    Box(Modifier.fillMaxSize()) {
        CenteredBox {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Text(stringResource(Res.string.library_empty), color = MaterialTheme.colorScheme.onSurfaceVariant)
                if (scan == null || controller == null) return@Column
                ScanPill(scan, controller, label = stringResource(Res.string.library_scan_folder))
            }
        }
        ScanProgressLine(controller, Modifier.align(Alignment.TopCenter))
    }
}

/** A running scan's progress, shown over the Library on every tab: a thin indeterminate line, as the
 *  Rust desktop app's. */
@Composable
private fun ScanProgressLine(controller: ScanController?, modifier: Modifier = Modifier) {
    if (controller?.running != true) return
    val label = stringResource(Res.string.library_scanning)
    LinearProgressIndicator(
        modifier = modifier.fillMaxWidth().height(2.dp).semantics { contentDescription = label },
        color = DesignColors.Accent,
        trackColor = Color.Transparent,
        strokeCap = StrokeCap.Butt,
        gapSize = 0.dp,
    )
}

// ---- folders ----

/** Browse the bucket tree: breadcrumb + child folders + this folder's songs (root = orphan items).
 *  The root level carries the "+ Add folder" scan action; rescan is available at every depth and
 *  targets the folder currently open. */
@Composable
private fun FoldersTab(
    store: BetterMediaStore,
    content: LibraryContent,
    coordinator: PlaybackCoordinator,
    scan: ScanAction?,
    rescan: RescanAction?,
    scanController: ScanController?,
    revealBucket: Long?,
    onRevealHandled: () -> Unit,
    downloadLocation: String?,
    onToggleDownloadLocation: ((MediaStoreBucket) -> Unit)?,
    settings: SettingsStore,
    openSelectionDialog: (SongSelectionDialog) -> Unit,
) {
    fun isDownloadLocation(bucket: MediaStoreBucket) =
        downloadLocation != null && bucket.uri.toString() == downloadLocation
    // (id, displayName) instead of the bucket itself so the browse position survives the section
    // leaving composition (saveable): coming back from Discover reopens the same folder.
    var path by rememberSaveable(stateSaver = CrumbPathSaver) { mutableStateOf(listOf<Pair<Long, String>>()) }
    // Until seeded from the setting or a reveal, nothing loads or writes back: root would overwrite the saved folder.
    var pathRestored by rememberSaveable { mutableStateOf(false) }
    NestedBackHandler(enabled = path.isNotEmpty()) { path = path.dropLast(1) }
    val songSelection = remember(path.lastOrNull()?.first) { MultiSelection<Long>() }
    var folders by remember { mutableStateOf<List<MediaStoreBucket>?>(null) }
    var items by remember { mutableStateOf<List<MediaStoreItem>>(emptyList()) }
    val folderListState = rememberLazyListState()
    val folderGridState = rememberLazyGridState()

    // "Show in folder" opens the requested bucket and wins over the saved folder.
    LaunchedEffect(revealBucket) {
        val target = revealBucket
        if (target != null) {
            path = crumbChain(store, target).orEmpty()
            pathRestored = true
            onRevealHandled()
        } else if (!pathRestored) {
            val savedId = settings.flow(AppSettings.libraryFoldersOpen).value.toLongOrNull()
            path = savedId?.let { crumbChain(store, it) }.orEmpty()
            pathRestored = true
        }
    }

    LaunchedEffect(path, pathRestored) {
        if (pathRestored) settings.put(AppSettings.libraryFoldersOpen, path.lastOrNull()?.first?.toString().orEmpty())
    }

    LaunchedEffect(path, content, pathRestored) {
        if (!pathRestored) return@LaunchedEffect
        val currentId = path.lastOrNull()?.first
        if (currentId != null && store.findBucket(currentId) == null) {
            path = emptyList()
            return@LaunchedEffect
        }
        folders = store.childBuckets(currentId).reusing(folders) { it.id }
        items = store.itemsInBucket(currentId).reusing(items) { it.id }
    }

    Column(Modifier.fillMaxSize()) {
        val children = folders
        if (children == null) {
            CenteredBox { CircularProgressIndicator() }
            return@Column
        }
        // Excluded folders show but don't open; the three-dot menu removes a root or excludes/includes
        // a subfolder (each cascades in the store, then the change flow reloads this list).
        val openFolder = { bucket: MediaStoreBucket -> if (!bucket.excluded) path = path + (bucket.id to bucket.displayName) }
        val scope = rememberCoroutineScope()
        val onRemove: (MediaStoreBucket) -> Unit = { b -> scope.launch { store.deleteBucket(b.id) } }
        val onExclude: (MediaStoreBucket) -> Unit = { b -> scope.launch { store.setBucketExcluded(b.id, true) } }
        // Excluding deleted the folder's subfolders and tombstoned its items, so re-including clears
        // the flag and then rescans to bring the contents back (the scan skips the folder until the
        // flag is cleared, so order matters).
        val onInclude: (MediaStoreBucket) -> Unit = { b ->
            scope.launch {
                store.setBucketExcluded(b.id, false)
                if (rescan != null && scanController != null) {
                    scanController.start { onProgress -> rescan(b.uri.toString(), onProgress) }
                }
            }
        }
        val sort = rememberSortState("folders", settings)
        val sortedFolders by remember(children, sort) { derivedStateOf { sort.sort(children, folderSortOptions) } }
        // While selecting, folders stay in place but don't open: that would end the selection.
        val foldersInert = songSelection.active
        val sortedItems by remember(items, sort) { derivedStateOf { sort.sort(items, songSortOptions) } }
        val currentSortedItems by rememberUpdatedState(sortedItems)
        val songIds = remember(sortedItems) { sortedItems.map { it.id } }
        // Keyed on membership: a re-sort keeps what Select all restores.
        val songIdSet = remember(items) { items.mapTo(HashSet()) { it.id } }
        LaunchedEffect(songIdSet) {
            songSelection.retain(songIdSet)
            songSelection.forgetSelectAll()
        }
        val canDelete = LocalSongActions.current?.canDelete == true
        ReplaceAppBar(enabled = songSelection.active, slot = LocalLibraryTabRowSlot.current) {
            SongSelectionBar(
                songSelection,
                sortedItems,
                coordinator,
                onAddToPlaylist = { selected -> openSelectionDialog(SongSelectionDialog.AddToPlaylist(selected, songSelection::end)) },
                onDelete = if (canDelete) {
                    { selected ->
                        val targets = selected.associateBy { it.id }
                        openSelectionDialog(SongSelectionDialog.Delete(targets) { songSelection.endRemoving(targets.keys) })
                    }
                } else {
                    null
                },
            )
        }
        val folderId = path.lastOrNull()?.first
        val scopedRescan: ScanAction? = rescan?.let { action ->
            { onProgress ->
                val uri = folderId?.let { store.findBucket(it)?.uri?.toString() }
                action(uri, onProgress)
            }
        }
        val hasContent = children.isNotEmpty() || items.isNotEmpty()
        // The scan/sort toolbar scrolls away with the content (only the app bar and tab row stay
        // pinned). At root the left side holds add-folder + rescan; in a subfolder the breadcrumb
        // takes add-folder's place and rescan stays, targeting the open folder.
        val header: @Composable () -> Unit = {
            if (path.isEmpty()) {
                if (scan != null || scopedRescan != null || hasContent) {
                    FoldersToolbar(
                        scan = scan,
                        rescan = scopedRescan,
                        scanController = scanController,
                        sort = if (hasContent) sort else null,
                        sortLabels = folderSortOptions.map { it.label },
                    )
                }
            } else {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(end = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    // fill=false: a short trail shrinks so the icon hugs the last crumb; a long one scrolls.
                    Row(
                        modifier = Modifier.weight(1f),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Breadcrumb(
                            path.map { it.second },
                            Modifier.weight(1f, fill = false),
                        ) { depth -> path = path.take(depth) }
                        if (scopedRescan != null && scanController != null) {
                            RescanButton(scopedRescan, scanController)
                        }
                    }
                    SortControl(folderSortOptions.map { it.label }, sort)
                }
            }
        }
        TrackScroll { folderListState.canScrollBackward || folderGridState.canScrollBackward }
        if (path.isEmpty() && children.isEmpty() && items.isEmpty()) {
            EmptyLibrary(scan, scanController)
        } else if (children.isEmpty() && items.isEmpty()) {
            header()
            Text(
                stringResource(Res.string.library_empty_folder),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(16.dp),
            )
        } else {
            BoxWithConstraints(Modifier.fillMaxSize()) {
                // Large screens: folders as an album-card grid (max-width cards), this folder's songs
                // as a wider list below them (see design/final/library.html). Songs are min-width
                // sized — full-width when tight, splitting as the screen grows — and rendered as
                // full-width weighted rows so they stay gap-free whatever the folder column count.
                val layoutWidth = railStableWidth(maxWidth)
                val asGrid = layoutWidth >= LibraryGridMinWidth
                // Items ahead of the songs: the header, then one per folder.
                val songsStart = 1 + sortedFolders.size
                MultiSelectionEffects(songSelection, songIds) { index ->
                    if (asGrid) {
                        val item = songsStart + index / librarySongColumns(layoutWidth)
                        if (folderGridState.layoutInfo.visibleItemsInfo.none { it.index == item }) folderGridState.scrollToItem(item)
                    } else if (folderListState.layoutInfo.visibleItemsInfo.none { it.index == songsStart + index }) {
                        folderListState.scrollToItem(songsStart + index)
                    }
                }
                if (asGrid) {
                    val columns = libraryGridColumns(layoutWidth)
                    val songsPerRow = librarySongColumns(layoutWidth)
                    LazyVerticalGrid(
                        columns = GridCells.Fixed(columns),
                        modifier = Modifier.fillMaxSize().itemList(),
                        contentPadding = PaddingValues(start = LibraryGridPadding, end = LibraryGridPadding, top = 4.dp, bottom = 4.dp + LocalMiniPlayerInset.current),
                        state = folderGridState,
                    ) {
                        item(span = { GridItemSpan(maxLineSpan) }) { Box(Modifier.bleedGridPadding()) { header() } }
                        items(sortedFolders, key = { "b${it.id}" }) { bucket ->
                            LibraryGridCard(
                                icon = Icons.Default.Folder,
                                artUrl = null,
                                title = bucket.displayName,
                                subtitle = stringResource(Res.string.library_folder),
                                dimmed = bucket.excluded || foldersInert,
                                marked = isDownloadLocation(bucket),
                                menu = if (foldersInert) {
                                    null
                                } else {
                                    folderActions(bucket, onRemove, onExclude, onInclude, isDownloadLocation(bucket), onToggleDownloadLocation)
                                },
                            ) { openFolder(bucket) }
                        }
                        // Full-span rows break the flow onto a fresh line below the folders.
                        items(
                            sortedItems.indices.chunked(songsPerRow),
                            key = { sortedItems[it.first()].id },
                            span = { GridItemSpan(maxLineSpan) },
                        ) { group ->
                            Row(Modifier.bleedGridPadding()) {
                                group.forEach { i ->
                                    Box(Modifier.weight(1f)) {
                                        SongRow(sortedItems[i], coordinator, songSelection) { coordinator.playLocal(currentSortedItems, i) }
                                    }
                                }
                                repeat(songsPerRow - group.size) { Spacer(Modifier.weight(1f)) }
                            }
                        }
                    }
                } else {
                    LazyColumn(Modifier.fillMaxSize().itemList(), state = folderListState, contentPadding = PaddingValues(bottom = LocalMiniPlayerInset.current)) {
                        item { header() }
                        items(sortedFolders, key = { "b${it.id}" }) { bucket ->
                            FolderRow(
                                bucket,
                                folderActions(bucket, onRemove, onExclude, onInclude, isDownloadLocation(bucket), onToggleDownloadLocation),
                                isDownloadLocation = isDownloadLocation(bucket),
                                inert = foldersInert,
                            ) { openFolder(bucket) }
                        }
                        itemsIndexed(sortedItems, key = { _, s -> s.id }) { index, song ->
                            SongRow(song, coordinator, songSelection) { coordinator.playLocal(currentSortedItems, index) }
                        }
                    }
                }
            }
        }
    }
}

/** The width at/above which the Library's browse grids appear (below it, a single-column list). The
 *  Library sets its own breakpoint rather than borrowing the Discover video feed's. */
internal val LibraryGridMinWidth = 480.dp

/** A library grid's side padding; with a card's own 6dp it puts card content on the 16dp inset. */
internal val LibraryGridPadding = 10.dp

/** Full width plus [LibraryGridPadding] on each side, for a full-span grid row that carries its own 16dp inset. */
private fun Modifier.bleedGridPadding(): Modifier = layout { measurable, constraints ->
    val bleed = LibraryGridPadding.roundToPx()
    val placeable = measurable.measure(constraints.offset(horizontal = 2 * bleed))
    layout(constraints.maxWidth, placeable.height) { placeable.place(-bleed, 0) }
}

/** The fixed height of a tab's sub-toolbar band — the sort/scan/breadcrumb toolbar and the drill-down
 *  back-row all use it, with their content vertically centered, so any element's center sits at the
 *  same Y whether you're at the list level or the detail level (nothing jumps on drill-in). Fixed
 *  rather than wrap-content because the pill / chip / icon-button children have slightly different
 *  intrinsic heights. */
internal val LibrarySubToolbarHeight = 40.dp

/** Library grids size cards by a MAXIMUM width, not an adaptive minimum: the fewest columns that
 *  keep every card ≤ this width, so cards shrink toward the next column instead of ballooning toward
 *  double the minimum, and the column count climbs one at a time (no 2→4 jump). */
private val LibraryCardMaxWidth = 176.dp

private fun libraryGridColumns(width: androidx.compose.ui.unit.Dp): Int {
    val avail = (width - 20.dp).coerceAtLeast(0.dp) // the grid's 10dp side padding
    return kotlin.math.ceil(avail / LibraryCardMaxWidth).toInt().coerceAtLeast(2)
}

/** A song row wants a comfortable list width (thumb + title + artist), so — unlike the cards — it's
 *  sized by a MINIMUM width: fit as many songs a row as keep each at least this wide, dropping to a
 *  single full-width song when there's only room for one, rather than cramming two narrow ones. So
 *  at the tightest grid (3 folder columns) a song is full width, then splits as the screen grows. */
private val LibrarySongMinWidth = 360.dp

internal fun librarySongColumns(width: androidx.compose.ui.unit.Dp): Int {
    val avail = (width - 20.dp).coerceAtLeast(0.dp)
    return (avail / LibrarySongMinWidth).toInt().coerceAtLeast(1)
}

// ---- per-tab sort options (label order is shared where two lists sort together) ----

/** Songs, and the songs shown in the Folders tab: name / date added / audio-before-video / track number. */
private val songSortOptions = listOf(
    SortOption<MediaStoreItem>(Res.string.sort_name, compareBy { it.title.lowercase() }),
    SortOption(Res.string.sort_date_added, compareBy { it.dateAdded }),
    SortOption(Res.string.sort_type, compareBy({ if (it.videoCodec != null) 1 else 0 }, { it.title.lowercase() })),
    SortOption(Res.string.sort_track_number, compareBy({ it.trackNumber == null }, { it.trackNumber }, { it.title.lowercase() })),
)

/** Folders in the Folders tab — Name / date added, sharing the tab's one sort control with the
 *  folder's songs ([songSortOptions]). Its label order is the prefix of [songSortOptions], so the
 *  shared index stays valid for both; folders have no Type distinction, so Type is left off here
 *  (the control never offers an index past date-added). */
private val folderSortOptions = listOf(
    SortOption<MediaStoreBucket>(Res.string.sort_name, compareBy { it.displayName.lowercase() }),
    SortOption(Res.string.sort_date_added, compareBy { it.createdAt }),
)

/** Playlist browse rows (playlist + its song count). */
private val playlistSortOptions = listOf(
    SortOption<Pair<Playlist, Int>>(Res.string.sort_name, compareBy { it.first.name.lowercase() }),
    SortOption(Res.string.sort_date_created, compareBy { it.first.createdAt }),
)

/** The songs inside a USER playlist: the playlist's own order (default; [PLAYLIST_MANUAL_SORT], set in
 *  the arrange dialog), by when they were added, or by name. The system playlists (Recent play /
 *  Recently added / Top tracks) keep their intrinsic order and offer no sort. */
private val playlistSongSortOptions = listOf(
    SortOption<PlaylistItemDetail>(Res.string.sort_last_added, compareBy { it.addedAt }),
    SortOption(Res.string.sort_name, compareBy { it.mediaItem.title.lowercase() }),
    SortOption(Res.string.sort_manual, { _, _ -> 0 }, directional = false),
)

/** Last, so the indices 4.0.10 persisted under "playlist.songs" keep their meaning. */
private const val PLAYLIST_MANUAL_SORT = 2

/** Artist / album / genre groups (name + member songs); "date created" = the group's earliest add. */
private val groupSortOptions = listOf(
    SortOption<Pair<String, List<MediaStoreItem>>>(Res.string.sort_name, compareBy { it.first.lowercase() }),
    SortOption(Res.string.sort_date_created, compareBy { it.second.minOfOrNull { m -> m.createdAt } ?: 0L }),
)

/** The crumb path from a root down to [bucketId], or null when it or any ancestor is gone. */
private suspend fun crumbChain(store: BetterMediaStore, bucketId: Long): List<Pair<Long, String>>? {
    val chain = mutableListOf<Pair<Long, String>>()
    var id: Long? = bucketId
    while (id != null) {
        val bucket = store.findBucket(id) ?: return null
        chain.add(0, bucket.id to bucket.displayName)
        id = bucket.parentId
    }
    return chain
}

/** Saves the folder browse path as a flat [id, name, id, name, …] list. */
private val CrumbPathSaver = listSaver<List<Pair<Long, String>>, Any>(
    save = { path -> path.flatMap { (id, name) -> listOf(id, name) } },
    restore = { flat -> flat.chunked(2).map { (id, name) -> id as Long to name as String } },
)

/** `Library › root › sub` — every crumb but the last navigates back up to it. */
@Composable
internal fun Breadcrumb(
    path: List<String>,
    modifier: Modifier = Modifier.fillMaxWidth(),
    onNavigate: (depth: Int) -> Unit,
) {
    val scrollState = rememberScrollState()
    // Keep the deepest crumb (where you are) visible as the trail grows past the edge.
    LaunchedEffect(path.size) { scrollState.animateScrollTo(scrollState.maxValue) }
    Row(
        modifier
            .horizontalWheelScroll(scrollState)
            .horizontalScroll(scrollState)
            .padding(start = 16.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CrumbText(stringResource(Res.string.library_crumb_root), last = path.isEmpty()) { onNavigate(0) }
        path.forEachIndexed { i, name ->
            Icon(
                Icons.AutoMirrored.Filled.KeyboardArrowRight,
                null,
                Modifier.size(16.dp),
                tint = DesignColors.InkFaint,
            )
            CrumbText(name, last = i == path.lastIndex) { onNavigate(i + 1) }
        }
    }
}

@Composable
private fun CrumbText(label: String, last: Boolean, onClick: () -> Unit) {
    Text(
        label,
        style = TextStyle(
            fontSize = 12.5.sp,
            fontWeight = if (last) FontWeight.Bold else FontWeight.Medium,
            color = if (last) DesignColors.Ink else DesignColors.InkSoft,
        ),
        maxLines = 1,
        modifier = Modifier
            .focusClip(RoundedCornerShape(6.dp))
            .clickable(enabled = !last, onClick = onClick)
            .padding(horizontal = 4.dp, vertical = 4.dp),
    )
}

@Composable
private fun FolderRow(
    bucket: MediaStoreBucket,
    menu: ItemActions,
    isDownloadLocation: Boolean,
    inert: Boolean = false,
    onOpen: () -> Unit,
) {
    val contentAlpha = if (bucket.excluded || inert) 0.4f else 1f
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(enabled = !bucket.excluded && !inert, onClick = onOpen)
            .padding(start = 16.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(Modifier.alpha(contentAlpha)) { LibraryThumb(Icons.Default.Folder, badge = null) }
        Column(Modifier.weight(1f).alpha(contentAlpha)) {
            Text(bucket.displayName, style = ListTitleStyle, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(stringResource(Res.string.library_folder), style = ListSubStyle, modifier = Modifier.padding(top = 4.dp))
        }
        if (isDownloadLocation) {
            Icon(
                Icons.Default.Download,
                contentDescription = null,
                tint = DesignColors.Accent,
                modifier = Modifier.padding(top = 10.dp).size(18.dp).spokenAs(stringResource(Res.string.menu_download_location)),
            )
        }
        if (inert) {
            // Holds the ⋮'s width so the row's text doesn't reflow.
            Spacer(Modifier.width(MoreMenuHitSize))
        } else {
            MoreMenu(menu, Modifier.padding(top = 2.dp), inFocusableItem = !bucket.excluded)
        }
    }
}

/** The folder-row overflow menu: a root folder offers Remove (un-add it); a subfolder offers Exclude,
 *  or Include when it's already excluded; any included folder can be toggled as the download location. */
@Composable
private fun folderActions(
    bucket: MediaStoreBucket,
    onRemove: (MediaStoreBucket) -> Unit,
    onExclude: (MediaStoreBucket) -> Unit,
    onInclude: (MediaStoreBucket) -> Unit,
    isDownloadLocation: Boolean,
    onToggleDownloadLocation: ((MediaStoreBucket) -> Unit)?,
): ItemActions {
    val remove = stringResource(Res.string.menu_remove_folder)
    val exclude = stringResource(Res.string.menu_exclude_folder)
    val include = stringResource(Res.string.menu_include_folder)
    val downloadLocation = stringResource(Res.string.menu_download_location)
    val revealInFileManager = LocalRevealInFileManager.current
    val revealInFileManagerLabel = revealInFileManager?.let { stringResource(it.label) }
    return ItemActions(
        buildList {
            when {
                bucket.parentId == null -> add(remove to { onRemove(bucket) })
                bucket.excluded -> add(include to { onInclude(bucket) })
                else -> add(exclude to { onExclude(bucket) })
            }
            if (onToggleDownloadLocation != null && !bucket.excluded) {
                add(downloadLocation to { onToggleDownloadLocation(bucket) })
            }
            if (revealInFileManager != null && revealInFileManagerLabel != null) {
                add(revealInFileManagerLabel to { revealInFileManager.reveal(bucket.uri.toString()) })
            }
        },
        checked = if (isDownloadLocation) setOf(downloadLocation) else emptySet(),
    )
}

private val MediaStoreBucket.displayName: String get() = aliasName?.takeIf(String::isNotBlank) ?: name

/** The irreversible-delete gate: names the file, says it cannot be undone, and runs [delete] only
 *  on explicit confirm. A failed delete keeps the dialog open with the error (the row stays — the
 *  store is only touched after the file is gone). */
@Composable
internal fun DeleteFromDiskDialog(
    item: MediaStoreItem,
    onDismiss: () -> Unit,
    log: Logger?,
    delete: suspend () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var busy by remember(item) { mutableStateOf(false) }
    var errorCode by remember(item) { mutableStateOf<String?>(null) }
    val dismiss = { if (!busy) onDismiss() }
    ElevatedBarDialog(
        title = stringResource(Res.string.delete_from_disk_title),
        onDismiss = dismiss,
        canScrollBackward = false,
        canScrollForward = false,
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel), enabled = !busy, onClick = dismiss)
            TextButton(
                enabled = !busy,
                onClick = {
                    busy = true
                    errorCode = null
                    scope.launch {
                        try {
                            delete()
                            onDismiss()
                        } catch (c: kotlinx.coroutines.CancellationException) {
                            throw c
                        } catch (t: Throwable) {
                            val code = t.errorCode()
                            if (code == null) {
                                log?.captureError(t, "delete from disk failed")
                            } else {
                                log?.log(Logger.Level.WARN, "delete from disk failed", t)
                            }
                            errorCode = code ?: "E50008"
                        } finally {
                            busy = false
                        }
                    }
                },
            ) { Text(stringResource(Res.string.delete_from_disk_confirm), color = MaterialTheme.colorScheme.error) }
        },
    ) {
        Column(Modifier.padding(horizontal = 24.dp, vertical = 16.dp)) {
            Text(
                stringResource(Res.string.delete_from_disk_message, item.title),
                style = TextStyle(fontSize = 14.sp, color = DesignColors.Ink),
            )
            errorCode?.let {
                Text(
                    errorMessage(it),
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.padding(top = 8.dp),
                )
            }
        }
    }
}

// ---- playlists ----

// Sentinel ids for the computed "system" playlists — they aren't rows in the store, so they use
// negative ids that AUTOINCREMENT user playlists (always positive) never collide with.
private const val SMART_RECENT_PLAY = -1L
private const val SMART_RECENTLY_ADDED = -2L
private const val SMART_TOP_TRACKS = -3L

private const val RECENTLY_ADDED_LIMIT = 50

/** The Recently added system playlist: the newest [RECENTLY_ADDED_LIMIT] songs by [MediaStoreItem.dateAdded]. */
fun recentlyAddedSongs(songs: List<MediaStoreItem>): List<MediaStoreItem> =
    songs.sortedByDescending { it.dateAdded }.take(RECENTLY_ADDED_LIMIT)

/** One row in the Playlists list: either a computed system playlist or a user-created one. */
private sealed interface PlaylistEntry {
    val id: Long
}

private data class SmartEntry(
    override val id: Long,
    val labelRes: StringResource,
    val descRes: StringResource,
    val icon: ImageVector,
) : PlaylistEntry

private data class UserEntry(val playlist: Playlist, val count: Int, val artUrl: String?) : PlaylistEntry {
    override val id get() = playlist.id
}

/** The system playlists, pinned above the user playlists in this fixed order. */
private val smartPlaylists = listOf(
    SmartEntry(SMART_RECENT_PLAY, Res.string.playlist_recent_play, Res.string.playlist_recent_play_desc, Icons.Default.History),
    SmartEntry(SMART_RECENTLY_ADDED, Res.string.playlist_recently_added, Res.string.playlist_recently_added_desc, Icons.Default.NewReleases),
    SmartEntry(SMART_TOP_TRACKS, Res.string.playlist_top_tracks, Res.string.playlist_top_tracks_desc, Icons.Default.Whatshot),
)

@Composable
private fun PlaylistsTab(
    store: BetterMediaStore,
    graph: AppGraph,
    content: LibraryContent,
    coordinator: PlaybackCoordinator,
    playHistory: PlayHistoryStore?,
    openSelectionDialog: (SongSelectionDialog) -> Unit,
) {
    // (id, name) — saveable, so the opened playlist survives the tab leaving composition. Negative ids
    // are the system playlists; the name is the resolved display title.
    var selected by rememberSaveable(stateSaver = OpenPlaylistSaver) { mutableStateOf<Pair<Long, String>?>(null) }
    NestedBackHandler(enabled = selected != null) { selected = null }
    val playlistSelection = remember(selected?.first) { MultiSelection<Long>() }
    var userLists by remember { mutableStateOf<List<Pair<Playlist, Int>>?>(null) }
    // Each user playlist's thumbnail: the art of its most recently added song that has artwork.
    var userArt by remember { mutableStateOf<Map<Long, String?>>(emptyMap()) }
    // A system playlist's songs (intrinsic order, no sort); a user playlist's ordered membership,
    // kept as PlaylistItemDetail so it can be sorted by addedAt as well as by title.
    var systemSongs by remember { mutableStateOf<List<MediaStoreItem>?>(null) }
    var userItems by remember { mutableStateOf<List<PlaylistItemDetail>?>(null) }
    val playlistSongSort = rememberSortState("playlist.songs", graph.settings, defaultIndex = PLAYLIST_MANUAL_SORT)
    // Create/rename/delete don't emit itemsChanges, so the outer content tick won't reload the list —
    // bump this after any playlist mutation to reload playlists() + counts.
    var refreshTick by remember { mutableStateOf(0) }
    val scope = rememberCoroutineScope()
    // One list + one grid for BOTH levels (list of playlists / a playlist's songs). Because the same
    // container is reused across the drill-in, only the header + rows change — the list never remounts,
    // so opening a playlist doesn't jump. This mirrors how the Folders tab reuses one list root→subfolder.
    val listState = rememberLazyListState()
    val gridState = rememberLazyGridState()

    LaunchedEffect(content, refreshTick) {
        val loaded = store.playlists().map { it to store.playlistItemDetails(it.id) }
        userArt = loaded.associate { (playlist, details) ->
            playlist.id to details.sortedByDescending { it.addedAt }.firstOrNull { hasArtSource(it.mediaItem) }?.let { localArtUrl(it.mediaItem) }
        }
        userLists = loaded.map { (playlist, details) -> playlist to details.size }
    }
    // The opened playlist's songs. System lists are one-shot queries (re-run when the library changes);
    // a user playlist reads its live membership so add/remove/reorder reflect at once. We DON'T clear
    // the previous list first — it stays until the new one lands (Folders-style), so drilling in
    // doesn't flash empty then reflow.
    LaunchedEffect(selected?.first, content, playHistory) {
        val id = selected?.first ?: return@LaunchedEffect
        if (id > 0) {
            // Item changes too: a member queued by video id resolves (appears) once its download lands.
            merge(store.playlistChanges(id).map { }, store.itemsChanges()).collect { userItems = store.playlistItemDetails(id) }
            return@LaunchedEffect
        }
        if (id == SMART_RECENTLY_ADDED) {
            systemSongs = withContext(Dispatchers.Default) { recentlyAddedSongs(content.songs) }
            return@LaunchedEffect
        }
        val history = playHistory
        if (history == null) {
            systemSongs = emptyList()
            return@LaunchedEffect
        }
        history.changes.onStart { emit(Unit) }.collect {
            val codes = when (id) {
                SMART_RECENT_PLAY -> history.localRecent()
                SMART_TOP_TRACKS -> history.localTopChart()
                else -> emptyList()
            }
            systemSongs = mediaItemsByPlayHistoryCodes(content.songs, codes)
        }
    }

    // Create / rename / delete dialogs (user playlists only).
    var showCreate by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf<Playlist?>(null) }
    var deleting by remember { mutableStateOf<Playlist?>(null) }
    var arranging by remember { mutableStateOf(false) }
    if (showCreate) {
        PlaylistNameDialog(
            title = stringResource(Res.string.playlist_create_title),
            confirmLabel = stringResource(Res.string.playlist_create_confirm),
            initial = "",
            existingNames = userLists.orEmpty().map { it.first.name },
            onDismiss = { showCreate = false },
            onConfirm = { name -> store.createPlaylist(name); refreshTick++ },
        )
    }
    renaming?.let { pl ->
        PlaylistNameDialog(
            title = stringResource(Res.string.playlist_rename_title),
            confirmLabel = stringResource(Res.string.playlist_rename_confirm),
            initial = pl.name,
            // The playlist's own current name isn't a collision (renaming with no change / just casing).
            existingNames = userLists.orEmpty().map { it.first.name }.filter { !it.equals(pl.name, ignoreCase = true) },
            onDismiss = { renaming = null },
            onConfirm = { name -> store.renamePlaylist(pl.id, name); refreshTick++ },
        )
    }
    deleting?.let { pl ->
        DeletePlaylistDialog(
            pl.name,
            onDismiss = { deleting = null },
            delete = {
                store.deletePlaylist(pl.id)
                if (selected?.first == pl.id) selected = null
                refreshTick++
            },
        )
    }

    val transfer = rememberPlaylistTransferState(store, graph) { refreshTick++ }
    PlaylistTransferDialogs(transfer, userPlaylistCount = userLists.orEmpty().size)
    val transferMenu = playlistTransferMenu(transfer, hasUserPlaylists = !userLists.isNullOrEmpty())
    val showEmptyHint = userLists?.isEmpty() == true && (transfer.canImport || transfer.canRestore)

    val open = selected
    val isUser = open != null && open.first > 0
    val sort = rememberSortState("playlists", graph.settings)
    // Level content: system playlists (shown at once) + user playlists at the list level; the opened
    // playlist's songs at the detail level (user playlists sorted by the detail sort control).
    val entries: List<PlaylistEntry> =
        if (open != null) {
            emptyList()
        } else {
            smartPlaylists + (userLists?.let { sort.sort(it, playlistSortOptions).map { p -> UserEntry(p.first, p.second, userArt[p.first.id]) } } ?: emptyList())
        }
    val songs: List<MediaStoreItem> = when {
        open == null -> emptyList()
        isUser -> playlistSongSort.sort(userItems.orEmpty(), playlistSongSortOptions).map { it.mediaItem }
        else -> systemSongs.orEmpty()
    }
    // The first item is always the header — the list-level toolbar, or the drill-down back-row. Both
    // use the same row padding/height, so it stays put across the drill-in. A user playlist carries a
    // sort control at the same end position as the list-level toolbar's (system playlists carry none).
    val header: @Composable () -> Unit = {
        if (open == null) {
            PlaylistsToolbar(sort, transferMenu) { showCreate = true }
        } else {
            DrillDownHeader(
                open.second,
                onBack = { selected = null },
                trailing = {
                    if (songs.isNotEmpty()) ShuffleAllButton(songs, coordinator)
                    if (isUser) {
                        SortControl(
                            playlistSongSortOptions.map { it.label },
                            playlistSongSort,
                            manualIndex = PLAYLIST_MANUAL_SORT,
                            onArrange = { arranging = true },
                        )
                    }
                },
            )
        }
    }
    if (arranging && open != null && isUser) {
        ArrangePlaylistDialog(store, open.first, userItems.orEmpty(), graph.logger, onDismiss = { arranging = false })
    }
    // A user playlist offers "Remove from playlist" on each song row; Top tracks offers "Remove"
    // (drops the watch-time row). Other system lists and the playlist index have neither.
    val snackbar = LocalSnackbar.current
    val currentUserItems by rememberUpdatedState(userItems)
    val removeFromPlaylist: ((List<MediaStoreItem>) -> Unit)? = remember(open?.first, snackbar) {
        val id = open?.first
        if (id != null && id > 0) {
            { songs: List<MediaStoreItem> ->
                val ids = songs.mapTo(HashSet()) { it.id }
                // The rows' own codes: a file's current code moves once a rescan tags it with a video id.
                val codes = currentUserItems.orEmpty().filter { it.mediaItem.id in ids }.map { it.code }
                removeFromLocalPlaylist(graph, store, id, codes, snackbar)
            }
        } else {
            null
        }
    }
    val removeSongFromPlaylist: ((MediaStoreItem) -> Unit)? = remember(removeFromPlaylist) {
        removeFromPlaylist?.let { remove -> { song: MediaStoreItem -> remove(listOf(song)) } }
    }
    val songIds = songs.map { it.id }
    // Keyed on membership: a re-sort or rearrange keeps what Select all restores.
    val songIdSet = songIds.toSet()
    LaunchedEffect(songIdSet) {
        playlistSelection.retain(songIdSet)
        playlistSelection.forgetSelectAll()
    }
    val selection = playlistSelection.takeIf { isUser }
    val canDelete = LocalSongActions.current?.canDelete == true
    var confirmingRemove by remember(playlistSelection) { mutableStateOf<List<MediaStoreItem>?>(null) }
    confirmingRemove?.let { doomed ->
        RemoveFromPlaylistDialog(
            doomed.size,
            onDismiss = { confirmingRemove = null },
            onConfirm = {
                confirmingRemove = null
                // The selection ends as the removed rows leave the list, so focus never returns to one of them.
                removeFromPlaylist?.invoke(doomed)
            },
        )
    }
    ReplaceAppBar(enabled = selection?.active == true, slot = LocalLibraryTabRowSlot.current) {
        PlaylistSelectionBar(
            playlistSelection,
            songs,
            coordinator,
            onRemoveFromPlaylist = { selected -> confirmingRemove = selected },
            onDelete = if (canDelete) {
                { selected ->
                    val targets = selected.associateBy { it.id }
                    openSelectionDialog(SongSelectionDialog.Delete(targets) { playlistSelection.endRemoving(targets.keys) })
                }
            } else {
                null
            },
            onAddToPlaylist = { selected -> openSelectionDialog(SongSelectionDialog.AddToPlaylist(selected, playlistSelection::end)) },
        )
    }
    val removeFromPlayHistory: ((MediaStoreItem) -> Unit)? = remember(open?.first, playHistory) {
        val history = playHistory
        if (open?.first == SMART_TOP_TRACKS && history != null) {
            { song: MediaStoreItem -> scope.launch { history.deleteLocal(song.playlistCode) } }
        } else {
            null
        }
    }

    TrackScroll { listState.canScrollBackward || gridState.canScrollBackward }
    CompositionLocalProvider(
        LocalPlaylistRemove provides removeSongFromPlaylist,
        LocalRemoveFromPlayHistory provides removeFromPlayHistory,
    ) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val layoutWidth = railStableWidth(maxWidth)
            val asGrid = layoutWidth >= LibraryGridMinWidth
            if (selection != null) {
                MultiSelectionEffects(selection, songIds) { index ->
                    if (asGrid) {
                        val item = index / librarySongColumns(layoutWidth) + 1
                        if (gridState.layoutInfo.visibleItemsInfo.none { it.index == item }) gridState.scrollToItem(item)
                    } else if (listState.layoutInfo.visibleItemsInfo.none { it.index == index + 1 }) {
                        listState.scrollToItem(index + 1)
                    }
                }
            }
            if (asGrid) {
                LazyVerticalGrid(
                    columns = GridCells.Fixed(libraryGridColumns(layoutWidth)),
                    modifier = Modifier.fillMaxSize().itemList(),
                    contentPadding = PaddingValues(start = LibraryGridPadding, end = LibraryGridPadding, top = 4.dp, bottom = 4.dp + LocalMiniPlayerInset.current),
                    state = gridState,
                ) {
                    item(span = { GridItemSpan(maxLineSpan) }) { Box(Modifier.bleedGridPadding()) { header() } }
                    if (open == null) {
                        items(entries, key = { it.id }) { entry ->
                            PlaylistCard(entry, onOpen = { selected = it }, onRename = { renaming = it }, onDelete = { deleting = it })
                        }
                        if (showEmptyHint) item("empty", span = { GridItemSpan(maxLineSpan) }) { NoPlaylistsHint(transfer) }
                    } else {
                        val perRow = librarySongColumns(layoutWidth)
                        items(
                            songs.indices.chunked(perRow),
                            key = { songs[it.first()].id },
                            span = { GridItemSpan(maxLineSpan) },
                        ) { group ->
                            Row(Modifier.bleedGridPadding()) {
                                group.forEach { i -> Box(Modifier.weight(1f)) { SongRow(songs[i], coordinator, selection) { coordinator.playLocal(songs, i) } } }
                                repeat(perRow - group.size) { Spacer(Modifier.weight(1f)) }
                            }
                        }
                    }
                }
            } else {
                LazyColumn(Modifier.fillMaxSize().itemList(), state = listState, contentPadding = PaddingValues(bottom = LocalMiniPlayerInset.current)) {
                    item { header() }
                    if (open == null) {
                        items(entries, key = { it.id }) { entry ->
                            PlaylistRow(entry, onOpen = { selected = it }, onRename = { renaming = it }, onDelete = { deleting = it })
                        }
                        if (showEmptyHint) item("empty") { NoPlaylistsHint(transfer) }
                    } else {
                        itemsIndexed(songs, key = { _, s -> s.id }) { i, song ->
                            SongRow(song, coordinator, selection) { coordinator.playLocal(songs, i) }
                        }
                    }
                }
            }
        }
    }
}

/** On the process scope: leaving the Library must not drop a confirmed removal. */
private fun removeFromLocalPlaylist(
    graph: AppGraph,
    store: BetterMediaStore,
    playlistId: Long,
    codes: List<String>,
    snackbar: (String) -> Unit,
) {
    graph.processScope.launch {
        try {
            store.removeCodesFromPlaylist(playlistId, codes)
        } catch (cancel: CancellationException) {
            throw cancel
        } catch (failure: Exception) {
            val wrapped = TechnicalException("E50014", "removing songs from a playlist failed", cause = failure)
            graph.logger?.fork("library", mapOf("playlist" to playlistId.toString()))?.captureError(wrapped)
            snackbar(errorText(wrapped.errorCode() ?: "E50014").load())
        }
    }
}

/** A playlist entry as a list row (phone widths). */
@Composable
private fun PlaylistRow(
    entry: PlaylistEntry,
    onOpen: (Pair<Long, String>) -> Unit,
    onRename: (Playlist) -> Unit,
    onDelete: (Playlist) -> Unit,
) {
    val (title, sub, icon) = playlistDisplay(entry)
    val actions = (entry as? UserEntry)?.let {
        playlistActions(it.playlist, onRename = { onRename(it.playlist) }, onDelete = { onDelete(it.playlist) })
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable { onOpen(entry.id to title) }
            .padding(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.Top,
    ) {
        LibraryThumb(
            icon,
            badge = (entry as? UserEntry)?.count?.toString(),
            artUrl = (entry as? UserEntry)?.artUrl,
            modifier = Modifier.a11ySilent(),
        )
        Column(Modifier.weight(1f)) {
            Text(title, style = ListTitleStyle, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(sub, style = ListSubStyle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp))
        }
        if (actions != null && actions.entries.isNotEmpty()) MoreMenu(actions, Modifier.padding(top = 2.dp))
    }
}

/** A playlist entry as a grid card (wide widths). */
@Composable
private fun PlaylistCard(
    entry: PlaylistEntry,
    onOpen: (Pair<Long, String>) -> Unit,
    onRename: (Playlist) -> Unit,
    onDelete: (Playlist) -> Unit,
) {
    val (title, sub, icon) = playlistDisplay(entry)
    val actions = (entry as? UserEntry)?.let {
        playlistActions(it.playlist, onRename = { onRename(it.playlist) }, onDelete = { onDelete(it.playlist) })
    }?.takeIf { it.entries.isNotEmpty() }
    LibraryGridCard(icon = icon, artUrl = (entry as? UserEntry)?.artUrl, title = title, subtitle = sub, menu = actions) { onOpen(entry.id to title) }
}

/** A playlist row's (title, subtitle, icon): a system playlist shows its description, a user playlist
 *  its song count. */
@Composable
private fun playlistDisplay(entry: PlaylistEntry): Triple<String, String, ImageVector> = when (entry) {
    is SmartEntry -> Triple(stringResource(entry.labelRes), stringResource(entry.descRes), entry.icon)
    is UserEntry -> Triple(
        entry.playlist.name,
        pluralStringResource(Res.plurals.n_songs, entry.count, entry.count),
        Icons.AutoMirrored.Filled.PlaylistPlay,
    )
}

/** The user-playlist overflow menu: Create station where ymix is on, rename, delete. A system playlist has none. */
@Composable
private fun playlistActions(playlist: Playlist, onRename: () -> Unit, onDelete: () -> Unit): ItemActions {
    val stationCreator = LocalStationCreator.current
    val createStation = stringResource(Res.string.ymix_create_station)
    val rename = stringResource(Res.string.menu_rename)
    val delete = stringResource(Res.string.menu_delete_playlist)
    return ItemActions(listOfNotNull(stationCreator?.let { creator -> createStation to { creator.fromLibrary(playlist) } }, rename to onRename, delete to onDelete))
}

/** The Playlists toolbar: the "+ New playlist" pill on the left, the sort control and [menu] on the right. */
@Composable
private fun PlaylistsToolbar(sort: SortState, menu: ItemActions?, onCreate: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().height(LibrarySubToolbarHeight).padding(start = 16.dp, end = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        LibraryChip(stringResource(Res.string.playlist_new), selected = false, onClick = onCreate)
        Spacer(Modifier.weight(1f))
        SortControl(playlistSortOptions.map { it.label }, sort)
        if (menu != null) MoreMenu(menu, inFocusableItem = false)
    }
}

/** Create / rename text-input dialog, in the app's standard [ElevatedBarDialog] chrome. [onConfirm]
 *  runs the store mutation; the dialog closes after it (or on cancel). Confirm is disabled while the
 *  field is blank or the mutation is running. */
@Composable
internal fun PlaylistNameDialog(
    title: String,
    confirmLabel: String,
    initial: String,
    existingNames: List<String>,
    onDismiss: () -> Unit,
    onConfirm: suspend (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf(initial) }
    var busy by remember { mutableStateOf(false) }
    val trimmed = name.trim()
    val duplicate = trimmed.isNotEmpty() && existingNames.any { it.equals(trimmed, ignoreCase = true) }
    val canSubmit = !busy && trimmed.isNotEmpty() && !duplicate
    val dismiss = { if (!busy) onDismiss() }
    val submit = {
        if (canSubmit) {
            busy = true
            scope.launch {
                try {
                    onConfirm(trimmed)
                    onDismiss()
                } finally {
                    busy = false
                }
            }
        }
        Unit
    }
    ElevatedBarDialog(
        title = title,
        onDismiss = dismiss,
        canScrollBackward = false,
        canScrollForward = false,
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel), enabled = !busy, onClick = dismiss)
            TextButton(enabled = canSubmit, onClick = submit) { Text(confirmLabel, color = DesignColors.Accent) }
        },
    ) {
        AppTextField(
            value = name,
            onValueChange = { name = it },
            label = stringResource(Res.string.playlist_name_hint),
            autoFocus = true,
            isError = duplicate,
            supportingText = if (duplicate) stringResource(Res.string.playlist_name_exists) else null,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { submit() }),
            modifier = Modifier.padding(horizontal = 24.dp, vertical = 8.dp),
        )
    }
}

/** Delete-playlist confirm, in the standard [ElevatedBarDialog] chrome. Removes the playlist (its
 *  membership cascades); the songs stay in the library. */
@Composable
private fun DeletePlaylistDialog(name: String, onDismiss: () -> Unit, delete: suspend () -> Unit) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    val dismiss = { if (!busy) onDismiss() }
    ElevatedBarDialog(
        title = stringResource(Res.string.playlist_delete_title),
        onDismiss = dismiss,
        canScrollBackward = false,
        canScrollForward = false,
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel), enabled = !busy, onClick = dismiss)
            TextButton(
                enabled = !busy,
                onClick = {
                    busy = true
                    scope.launch {
                        try {
                            delete()
                            onDismiss()
                        } finally {
                            busy = false
                        }
                    }
                },
            ) { Text(stringResource(Res.string.delete_from_disk_confirm), color = MaterialTheme.colorScheme.error) }
        },
    ) {
        Text(
            stringResource(Res.string.playlist_delete_message, name),
            style = TextStyle(fontSize = 14.sp, color = DesignColors.Ink),
            modifier = Modifier.padding(horizontal = 24.dp, vertical = 16.dp),
        )
    }
}

/** The "Add to playlist" picker, in the standard [ElevatedBarDialog] chrome: the user's playlists
 *  plus a "New playlist…" row. Picking a playlist appends [songs] and closes; "New playlist…" swaps to
 *  the name dialog, then creates + appends. [onAdded] runs once they are in a playlist. */
@Composable
internal fun AddToPlaylistDialog(
    store: BetterMediaStore,
    songs: List<MediaStoreItem>,
    onDismiss: () -> Unit,
    onAdded: () -> Unit = {},
) {
    val scope = rememberCoroutineScope()
    var lists by remember { mutableStateOf<List<Playlist>?>(null) }
    var creating by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { lists = store.playlists() }

    if (creating) {
        PlaylistNameDialog(
            title = stringResource(Res.string.playlist_create_title),
            confirmLabel = stringResource(Res.string.playlist_create_confirm),
            initial = "",
            existingNames = lists.orEmpty().map { it.name },
            onDismiss = onDismiss,
            onConfirm = { name ->
                val pl = store.createPlaylist(name)
                store.addToPlaylist(pl.id, songs)
                onAdded()
            },
        )
        return
    }

    val listState = rememberLazyListState()
    ElevatedBarDialog(
        title = stringResource(Res.string.cd_add_to_playlist),
        onDismiss = onDismiss,
        canScrollBackward = listState.canScrollBackward,
        canScrollForward = listState.canScrollForward,
        buttons = { DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss) },
    ) {
        val loaded = lists
        if (loaded == null) {
            Box(Modifier.fillMaxWidth().padding(vertical = 24.dp), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(Modifier.size(28.dp), color = DesignColors.Accent)
            }
        } else {
            LazyColumn(state = listState, modifier = Modifier.fillMaxWidth()) {
                item("new") {
                    PlaylistPickRow(Icons.Default.Add, stringResource(Res.string.add_to_playlist_new), DesignColors.Accent) { creating = true }
                }
                items(loaded, key = { it.id }) { pl ->
                    PlaylistPickRow(Icons.AutoMirrored.Filled.PlaylistPlay, pl.name, DesignColors.Ink) {
                        scope.launch {
                            store.addToPlaylist(pl.id, songs)
                            onAdded()
                            onDismiss()
                        }
                    }
                }
            }
        }
    }
}

/** A full-bleed picker row matching the region dialog's rows (24/12 inset, 14sp). */
@Composable
private fun PlaylistPickRow(icon: ImageVector, label: String, color: Color, onClick: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 24.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, Modifier.size(22.dp), tint = color)
        Text(label, style = TextStyle(fontSize = 14.sp, color = color), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** Saves the opened playlist as [id, name] (empty = none open). */
private val OpenPlaylistSaver = listSaver<Pair<Long, String>?, Any>(
    save = { open -> open?.let { listOf(it.first, it.second) } ?: emptyList() },
    restore = { flat -> if (flat.isEmpty()) null else flat[0] as Long to flat[1] as String },
)

// ---- shared pieces ----

/** The outlined chip from the mockup's quick-action row (`.qa .q`). */
@Composable
internal fun LibraryChip(label: String, selected: Boolean, icon: ImageVector? = null, onClick: () -> Unit) {
    val content = if (selected) Color.White else DesignColors.Ink
    ChipTapArea(onClick, selected = selected) { indication ->
        Row(
            Modifier
                .focusClip(RoundedCornerShape(999.dp))
                .background(if (selected) DesignColors.Accent else Color.Transparent)
                .border(1.dp, if (selected) DesignColors.Accent else DesignColors.OutlineSoft, RoundedCornerShape(999.dp))
                .then(indication)
                .chipPadding(leadingIcon = icon != null),
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (icon != null) Icon(icon, null, Modifier.size(16.dp), tint = content)
            Text(label, style = TextStyle(fontSize = ChipTextSize, fontWeight = FontWeight.Medium, color = content))
        }
    }
}

/** The Library's tab row — the shared [UnderlineTabRow] (2dp sliding underline) with text labels. */
@Composable
private fun LibraryTabRow(selected: LibraryTab, dragProgress: () -> Float, onSelect: (LibraryTab) -> Unit) {
    UnderlineTabRow(selected, LibraryTab.entries, dragProgress, onSelect) { t, active ->
        TabLabel(stringResource(t.label), active)
    }
}

/** The outlined pill that starts a scan; while one runs it shows the live scanned count off the
 *  app-level [controller], so the count keeps updating even after the pill leaves composition. */
@Composable
private fun ScanPill(scan: ScanAction, controller: ScanController, label: String) {
    val count = controller.scanned
    ChipTapArea({ controller.start(scan) }, enabled = !controller.running) { indication ->
        Text(
            when {
                controller.running && count != null -> stringResource(Res.string.library_scanning_count, count)
                controller.running -> stringResource(Res.string.library_scanning)
                else -> label
            },
            style = TextStyle(fontSize = ChipTextSize, fontWeight = FontWeight.Medium, color = DesignColors.Ink),
            modifier = Modifier
                .focusClip(RoundedCornerShape(999.dp))
                .border(1.dp, DesignColors.OutlineSoft, RoundedCornerShape(999.dp))
                .then(indication)
                .chipPadding(),
        )
    }
}

/** The Folders tab toolbar: add-folder pill + rescan on the left, sort on the right. Any side may
 *  be absent (an empty root has no sort; no scan controller means no scan controls). */
@Composable
private fun FoldersToolbar(
    scan: ScanAction?,
    rescan: ScanAction?,
    scanController: ScanController?,
    sort: SortState?,
    sortLabels: List<StringResource>,
) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (scan != null && scanController != null) {
            ScanPill(scan, scanController, label = stringResource(Res.string.library_add_folder))
        }
        if (rescan != null && scanController != null) {
            RescanButton(rescan, scanController)
        }
        Spacer(Modifier.weight(1f))
        if (sort != null) SortControl(sortLabels, sort)
    }
}

@Composable
private fun RescanButton(rescan: ScanAction, controller: ScanController) {
    ActionIcon(
        Icons.Default.Refresh,
        stringResource(Res.string.library_rescan),
        tint = DesignColors.InkSoft,
        enabled = !controller.running,
    ) {
        controller.start(rescan)
    }
}

@Composable
internal fun SongList(
    songs: List<MediaStoreItem>,
    coordinator: PlaybackCoordinator,
    modifier: Modifier = Modifier,
    selection: MultiSelection<Long>? = null,
    header: (@Composable () -> Unit)? = null,
) {
    val listState = rememberLazyListState()
    val gridState = rememberLazyGridState()
    val songIds = remember(songs) { songs.map { it.id } }
    val currentSongs by rememberUpdatedState(songs)
    TrackScroll { listState.canScrollBackward || gridState.canScrollBackward }
    BoxWithConstraints(modifier.fillMaxSize()) {
        // Same min-width sizing as the Folders tab's songs: as many columns as keep each song
        // ≥ LibrarySongMinWidth, dropping to a single full-width column when that's all that fits.
        val layoutWidth = railStableWidth(maxWidth)
        val asGrid = layoutWidth >= LibraryGridMinWidth
        if (selection != null) {
            MultiSelectionEffects(selection, songIds) { index ->
                val item = index + if (header != null) 1 else 0
                if (asGrid) {
                    if (gridState.layoutInfo.visibleItemsInfo.none { it.index == item }) gridState.scrollToItem(item)
                } else if (listState.layoutInfo.visibleItemsInfo.none { it.index == item }) {
                    listState.scrollToItem(item)
                }
            }
        }
        if (asGrid) {
            LazyVerticalGrid(
                columns = GridCells.Fixed(librarySongColumns(layoutWidth)),
                modifier = Modifier.fillMaxSize().itemList(),
                state = gridState,
                contentPadding = PaddingValues(bottom = LocalMiniPlayerInset.current),
            ) {
                if (header != null) item(span = { GridItemSpan(maxLineSpan) }) { header() }
                items(songs.size, key = { songs[it].id }) { index ->
                    SongRow(songs[index], coordinator, selection) { coordinator.playLocal(currentSongs, index) }
                }
            }
        } else {
            LazyColumn(Modifier.fillMaxSize().itemList(), state = listState, contentPadding = PaddingValues(bottom = LocalMiniPlayerInset.current)) {
                if (header != null) item { header() }
                itemsIndexed(songs, key = { _, s -> s.id }) { index, song ->
                    SongRow(song, coordinator, selection) { coordinator.playLocal(currentSongs, index) }
                }
            }
        }
    }
}

@Composable
internal fun SongRow(
    song: MediaStoreItem,
    coordinator: PlaybackCoordinator? = null,
    selection: MultiSelection<Long>? = null,
    onPlay: () -> Unit,
) {
    val sub = listOfNotNull(song.artist, song.album).joinToString(" · ")
    val length = song.durationMs?.takeIf { it > 0 }?.let { spokenDuration(it) }
    val selecting = selection?.active == true
    val selected = selection != null && song.id in selection.selected
    val gesture = if (selection == null) {
        Modifier.clickable(onClick = onPlay)
    } else {
        val shape = RoundedCornerShape(SongRowCorner)
        // Inset so the fill and the focus ring sit inside the list's edges; [contentPadding] keeps the content in place.
        Modifier
            .padding(start = DesignSpacing.Space8, end = DesignSpacing.Space4, top = DesignSpacing.Space2, bottom = DesignSpacing.Space2)
            .clip(shape)
            .then(if (selected) Modifier.background(selectedItemFill()) else Modifier)
            .multiSelectGesture(
                selecting = selecting,
                selected = selected,
                shape = shape,
                requestFocus = selection.focusTarget == song.id,
                onFocusRequested = selection::focusHandled,
                onToggle = { selection.toggle(song.id) },
                onStartSelection = { selection.start(song.id) },
                onClick = onPlay,
            )
    }
    val contentPadding = if (selection == null) {
        Modifier.padding(start = 16.dp, end = 4.dp, top = 8.dp, bottom = 8.dp)
    } else {
        Modifier.padding(start = DesignSpacing.Space8, top = SelectableSongRowVertical, bottom = SelectableSongRowVertical)
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .then(gesture)
            .a11yRowLabel(listOfNotNull(song.title, length, sub.ifEmpty { null }).joinToString(", "))
            .then(contentPadding),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.Top,
    ) {
        LibraryThumb(Icons.Default.MusicNote, formatDuration(song.durationMs), artUrl = localArtUrl(song), modifier = Modifier.a11ySilent())
        Column(Modifier.weight(1f).a11ySilent()) {
            Text(song.title, style = ListTitleStyle, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (sub.isNotEmpty()) {
                Text(
                    sub,
                    style = ListSubStyle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = 4.dp),
                )
            }
        }
        if (selecting) {
            Box(Modifier.padding(top = 2.dp)) { SelectionCheck(selected) }
        } else if (coordinator != null) {
            val keyboardMode = LocalInputModeManager.current.inputMode == InputMode.Keyboard
            val onSelect = selection?.let { { it.startKeepingFocus(song.id, keyboardMode) } }
            MoreMenu(songActions(song, coordinator, onSelect), Modifier.padding(top = 2.dp))
        }
    }
}

private val SongRowCorner = 10.dp
private val SelectableSongRowVertical = 6.dp // 8dp less the 2dp inset: the same row height as elsewhere

/** A selection action waiting on its dialog, over the songs it was opened for; [onDone] ends that selection. */
private sealed interface SongSelectionDialog {
    val onDone: () -> Unit

    class AddToPlaylist(val songs: List<MediaStoreItem>, override val onDone: () -> Unit) : SongSelectionDialog
    class Delete(val targets: Map<Long, MediaStoreItem>, override val onDone: () -> Unit) : SongSelectionDialog
}

/**
 * The Songs tab's and an opened folder's selection bar, in the tab row's place: close · "N selected" · Select all · Add to playlist ·
 * Remove from disk · ⋮ (Play, Queue next, Queue last). Each acts on the selected [songs] in their listed order.
 */
@Composable
private fun SongSelectionBar(
    selection: MultiSelection<Long>,
    songs: List<MediaStoreItem>,
    coordinator: PlaybackCoordinator,
    onAddToPlaylist: (List<MediaStoreItem>) -> Unit,
    onDelete: ((List<MediaStoreItem>) -> Unit)?,
) {
    val selected = songs.filter { it.id in selection.selected }
    val ids = songs.map { it.id }
    SelectionBar(selected.size, selection.allSelected(ids), selection::end, { selection.toggleAll(ids) }) {
        ActionIcon(Icons.AutoMirrored.Filled.PlaylistAdd, stringResource(Res.string.cd_add_to_playlist)) { onAddToPlaylist(selected) }
        onDelete?.let { delete ->
            ActionIcon(Icons.Outlined.Delete, stringResource(Res.string.menu_remove_from_disk)) { delete(selected) }
        }
        SelectionPlayMenu(selection, selected, coordinator)
    }
}

/**
 * An opened playlist's selection bar, in the tab row's place: close · "N selected" · Select all · Remove from
 * playlist · Remove from disk · Add to playlist · ⋮ (Play, Queue next, Queue last). Each acts on the selected
 * [songs] in their listed order.
 */
@Composable
private fun PlaylistSelectionBar(
    selection: MultiSelection<Long>,
    songs: List<MediaStoreItem>,
    coordinator: PlaybackCoordinator,
    onRemoveFromPlaylist: (List<MediaStoreItem>) -> Unit,
    onDelete: ((List<MediaStoreItem>) -> Unit)?,
    onAddToPlaylist: (List<MediaStoreItem>) -> Unit,
) {
    val selected = songs.filter { it.id in selection.selected }
    val ids = songs.map { it.id }
    SelectionBar(selected.size, selection.allSelected(ids), selection::end, { selection.toggleAll(ids) }) {
        ActionIcon(Icons.Default.PlaylistRemove, stringResource(Res.string.menu_remove_from_playlist)) { onRemoveFromPlaylist(selected) }
        onDelete?.let { delete ->
            ActionIcon(Icons.Outlined.Delete, stringResource(Res.string.menu_remove_from_disk)) { delete(selected) }
        }
        ActionIcon(Icons.AutoMirrored.Filled.PlaylistAdd, stringResource(Res.string.cd_add_to_playlist)) { onAddToPlaylist(selected) }
        SelectionPlayMenu(selection, selected, coordinator)
    }
}

/** Confirms removing [count] selected songs from the opened playlist; their files stay. */
@Composable
private fun RemoveFromPlaylistDialog(count: Int, onDismiss: () -> Unit, onConfirm: () -> Unit) {
    ElevatedBarDialog(
        title = pluralStringResource(Res.plurals.playlist_remove_selected_title, count, count),
        onDismiss = onDismiss,
        canScrollBackward = false,
        canScrollForward = false,
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss)
            TextButton(onClick = onConfirm) { Text(stringResource(Res.string.menu_remove), color = MaterialTheme.colorScheme.error) }
        },
    ) {
        Text(
            stringResource(Res.string.playlist_remove_selected_message),
            style = MaterialTheme.typography.bodyMedium,
            color = DesignColors.Ink,
            modifier = Modifier.padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space16),
        )
    }
}

/** A selection bar's ⋮: Play, Queue next, Queue last over [selected], each ending [selection]. */
@Composable
private fun SelectionPlayMenu(selection: MultiSelection<Long>, selected: List<MediaStoreItem>, coordinator: PlaybackCoordinator) {
    val play = stringResource(Res.string.menu_play)
    val next = stringResource(Res.string.queue_next)
    val last = stringResource(Res.string.queue_last)
    val queueLocked = LocalLiveFollowing.current
    MoreMenu(
        ItemActions(
            buildList {
                add(
                    play to {
                        coordinator.playLocal(selected, 0)
                        selection.end()
                    },
                )
                if (!queueLocked) {
                    add(
                        next to {
                            coordinator.queueLocalNext(selected)
                            selection.end()
                        },
                    )
                    add(
                        last to {
                            coordinator.queueLocalLast(selected)
                            selection.end()
                        },
                    )
                }
            },
        ),
        inFocusableItem = false,
    )
}

/** The local song overflow menu (the legacy app's song menu): play, queue, playlist, go to artist /
 *  album, reveal in its folder and remove from disk — each shown only where its host provides it. */
@Composable
private fun songActions(song: MediaStoreItem, coordinator: PlaybackCoordinator, onSelect: (() -> Unit)?): ItemActions {
    val play = stringResource(Res.string.menu_play)
    val next = stringResource(Res.string.queue_next)
    val last = stringResource(Res.string.queue_last)
    val addToPlaylistLabel = stringResource(Res.string.cd_add_to_playlist)
    val removeFromPlaylistLabel = stringResource(Res.string.menu_remove_from_playlist)
    val removeFromTopTracks = stringResource(Res.string.menu_remove)
    val showInFolder = stringResource(Res.string.menu_show_in_folder)
    val removeFromDisk = stringResource(Res.string.menu_remove_from_disk)
    val reveal = LocalLibraryReveal.current
    val revealInFileManager = LocalRevealInFileManager.current
    val revealInFileManagerLabel = revealInFileManager?.let { stringResource(it.label) }
    val requestDelete = LocalLibraryDelete.current
    val addToPlaylist = LocalAddToPlaylist.current
    val removeFromPlaylist = LocalPlaylistRemove.current
    val removeFromHistory = LocalRemoveFromPlayHistory.current
    val goToGroup = LocalGoToLibraryGroup.current
    val goToArtist = stringResource(Res.string.menu_go_to_artist)
    val goToAlbum = stringResource(Res.string.menu_go_to_album)
    val selectLabel = stringResource(Res.string.downloads_action_select)
    val queueLocked = LocalLiveFollowing.current
    return ItemActions(
        buildList {
            add(play to { coordinator.playLocalSingle(song) })
            if (!queueLocked) {
                add(next to { coordinator.queueLocalNext(listOf(song)) })
                add(last to { coordinator.queueLocalLast(listOf(song)) })
            }
            if (addToPlaylist != null) add(addToPlaylistLabel to { addToPlaylist(song) })
            if (removeFromPlaylist != null) add(removeFromPlaylistLabel to { removeFromPlaylist(song) })
            if (removeFromHistory != null) add(removeFromTopTracks to { removeFromHistory(song) })
            if (goToGroup != null) {
                add(goToArtist to { goToGroup(LibraryGroupKind.Artist, song) })
                add(goToAlbum to { goToGroup(LibraryGroupKind.Album, song) })
            }
            if (reveal != null && song.bucketId != null) add(showInFolder to { reveal(song) })
            if (revealInFileManager != null && revealInFileManagerLabel != null) {
                add(revealInFileManagerLabel to { revealInFileManager.reveal(song.uri.toString()) })
            }
            if (requestDelete != null) add(removeFromDisk to { requestDelete(song) })
            if (onSelect != null) add(selectLabel to onSelect)
        },
    )
}

/** Group rows (artist/album/genre) with a one-level drill-down into the group's songs. Like the
 *  Folders/Playlists tabs, the group list and a group's songs share one scrolling container (only the
 *  header + rows change), so drilling in/out doesn't jump. */
@Composable
private fun GroupedList(
    songs: List<MediaStoreItem>,
    icon: ImageVector,
    unknownLabel: String,
    coordinator: PlaybackCoordinator,
    sortId: String,
    settings: SettingsStore,
    reveal: LibraryGroupReveal? = null,
    onRevealHandled: () -> Unit = {},
    keyOf: (MediaStoreItem) -> String?,
) {
    // Saveable: the opened artist/album/genre survives the tab leaving composition.
    var group by rememberSaveable { mutableStateOf<String?>(null) }
    NestedBackHandler(enabled = group != null) { group = null }
    val listState = rememberLazyListState()
    val gridState = rememberLazyGridState()
    LaunchedEffect(reveal) {
        if (reveal == null) return@LaunchedEffect
        group = reveal.name.takeIf(String::isNotBlank) ?: unknownLabel
        listState.scrollToItem(0)
        gridState.scrollToItem(0)
        onRevealHandled()
    }
    // Grouping 10k songs is real CPU work — done off-main, with the previous grouping (or nothing
    // on first entry) showing until the fresh one lands.
    var groups by remember { mutableStateOf<List<Pair<String, List<MediaStoreItem>>>?>(null) }
    LaunchedEffect(songs) {
        groups = withContext(Dispatchers.Default) {
            songs.groupBy { keyOf(it)?.takeIf(String::isNotBlank) ?: unknownLabel }
                .toList()
                .sortedBy { (name, _) -> name.lowercase() }
        }
    }
    val grouped = groups
    val sort = rememberSortState(sortId, settings)
    val songSort = rememberSortState("$sortId.songs", settings)
    if (grouped == null) {
        CenteredBox { CircularProgressIndicator() }
        return
    }

    val selected = group
    // Both levels sort: the group list by [groupSortOptions], a group's songs by [songSortOptions] —
    // the detail's control sits at the same end position as the list-level one, so it doesn't jump.
    val entries: List<Pair<String, List<MediaStoreItem>>> = if (selected == null) sort.sort(grouped, groupSortOptions) else emptyList()
    val groupSongs: List<MediaStoreItem> =
        if (selected != null) songSort.sort(grouped.firstOrNull { it.first == selected }?.second.orEmpty(), songSortOptions) else emptyList()
    val header: @Composable () -> Unit = {
        if (selected == null) {
            SortBar(groupSortOptions.map { it.label }, sort)
        } else {
            DrillDownHeader(
                selected,
                onBack = { group = null },
                trailing = {
                    if (groupSongs.isNotEmpty()) ShuffleAllButton(groupSongs, coordinator)
                    SortControl(songSortOptions.map { it.label }, songSort)
                },
            )
        }
    }

    TrackScroll { listState.canScrollBackward || gridState.canScrollBackward }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val layoutWidth = railStableWidth(maxWidth)
        if (layoutWidth >= LibraryGridMinWidth) {
            LazyVerticalGrid(
                columns = GridCells.Fixed(libraryGridColumns(layoutWidth)),
                modifier = Modifier.fillMaxSize().itemList(),
                contentPadding = PaddingValues(start = 10.dp, end = 10.dp, top = 4.dp, bottom = 4.dp + LocalMiniPlayerInset.current),
                state = gridState,
            ) {
                item(span = { GridItemSpan(maxLineSpan) }) { header() }
                if (selected == null) {
                    items(entries, key = { it.first }) { (name, members) -> GroupCard(icon, name, members) { group = name } }
                } else {
                    val perRow = librarySongColumns(layoutWidth)
                    items(
                        groupSongs.indices.chunked(perRow),
                        key = { groupSongs[it.first()].id },
                        span = { GridItemSpan(maxLineSpan) },
                    ) { g ->
                        Row(Modifier.fillMaxWidth()) {
                            g.forEach { i -> Box(Modifier.weight(1f)) { SongRow(groupSongs[i], coordinator) { coordinator.playLocal(groupSongs, i) } } }
                            repeat(perRow - g.size) { Spacer(Modifier.weight(1f)) }
                        }
                    }
                }
            }
        } else {
            LazyColumn(Modifier.fillMaxSize().itemList(), state = listState, contentPadding = PaddingValues(bottom = LocalMiniPlayerInset.current)) {
                item { header() }
                if (selected == null) {
                    items(entries, key = { it.first }) { (name, members) -> GroupRow(icon, name, members) { group = name } }
                } else {
                    itemsIndexed(groupSongs, key = { _, s -> s.id }) { i, song ->
                        SongRow(song, coordinator) { coordinator.playLocal(groupSongs, i) }
                    }
                }
            }
        }
    }
}

/** A group (artist/album/genre) as a list row. */
@Composable
private fun GroupRow(icon: ImageVector, name: String, members: List<MediaStoreItem>, onOpen: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onOpen)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.Top,
    ) {
        LibraryThumb(icon, badge = null, artUrl = members.firstOrNull(::hasArtSource)?.let(::localArtUrl))
        Column(Modifier.weight(1f)) {
            Text(name, style = ListTitleStyle, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(
                pluralStringResource(Res.plurals.n_songs, members.size, members.size),
                style = ListSubStyle,
                modifier = Modifier.padding(top = 4.dp),
            )
        }
    }
}

/** A group (artist/album/genre) as a grid card. */
@Composable
private fun GroupCard(icon: ImageVector, name: String, members: List<MediaStoreItem>, onOpen: () -> Unit) {
    LibraryGridCard(
        icon = icon,
        artUrl = members.firstOrNull(::hasArtSource)?.let(::localArtUrl),
        title = name,
        subtitle = pluralStringResource(Res.plurals.n_songs, members.size, members.size),
        onClick = onOpen,
    )
}

/** The grid form of a browse entry: square art tile (icon placeholder under the art) + title/count. */
@Composable
private fun LibraryGridCard(
    icon: ImageVector,
    artUrl: String?,
    title: String,
    subtitle: String,
    dimmed: Boolean = false,
    marked: Boolean = false,
    menu: ItemActions? = null,
    onClick: () -> Unit,
) {
    // Dim the art + labels for an excluded folder, but keep any overflow menu at full strength so it
    // stays legible and tappable (that's how the folder gets re-included).
    val contentAlpha = if (dimmed) 0.4f else 1f
    Column(
        Modifier
            .focusClip(RoundedCornerShape(10.dp))
            .clickable(enabled = !dimmed, onClick = onClick)
            .padding(6.dp),
    ) {
        Box(
            Modifier
                .fillMaxWidth()
                .aspectRatio(1f),
        ) {
            Box(
                Modifier
                    .fillMaxSize()
                    .alpha(contentAlpha)
                    .clip(RoundedCornerShape(10.dp)),
                contentAlignment = Alignment.Center,
            ) {
                ArtImage(artUrl, RoundedCornerShape(10.dp)) {
                    ThumbPlaceholder(icon, 28.dp)
                }
            }
            if (marked) {
                Icon(
                    Icons.Default.Download,
                    contentDescription = null,
                    tint = DesignColors.Accent,
                    modifier = Modifier.align(Alignment.TopStart).padding(6.dp).size(18.dp)
                        .spokenAs(stringResource(Res.string.menu_download_location)),
                )
            }
            if (menu != null) MoreMenu(menu, Modifier.align(Alignment.TopEnd), inFocusableItem = !dimmed)
        }
        Text(
            title,
            style = GridTitleStyle,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 7.dp).alpha(contentAlpha),
        )
        Text(subtitle, style = GridSubStyle, maxLines = 1, modifier = Modifier.padding(top = 3.dp).alpha(contentAlpha))
    }
}

/** The back-row heading a drill-down (playlist / artist / album / genre / search result). Uses the
 *  exact row padding of a tab's sort toolbar ([PlaylistsToolbar]/[FoldersToolbar]) — same height, same
 *  insets — so drilling in from the list level doesn't shift the content. Passed as [SongList]'s
 *  header so it scrolls with the list rather than pinning above it. */
@Composable
internal fun DrillDownHeader(title: String, onBack: () -> Unit, trailing: (@Composable () -> Unit)? = null) {
    Row(
        // The 24dp arrow sits 4dp inside its 32dp button; a 12dp start puts the glyph on the 16dp content inset.
        modifier = Modifier.fillMaxWidth().height(LibrarySubToolbarHeight).padding(start = 12.dp, end = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ActionIcon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(Res.string.cd_back), hitSize = 32.dp, tint = DesignColors.InkSoft, onClick = onBack)
        Text(
            title,
            style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.Ink),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            // Fills the gap so [trailing] (a sort control) sits at the end padding — the same right
            // edge as the list-level toolbar's sort control, so it doesn't shift on drill-in.
            modifier = Modifier.weight(1f),
        )
        trailing?.invoke()
    }
}

/** Plays [songs] shuffled from a random one — the icon-only twin of the Songs tab's Shuffle all chip. */
@Composable
private fun ShuffleAllButton(songs: List<MediaStoreItem>, coordinator: PlaybackCoordinator) {
    ActionIcon(Icons.Default.Shuffle, stringResource(Res.string.shuffle_all), tint = DesignColors.InkSoft) {
        coordinator.playLocal(songs, songs.indices.random(), shuffle = true)
    }
}

@Composable
internal fun LibraryThumb(
    icon: ImageVector,
    badge: String?,
    artUrl: String? = null,
    corner: Dp = 10.dp,
    badgeColor: Color = DesignColors.BadgeInk,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(corner)
    Box(
        modifier = modifier
            .size(56.dp)
            .clip(shape),
        contentAlignment = Alignment.Center,
    ) {
        ArtImage(artUrl, shape) {
            ThumbPlaceholder(icon, 21.dp)
        }
        badge?.let {
            Text(
                it,
                style = TextStyle(fontSize = 9.sp, color = Color.White),
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(4.dp)
                    .background(badgeColor, RoundedCornerShape(3.dp))
                    .padding(horizontal = 4.dp, vertical = 1.dp),
            )
        }
    }
}

private fun formatDuration(ms: Long?): String? {
    if (ms == null || ms <= 0) return null
    val totalSec = ms / 1000
    val min = totalSec / 60
    val sec = totalSec % 60
    return "$min:${sec.toString().padStart(2, '0')}"
}
