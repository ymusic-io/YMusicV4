package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.DragIndicator
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.outlined.ConfirmationNumber
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.RemoveCircleOutline
import androidx.compose.material.icons.outlined.Sensors
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.zIndex
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_back
import io.ymusic.ui.resources.cd_drag_to_reorder
import io.ymusic.ui.resources.cd_more
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.dialog_save
import io.ymusic.ui.resources.playlist_load_more
import io.ymusic.ui.resources.playlist_videos_loaded
import io.ymusic.ui.resources.ymix_add_more_to_go_live
import io.ymusic.ui.resources.ymix_add_more_videos_to_go_live
import io.ymusic.ui.resources.ymix_add_videos
import io.ymusic.ui.resources.ymix_cd_clear_country
import io.ymusic.ui.resources.ymix_cd_remove_video
import io.ymusic.ui.resources.ymix_choose_country
import io.ymusic.ui.resources.ymix_delete
import io.ymusic.ui.resources.ymix_delete_body
import io.ymusic.ui.resources.ymix_delete_station
import io.ymusic.ui.resources.ymix_delete_title
import io.ymusic.ui.resources.ymix_deleted
import io.ymusic.ui.resources.ymix_discard
import io.ymusic.ui.resources.ymix_discard_body
import io.ymusic.ui.resources.ymix_discard_title
import io.ymusic.ui.resources.ymix_draft_rule
import io.ymusic.ui.resources.ymix_edit_station
import io.ymusic.ui.resources.ymix_go_live
import io.ymusic.ui.resources.ymix_going_live_free
import io.ymusic.ui.resources.ymix_going_live_ticket
import io.ymusic.ui.resources.ymix_left_out
import io.ymusic.ui.resources.ymix_left_out_live
import io.ymusic.ui.resources.ymix_left_out_not_youtube
import io.ymusic.ui.resources.ymix_left_out_past_limit
import io.ymusic.ui.resources.ymix_list_three
import io.ymusic.ui.resources.ymix_list_two
import io.ymusic.ui.resources.ymix_made_from
import io.ymusic.ui.resources.ymix_made_from_queue
import io.ymusic.ui.resources.ymix_made_playlist_order
import io.ymusic.ui.resources.ymix_made_queue_order
import io.ymusic.ui.resources.ymix_new_station
import io.ymusic.ui.resources.ymix_on_air_now
import io.ymusic.ui.resources.ymix_playlist_empty
import io.ymusic.ui.resources.ymix_save_draft
import io.ymusic.ui.resources.ymix_shuffle
import io.ymusic.ui.resources.ymix_station_country_label
import io.ymusic.ui.resources.ymix_station_playlist
import io.ymusic.ui.resources.ymix_station_playlist_heading
import io.ymusic.ui.resources.ymix_station_saved
import io.ymusic.ui.resources.ymix_station_title_hint
import io.ymusic.ui.resources.ymix_station_title_label
import io.ymusic.ui.resources.ymix_station_title_placeholder
import io.ymusic.ui.resources.ymix_stop
import io.ymusic.ui.resources.ymix_stop_body
import io.ymusic.ui.resources.ymix_stop_station
import io.ymusic.ui.resources.ymix_stop_title
import io.ymusic.ui.resources.ymix_stopped
import io.ymusic.ui.resources.ymix_video_count
import io.ymusic.ymix.YmixRefusal
import io.ymusic.ymix.YmixStationOffReason
import io.ymusic.ymusicaccount.YmusicAccountState
import kmpcommon.log.Logger
import org.jetbrains.compose.resources.getString
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource

/** The editor's dialogs, one at a time. */
internal enum class EditorDialog { GoLive, Stop, Delete, Discard, Country }

/**
 * Create or edit a station (ST-create*.dc.html): title, country and playlist, then Go live, or Save while it is on air.
 * The edits are a working copy ([StationEditor]) until saved; leaving with unsaved ones asks first. Add videos is a page
 * on a phone and a dialog on a tablet (ST-add*.dc.html).
 */
@Composable
internal fun StationEditorScreen(graph: AppGraph, ymix: YmixServices, page: StationPage.Editor, voting: YmixVoting) {
    val editor = page.editor
    val ui = ymix.stationsUi
    val log = remember(graph, editor) { graph.logger?.fork("ymix-station-editor", editor.stationId?.let { mapOf("station" to it) }) }
    val say = LocalSnackbar.current
    val signedIn = ymix.accounts.state.collectAsStateWithLifecycle().value is YmusicAccountState.SignedIn
    val me by ymix.room.me.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    val adder = remember(editor) { AddVideosState(graph, editor, scope, log, say = { say(it) }) }
    var adding by remember(editor) { mutableStateOf(false) }
    var dialog by remember(editor) { mutableStateOf<EditorDialog?>(null) }
    var size by rememberScreenSize()
    val layout = stationScreenLayout(size)
    val close = { ui.close(page) }

    val actions = remember(editor, voting, log) {
        EditorActions(editor, ui, page, voting, log, say = { say(it) }, setDialog = { dialog = it })
    }
    val accountId = ui.accountId
    LaunchedEffect(editor, accountId) { if (accountId != null && editor.isNew && ui.mine.newLiveCost == null) ui.mine.refresh() }
    NestedBackHandler(enabled = editor.dirty && !adding) { dialog = EditorDialog.Discard }
    NestedBackHandler(enabled = adding) { adding = false }

    val phoneAdding = adding && layout == StationListLayout.Phone
    if (phoneAdding) {
        AddVideosBar(onDone = { adding = false })
    } else {
        ReplaceAppBar(enabled = true) {
            EditorBar(editor, signedIn, onBack = { if (editor.dirty) dialog = EditorDialog.Discard else close() }, actions)
        }
    }
    val density = LocalDensity.current
    Box(Modifier.fillMaxSize().background(DesignColors.Surface).onSizeChanged { size = with(density) { it.toSize().toDpSize() } }) {
        val failure = editor.loadFailure
        when {
            phoneAdding -> AddVideosContent(adder, Modifier.fillMaxSize(), footer = true, onDone = { adding = false })
            !editor.loaded && failure != null -> ListMessage(failure.resolve(), onRetry = editor::load)
            !editor.loaded -> ListSpinner()
            else -> {
                val onAdd = { adding = true }
                val onCountry = { dialog = EditorDialog.Country }
                val primary = editorPrimary(editor, actions)
                when (layout) {
                    StationListLayout.Phone -> PhoneEditor(editor, onAdd, onCountry, actions::loadMore, primary)
                    StationListLayout.TabletLandscape -> LandscapeEditor(editor, onAdd, onCountry, actions::loadMore, primary)
                    StationListLayout.TabletPortrait -> PortraitEditor(editor, onAdd, onCountry, actions::loadMore, primary)
                }
            }
        }
    }
    if (adding && layout != StationListLayout.Phone) AddVideosDialog(adder, onDone = { adding = false })

    when (dialog) {
        EditorDialog.GoLive -> if (editor.mine != null) {
            GoLiveDialog(
                editor.trimmedTitle,
                liveCost = actions.liveCost ?: 0,
                tickets = me?.paidTickets,
                busy = editor.busy,
                onConfirm = actions::goLive,
                onDismiss = { dialog = null },
            )
        }
        EditorDialog.Stop -> StationConfirmDialog(
            stringResource(Res.string.ymix_stop_title),
            boldPart(stringResource(Res.string.ymix_stop_body, editor.trimmedTitle), editor.trimmedTitle),
            stringResource(Res.string.ymix_stop),
            busy = editor.busy,
            onConfirm = actions::stop,
            onDismiss = { dialog = null },
        )
        EditorDialog.Delete -> StationConfirmDialog(
            stringResource(Res.string.ymix_delete_title),
            boldPart(stringResource(Res.string.ymix_delete_body, editor.trimmedTitle), editor.trimmedTitle),
            stringResource(Res.string.ymix_delete),
            busy = editor.busy,
            onConfirm = actions::delete,
            onDismiss = { dialog = null },
        )
        EditorDialog.Discard -> DiscardDialog(
            saveLabel = editor.saveLabel(),
            canSave = editor.canSave && (editor.dirty || editor.isNew),
            busy = editor.busy,
            onSave = {
                if (!signedIn) dialog = null
                actions.save()
            },
            onDiscard = {
                dialog = null
                close()
            },
            onDismiss = { dialog = null },
        )
        EditorDialog.Country -> CountryPickerDialog(
            editor.country,
            ui.browser.countries?.yours,
            onPick = {
                editor.country = it
                dialog = null
            },
            onDismiss = { dialog = null },
        )
        null -> {}
    }
}

/** What the editor's buttons do; each call runs as the editor's one call at a time and says how it went. */
internal class EditorActions(
    private val editor: StationEditor,
    private val ui: YmixStationsUi,
    private val page: StationPage,
    private val voting: YmixVoting,
    private val log: Logger?,
    private val say: (String) -> Unit,
    private val setDialog: (EditorDialog?) -> Unit,
) {
    private fun signedIn(): Boolean = voting.signedIn.also { if (!it) voting.showAccount = true }

    /** The next page of the playlist a new station was made from, beside the editor's other calls. */
    fun loadMore() {
        editor.runBeside { stationCall(log, "station load more", say) { editor.loadMore() } }
    }

    /** The bought tickets going live takes for this station now; null while not known. */
    val liveCost: Int? get() = ui.mine.liveCost(editor.stationId) ?: editor.mine?.liveCost

    fun save() {
        if (!signedIn()) return
        editor.run {
            if (stationCall(log, "station save", say) { editor.save() }) {
                setDialog(null)
                say(getString(Res.string.ymix_station_saved))
                ui.mine.refresh()
                ui.close(page)
            }
        }
    }

    /**
     * Reads what going live takes now, saves what isn't, then asks Go live?. A station that takes a ticket the account
     * doesn't hold opens the ticket store instead ([YmixVoting.canAskGoLive]), and nothing is saved.
     */
    fun askGoLive() {
        if (!signedIn()) return
        editor.run {
            var ask = false
            val asked = stationCall(log, "station live cost", say) { ask = voting.canAskGoLive(editor.stationId) }
            if (!asked || !ask) return@run
            if (editor.isNew || editor.dirty || editor.mine == null) {
                val saved = stationCall(log, "station save", say) {
                    editor.save()
                    checkNotNull(editor.mine) { "station ${editor.stationId} is not among the account's stations" }
                }
                if (!saved) return@run
                ui.mine.refresh()
            }
            setDialog(EditorDialog.GoLive)
        }
    }

    private fun outOfTickets(refusal: YmixRefusal): Boolean = voting.goLiveRefused(refusal).also { if (it) setDialog(null) }

    fun goLive() {
        editor.run {
            val title = editor.trimmedTitle
            var live: io.ymusic.ymix.YmixMyStation? = null
            val went = stationCall(log, "station go live", say, ::outOfTickets) { live = editor.goLive() }
            val station = live
            if (went && station != null) {
                setDialog(null)
                ui.mine.onAirChanged(station)
                say(getString(Res.string.ymix_on_air_now, title))
                ui.replaceWithStation(page, station.station.id, station.station)
            }
        }
    }

    fun stop() {
        editor.run {
            val title = editor.trimmedTitle
            if (stationCall(log, "station stop", say) { ui.mine.onAirChanged(editor.stop()) }) {
                setDialog(null)
                say(getString(Res.string.ymix_stopped, title))
            }
        }
    }

    fun delete() {
        editor.run {
            val id = editor.stationId
            if (stationCall(log, "station delete", say) { editor.delete() }) {
                setDialog(null)
                if (id != null) {
                    ui.mine.drop(id)
                    ui.closeStation(id)
                } else {
                    ui.close(page)
                }
                say(getString(Res.string.ymix_deleted))
            }
        }
    }

    fun ask(dialog: EditorDialog) = setDialog(dialog)
}

/**
 * The footer's button: Go live while the station is off air (or new), Save while it is on air; beside it, Save draft
 * ([draft]) while a new station is too short to go live.
 */
internal class EditorPrimary(
    val label: String,
    val enabled: Boolean,
    val onAir: Boolean,
    val onClick: () -> Unit,
    val draft: DraftSave? = null,
    /** The bought tickets going live takes; null while not known. */
    val liveCost: Int? = null,
    /** The editor's call is on its way. */
    val busy: Boolean = false,
)

/** Save draft for a new station that needs [need] more videos to go live. */
internal class DraftSave(val need: Int, val enabled: Boolean, val onClick: () -> Unit)

@Composable
private fun editorPrimary(editor: StationEditor, actions: EditorActions): EditorPrimary {
    val mine = editor.mine
    val onAir = mine?.station?.onAir == true
    val ready = editor.titleValid && editor.playableCount >= StationEditor.MIN_LIVE_VIDEOS && !editor.busy
    return if (onAir) {
        EditorPrimary(stringResource(Res.string.dialog_save), editor.dirty && editor.canSave, onAir = true, actions::save, busy = editor.busy)
    } else {
        EditorPrimary(
            stringResource(Res.string.ymix_go_live),
            ready && mine?.offReason != YmixStationOffReason.ADMIN,
            onAir = false,
            actions::askGoLive,
            draft = if (editor.draftOnly) DraftSave(StationEditor.MIN_LIVE_VIDEOS - editor.playableCount, editor.canSave, actions::save) else null,
            liveCost = actions.liveCost,
            busy = editor.busy,
        )
    }
}

@Composable
private fun StationEditor.saveLabel(): String = stringResource(if (isNew) Res.string.ymix_save_draft else Res.string.dialog_save)

/**
 * Leaving with unsaved edits: Discard at the start, then Cancel and the bar's save ([saveLabel], off while it [canSave]
 * nothing) at the end; the save closes the editor once saved.
 */
@Composable
private fun DiscardDialog(saveLabel: String, canSave: Boolean, busy: Boolean, onSave: () -> Unit, onDiscard: () -> Unit, onDismiss: () -> Unit) {
    ElevatedBarDialog(
        title = stringResource(Res.string.ymix_discard_title),
        onDismiss = { if (!busy) onDismiss() },
        canScrollBackward = false,
        canScrollForward = false,
        buttons = {
            LeaveButtons(Modifier.weight(1f)) {
                LeaveAction(stringResource(Res.string.ymix_discard), RefusalInk, enabled = !busy, Alignment.CenterStart, onClick = onDiscard)
                LeaveAction(stringResource(Res.string.dialog_cancel), DesignColors.InkSecondary, enabled = !busy, Alignment.Center, onClick = onDismiss)
                LeaveAction(saveLabel, DesignColors.Accent, enabled = canSave, Alignment.Center, busy = busy, onClick = onSave)
            }
        },
    ) {
        Text(
            stringResource(Res.string.ymix_discard_body),
            style = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, color = DesignColors.Ink),
            modifier = Modifier.padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space16),
        )
    }
}

/**
 * The leave dialog's buttons on one line: the first at the start, the other two at the end, their labels stepping down
 * together in a narrow dialog ([sharedWidths]). Where even the smallest don't fit, the last goes on a line of its own.
 */
@Composable
private fun LeaveButtons(modifier: Modifier, content: @Composable () -> Unit) {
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
        val (discard, cancel, save) = measurables.mapIndexed { index, measurable -> measurable.measure(Constraints.fixedWidth(widths[index])) }
        val top = maxOf(discard.height, cancel.height, if (oneLine) save.height else 0)
        layout(room, if (oneLine) top else top + save.height) {
            discard.placeRelative(0, (top - discard.height) / 2)
            if (oneLine) {
                cancel.placeRelative(room - save.width - cancel.width, (top - cancel.height) / 2)
                save.placeRelative(room - save.width, (top - save.height) / 2)
            } else {
                cancel.placeRelative(room - cancel.width, (top - cancel.height) / 2)
                save.placeRelative(room - save.width, top)
            }
        }
    }
}

/** A text button of [LeaveButtons]: as wide as its label and padding, the label stepping down with the others'. */
@Composable
private fun LeaveAction(text: String, ink: Color, enabled: Boolean, alignment: Alignment, busy: Boolean = false, onClick: () -> Unit) {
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

/** Back, the page's name, then Save draft (new) or Save (off air), and the station's menu once it exists. */
@Composable
private fun EditorBar(editor: StationEditor, signedIn: Boolean, onBack: () -> Unit, actions: EditorActions) {
    AppBarRow {
        ActionIcon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(Res.string.cd_back), onClick = onBack)
        AppBarTitle(stringResource(if (editor.isNew) Res.string.ymix_new_station else Res.string.ymix_edit_station))
        val onAir = editor.mine?.station?.onAir == true
        if (!onAir && editor.loaded && !editor.draftOnly) {
            TextButton(onClick = actions::save, enabled = editor.canSave && (editor.dirty || editor.isNew)) {
                Text(
                    editor.saveLabel(),
                    style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold),
                    color = if (editor.canSave && (editor.dirty || editor.isNew)) YmixAccentInk else DesignColors.InkFaint,
                )
            }
        }
        if (!editor.isNew && signedIn) {
            Box {
                var open by remember { mutableStateOf(false) }
                ActionIcon(Icons.Default.MoreVert, stringResource(Res.string.cd_more), onClick = { open = true })
                DropdownMenu(open, onDismissRequest = { open = false }) {
                    if (onAir) {
                        DropdownMenuItem(
                            text = { Text(stringResource(Res.string.ymix_stop_station)) },
                            onClick = {
                                open = false
                                actions.ask(EditorDialog.Stop)
                            },
                        )
                    }
                    DropdownMenuItem(
                        text = { Text(stringResource(Res.string.ymix_delete_station), color = RefusalInk) },
                        onClick = {
                            open = false
                            actions.ask(EditorDialog.Delete)
                        },
                    )
                }
            }
        }
    }
}

/** Phone (ST-create.dc.html): the fields and the playlist in one list, the button fixed at the foot. */
@Composable
internal fun PhoneEditor(editor: StationEditor, onAdd: () -> Unit, onCountry: () -> Unit, onLoadMore: () -> Unit, primary: EditorPrimary) {
    val list = rememberLazyListState()
    val drag = rememberReorderDragState(list, indexOffset = 2) { from, to -> editor.move(from, to) }
    Column(Modifier.fillMaxSize()) {
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), state = list, contentPadding = PaddingValues(bottom = DesignSpacing.Space16)) {
            item(key = "fields") {
                Column(
                    Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space8),
                    verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
                ) {
                    TitleField(editor)
                    CountryField(editor, onCountry)
                    MadeNotes(editor, onLoadMore)
                }
            }
            item(key = "header") {
                PlaylistHeader(
                    editor,
                    onAdd,
                    stacked = true,
                    Modifier.padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space24, bottom = DesignSpacing.Space8),
                )
            }
            playlistRows(editor, drag)
        }
        EditorFooter(primary, stacked = true)
    }
}

/** Tablet landscape (ST-create-tablet-landscape.dc.html): the fields and the button in a card, the playlist in another. */
@Composable
internal fun LandscapeEditor(editor: StationEditor, onAdd: () -> Unit, onCountry: () -> Unit, onLoadMore: () -> Unit, primary: EditorPrimary) {
    Row(
        Modifier.fillMaxSize().padding(
            start = DesignSpacing.MarginExpanded,
            end = DesignSpacing.MarginExpanded,
            top = DesignSpacing.Space8,
            bottom = DesignSpacing.MarginExpanded + LocalMiniPlayerInset.current,
        ),
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space24),
    ) {
        EditorCard(Modifier.weight(CreatorMetrics.LandscapeFormShare).fillMaxHeight()) {
            Column(Modifier.padding(DesignSpacing.Space24).fillMaxHeight(), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16)) {
                TitleField(editor)
                CountryField(editor, onCountry)
                MadeNotes(editor, onLoadMore)
                Spacer(Modifier.weight(1f))
                val draft = primary.draft
                if (draft != null) {
                    DraftButtons(primary, draft, Modifier.fillMaxWidth(), busy = editor.busy)
                } else {
                    if (!primary.onAir) GoingLiveNote(primary.liveCost)
                    AccentPill(primary.label, primary.onClick, Modifier.fillMaxWidth(), icon = primary.icon(), enabled = primary.enabled, busy = primary.busy)
                }
            }
        }
        EditorCard(Modifier.weight(1f - CreatorMetrics.LandscapeFormShare).fillMaxHeight()) {
            PlaylistPanel(editor, onAdd, Modifier.fillMaxSize())
        }
    }
}

/** Tablet portrait (ST-create-tablet-portrait.dc.html): title and country side by side, the playlist under, the footer at the foot. */
@Composable
internal fun PortraitEditor(editor: StationEditor, onAdd: () -> Unit, onCountry: () -> Unit, onLoadMore: () -> Unit, primary: EditorPrimary) {
    Column(Modifier.fillMaxSize()) {
        Column(
            Modifier.weight(1f).fillMaxWidth().padding(start = DesignSpacing.MarginExpanded, end = DesignSpacing.MarginExpanded, top = DesignSpacing.Space8),
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space24),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16)) {
                Row(horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16)) {
                    Box(Modifier.weight(PORTRAIT_TITLE_SHARE)) { TitleField(editor) }
                    Box(Modifier.weight(1f)) { CountryField(editor, onCountry) }
                }
                val made = editor.made
                if (made != null || editor.draftOnly) {
                    Row(horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16)) {
                        made?.let { Box(Modifier.weight(1f)) { MadeFromNote(it, editor, onLoadMore) } }
                        if (editor.draftOnly) Box(Modifier.weight(1f)) { DraftRule(editor) }
                    }
                }
            }
            EditorCard(Modifier.weight(1f).fillMaxWidth()) { PlaylistPanel(editor, onAdd, Modifier.fillMaxSize()) }
        }
        Spacer(Modifier.height(DesignSpacing.Space16))
        EditorFooter(primary, stacked = false)
    }
}

@Composable
private fun EditorCard(modifier: Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.clip(RoundedCornerShape(StationMetrics.PanelCorner)).background(DesignColors.SettingsCard), content = content)
}

/** The tablets' playlist card: its title, count and length, the buttons, then the rows. */
@Composable
private fun PlaylistPanel(editor: StationEditor, onAdd: () -> Unit, modifier: Modifier) {
    val list = rememberLazyListState()
    val drag = rememberReorderDragState(list, indexOffset = 0) { from, to -> editor.move(from, to) }
    Column(modifier) {
        PlaylistHeader(editor, onAdd, stacked = false, Modifier.padding(start = DesignSpacing.Space24, end = DesignSpacing.Space16, top = DesignSpacing.Space16, bottom = DesignSpacing.Space8))
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), state = list, contentPadding = PaddingValues(bottom = DesignSpacing.Space8)) {
            playlistRows(editor, drag)
        }
    }
}

/** "TITLE", the field with its "16/60", and what a title is for. */
@Composable
private fun TitleField(editor: StationEditor) {
    Column(verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
        CreatorLabel(stringResource(Res.string.ymix_station_title_label))
        Row(
            Modifier.creatorField().padding(horizontal = DesignSpacing.Space16 - DesignSpacing.Space2),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
        ) {
            BasicTextField(
                value = editor.title,
                onValueChange = editor::typeTitle,
                singleLine = true,
                textStyle = TextStyle(fontSize = 15.sp, color = DesignColors.InkStrong),
                cursorBrush = SolidColor(DesignColors.Accent),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
                modifier = Modifier.weight(1f).tvTextFieldDpad(singleLine = true),
                decorationBox = { inner ->
                    Box(contentAlignment = Alignment.CenterStart) {
                        if (editor.title.text.isEmpty()) {
                            Text(stringResource(Res.string.ymix_station_title_placeholder), style = TextStyle(fontSize = 15.sp, color = DesignColors.InkFaint), maxLines = 1)
                        }
                        inner()
                    }
                },
            )
            MediaLtr {
                Text(
                    "${codePointCount(editor.title.text)}/${StationEditor.MAX_TITLE}",
                    style = TextStyle(fontSize = 13.sp, color = DesignColors.InkFaint, fontFeatureSettings = "tnum"),
                )
            }
        }
        Text(stringResource(Res.string.ymix_station_title_hint), style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft))
    }
}

/** "COUNTRY · OPTIONAL": the country chosen with its badge and a clear button, or the way to choose one. */
@Composable
private fun CountryField(editor: StationEditor, onPick: () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
        CreatorLabel(stringResource(Res.string.ymix_station_country_label))
        val country = editor.country
        Row(
            Modifier.creatorField().clickable(role = Role.Button, onClick = onPick).padding(start = DesignSpacing.Space16 - DesignSpacing.Space2, end = DesignSpacing.Space4),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space2),
        ) {
            if (country != null) {
                CountryBadge(country)
                Text(
                    countryDisplayName(country),
                    style = TextStyle(fontSize = 15.sp, color = DesignColors.InkStrong),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                ActionIcon(Icons.Default.Close, stringResource(Res.string.ymix_cd_clear_country), iconSize = CreatorMetrics.LineIcon, tint = DesignColors.InkMuted) {
                    editor.country = null
                }
            } else {
                Text(
                    stringResource(Res.string.ymix_choose_country),
                    style = TextStyle(fontSize = 15.sp, color = DesignColors.InkFaint),
                    maxLines = 1,
                    modifier = Modifier.weight(1f),
                )
                Icon(Icons.Default.ExpandMore, null, Modifier.padding(end = DesignSpacing.Space8).size(CreatorMetrics.LineIcon + DesignSpacing.Space2), tint = DesignColors.InkMuted)
            }
        }
    }
}

/**
 * The playlist's heading with its count and length ("✓ 16 videos · 1 h 04 min"), or how many more it needs to go live,
 * and Add videos and Shuffle: under the heading on a phone ([stacked]), beside it on a tablet.
 */
@Composable
private fun PlaylistHeader(editor: StationEditor, onAdd: () -> Unit, stacked: Boolean, modifier: Modifier) {
    val buttons = @Composable {
        ButtonPair(gap = DesignSpacing.Space8 + DesignSpacing.Space2, fill = false) {
            OutlinedPill(stringResource(Res.string.ymix_add_videos), onAdd, icon = Icons.Default.Add)
            OutlinedPill(stringResource(Res.string.ymix_shuffle), editor::shuffle, icon = Icons.Default.Shuffle, enabled = editor.videos.size > 1)
        }
    }
    if (stacked) {
        Column(modifier, verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16 - DesignSpacing.Space4)) {
            FlowRow(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                CreatorLabel(stringResource(Res.string.ymix_station_playlist_heading), Modifier.padding(end = DesignSpacing.Space8))
                PlaylistStatus(editor)
            }
            buttons()
        }
    } else {
        Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space2)) {
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space2)) {
                Text(stringResource(Res.string.ymix_station_playlist), style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong))
                PlaylistStatus(editor)
            }
            buttons()
        }
    }
}

@Composable
private fun PlaylistStatus(editor: StationEditor) {
    val count = editor.videos.size
    val need = StationEditor.MIN_LIVE_VIDEOS - editor.playableCount
    val counted = listOfNotNull(
        pluralStringResource(Res.plurals.ymix_video_count, count, count),
        editor.totalMs.takeIf { it > 0 }?.let { lengthLabel(it) },
    ).joinToString(" · ")
    val more = if (need > 0) pluralStringResource(Res.plurals.ymix_add_more_to_go_live, need, need) else null
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        if (more == null) Icon(Icons.Default.Check, null, Modifier.size(StationMetrics.ChipIcon), tint = YmixAccentInk)
        Text(
            buildAnnotatedString {
                append(counted)
                if (more != null) {
                    append(" · ")
                    withStyle(SpanStyle(color = CantPlayInk, fontWeight = FontWeight.Bold)) { append(more) }
                }
            },
            style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft, fontFeatureSettings = "tnum"),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

private fun LazyListScope.playlistRows(editor: StationEditor, drag: ReorderDragState) {
    if (editor.videos.isEmpty()) {
        item(key = "empty") {
            Text(
                stringResource(Res.string.ymix_playlist_empty),
                style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted),
                modifier = Modifier.padding(horizontal = DesignSpacing.Space24, vertical = DesignSpacing.Space16),
            )
        }
    }
    itemsIndexed(editor.videos, key = { _, video -> video.videoId }) { index, video ->
        PlaylistRow(video, index, drag, onRemove = { editor.remove(video.videoId) })
    }
}

/** A playlist row: its handle, the 16:9 thumbnail, title, "channel · 3:57" and flags, then remove. */
@Composable
private fun PlaylistRow(video: DraftVideo, index: Int, drag: ReorderDragState, onRemove: () -> Unit) {
    val dragging = drag.draggingIndex == index
    val currentIndex by rememberUpdatedState(index)
    Row(
        Modifier.fillMaxWidth()
            .zIndex(if (dragging) 1f else 0f)
            .graphicsLayer { translationY = if (dragging) drag.dragOffset else 0f }
            .then(if (dragging) Modifier.shadow(4.dp).background(DesignColors.SurfaceElevated) else Modifier)
            .padding(start = DesignSpacing.Space4, end = DesignSpacing.Space4, top = DesignSpacing.Space4, bottom = DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Box(
            Modifier.size(CreatorMetrics.RoundButton + DesignSpacing.Space4)
                // Not keyed on the index: each swap moves this row to a new index mid-drag.
                .pointerInput(drag) {
                    detectDragGestures(
                        onDragStart = { drag.start(currentIndex) },
                        onDragEnd = { drag.end() },
                        onDragCancel = { drag.end() },
                    ) { change, amount ->
                        change.consume()
                        drag.drag(amount.y)
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Icon(Icons.Default.DragIndicator, stringResource(Res.string.cd_drag_to_reorder), Modifier.size(CreatorMetrics.LineIcon + DesignSpacing.Space2), tint = DesignColors.InkFaint)
        }
        WideVideoThumb(video.videoId, CreatorMetrics.RowThumbWidth)
        VideoLines(video.claim.title, lengthAndChannel(video.claim.channel, video.claim.durationMs), Modifier.padding(start = DesignSpacing.Space4)) {
            VideoFlags(video.state, video.blockedIn, Modifier.padding(top = DesignSpacing.Space2))
        }
        ActionIcon(Icons.Default.Close, stringResource(Res.string.ymix_cd_remove_video, video.claim.title), iconSize = CreatorMetrics.LineIcon, tint = DesignColors.InkMuted, onClick = onRemove)
    }
}

/** The button: full width on a phone, at the end on a tablet. */
@Composable
private fun EditorFooter(primary: EditorPrimary, stacked: Boolean) {
    Column(Modifier.fillMaxWidth().background(DesignColors.SurfaceDim)) {
        HorizontalDivider(color = DesignColors.Divider)
        val padding = Modifier.padding(
            start = if (stacked) DesignSpacing.Space16 else DesignSpacing.MarginExpanded,
            end = if (stacked) DesignSpacing.Space16 else DesignSpacing.MarginExpanded,
            top = DesignSpacing.Space16 - DesignSpacing.Space4,
            bottom = DesignSpacing.Space16 + LocalMiniPlayerInset.current,
        )
        val draft = primary.draft
        when {
            stacked && draft != null -> DraftButtons(primary, draft, padding.fillMaxWidth(), busy = false)
            stacked -> Column(padding.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(StationMetrics.CardGap)) {
                if (!primary.onAir) GoingLiveNote(primary.liveCost)
                AccentPill(primary.label, primary.onClick, Modifier.fillMaxWidth(), icon = primary.icon(), enabled = primary.enabled, busy = primary.busy)
            }
            draft != null -> Row(padding.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(StationMetrics.CardGap)) {
                Text(
                    pluralStringResource(Res.plurals.ymix_add_more_videos_to_go_live, draft.need, draft.need),
                    style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft),
                    modifier = Modifier.weight(1f),
                )
                DraftButtons(primary, draft, Modifier.width(CreatorMetrics.PortraitDraftWidth * 2 + StationMetrics.CardGap), busy = false)
            }
            else -> Row(padding.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) { if (!primary.onAir) GoingLiveNote(primary.liveCost) }
                AccentPill(primary.label, primary.onClick, Modifier.width(CreatorMetrics.PortraitPrimaryWidth), icon = primary.icon(), enabled = primary.enabled, busy = primary.busy)
            }
        }
    }
}

/** Save draft, then the Go live it can't use yet, sharing the width. */
@Composable
private fun DraftButtons(primary: EditorPrimary, draft: DraftSave, modifier: Modifier, busy: Boolean) {
    ButtonPair(modifier) {
        OutlinedPill(stringResource(Res.string.ymix_save_draft), draft.onClick, Modifier.height(CreatorMetrics.PrimaryHeight), enabled = draft.enabled, busy = busy)
        AccentPill(primary.label, primary.onClick, icon = primary.icon(), enabled = primary.enabled)
    }
}

/** A new station's Made from note and, while it is too short to go live, the draft rule. */
@Composable
private fun MadeNotes(editor: StationEditor, onLoadMore: () -> Unit) {
    editor.made?.let { MadeFromNote(it, editor, onLoadMore) }
    if (editor.draftOnly) DraftRule(editor)
}

/**
 * Where a new station's videos came from, how many it took in that order, and what was left out. From a YouTube
 * playlist, how many of its videos were read, and Load more for its next page while the station has room.
 */
@Composable
private fun MadeFromNote(draft: StationDraft, editor: StationEditor, onLoadMore: () -> Unit) {
    val from = when (val origin = draft.origin) {
        is StationOrigin.Playlist -> origin.name
        StationOrigin.Queue -> stringResource(Res.string.ymix_made_from_queue)
    }
    val taken = draft.videos.videos.size
    val order = when (draft.origin) {
        is StationOrigin.Playlist -> pluralStringResource(Res.plurals.ymix_made_playlist_order, taken, taken)
        StationOrigin.Queue -> pluralStringResource(Res.plurals.ymix_made_queue_order, taken, taken)
    }
    val leftOut = leftOutText(draft.videos)
    val shape = RoundedCornerShape(StationMetrics.CardCorner - DesignSpacing.Space2)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(DesignColors.SurfaceDim).border(1.dp, DesignColors.Divider, shape)
            .padding(horizontal = DesignSpacing.Space16 - DesignSpacing.Space2, vertical = StationMetrics.CardGap),
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2),
    ) {
        Text(boldPart(stringResource(Res.string.ymix_made_from, from), from), style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft))
        draft.read?.let { read ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
                FeedChip(pluralStringResource(Res.plurals.playlist_videos_loaded, read, read), selected = false, onClick = null)
                if (editor.canLoadMore) {
                    val loading = editor.loadingMore
                    FeedChip(stringResource(Res.string.playlist_load_more), selected = true, choice = false, loading = loading, onClick = onLoadMore.takeUnless { loading })
                }
            }
        }
        NoteLine(Icons.Default.Check, YmixAccentInk, order)
        if (leftOut != null) NoteLine(Icons.Outlined.RemoveCircleOutline, DesignColors.InkMuted, stringResource(Res.string.ymix_left_out, leftOut))
    }
}

@Composable
private fun NoteLine(icon: ImageVector, tint: Color, text: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
        Icon(icon, null, Modifier.padding(top = CreatorMetrics.NoteIconDrop).size(StationMetrics.ChipIcon), tint = tint)
        Text(text, style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, color = DesignColors.Ink))
    }
}

/** "2 live streams, and 440 videos past the 200 limit": what a new station left out, null when nothing. */
@Composable
private fun leftOutText(videos: StationVideos): String? {
    val parts = listOfNotNull(
        videos.live.takeIf { it > 0 }?.let { pluralStringResource(Res.plurals.ymix_left_out_live, it, it) },
        videos.pastLimit.takeIf { it > 0 }?.let { pluralStringResource(Res.plurals.ymix_left_out_past_limit, it, it, StationEditor.MAX_VIDEOS) },
        videos.notYouTube.takeIf { it > 0 }?.let { pluralStringResource(Res.plurals.ymix_left_out_not_youtube, it, it) },
    )
    return when (parts.size) {
        0 -> null
        1 -> parts[0]
        2 -> stringResource(Res.string.ymix_list_two, parts[0], parts[1])
        else -> stringResource(Res.string.ymix_list_three, parts[0], parts[1], parts[2])
    }
}

/** A new station under 15 videos goes live once it has them; until then it saves as a draft. */
@Composable
private fun DraftRule(editor: StationEditor) {
    val need = StationEditor.MIN_LIVE_VIDEOS - editor.playableCount
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(StationMetrics.CardCorner - DesignSpacing.Space2)).background(CantPlaySoft)
            .padding(horizontal = DesignSpacing.Space16 - DesignSpacing.Space2, vertical = StationMetrics.CardGap),
        horizontalArrangement = Arrangement.spacedBy(StationMetrics.CardPadding),
    ) {
        Icon(Icons.Outlined.Info, null, Modifier.padding(top = CreatorMetrics.NoteIconDrop).size(CreatorMetrics.LineIcon), tint = CantPlayInk)
        Text(
            pluralStringResource(Res.plurals.ymix_draft_rule, need, StationEditor.MIN_LIVE_VIDEOS, need),
            style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, color = CantPlayNoteInk),
        )
    }
}

/** Over Go live: what going live takes, [liveCost] bought tickets or nothing; nothing shown while it isn't known. */
@Composable
private fun GoingLiveNote(liveCost: Int?) {
    if (liveCost == null) return
    val paid = liveCost > 0
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
        Icon(
            if (paid) Icons.Outlined.ConfirmationNumber else Icons.Outlined.Sensors,
            null,
            Modifier.size(CreatorMetrics.LineIcon - DesignSpacing.Space2),
            tint = DesignColors.InkSoft,
        )
        Text(
            stringResource(if (paid) Res.string.ymix_going_live_ticket else Res.string.ymix_going_live_free),
            style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft),
        )
    }
}

private fun EditorPrimary.icon() = if (onAir) null else Icons.Outlined.Sensors

@Composable
private fun Modifier.creatorField(): Modifier {
    val shape = RoundedCornerShape(CreatorMetrics.FieldCorner)
    return fillMaxWidth().height(CreatorMetrics.FieldHeight).focusClip(shape).background(DesignColors.FieldPill).border(1.dp, DesignColors.Divider, shape)
}

/** Tablet portrait: the title field's width to the country field's. */
private const val PORTRAIT_TITLE_SHARE = 1.6f
