package io.ymusic.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cookie_protect_skip
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.dialog_ok
import io.ymusic.ui.resources.dialog_ok_done
import io.ymusic.ui.resources.legacy_import_confirm
import io.ymusic.ui.resources.legacy_import_desc
import io.ymusic.ui.resources.legacy_import_empty
import io.ymusic.ui.resources.legacy_import_folders_desc
import io.ymusic.ui.resources.legacy_import_folders_title
import io.ymusic.ui.resources.legacy_import_hint
import io.ymusic.ui.resources.legacy_import_no_storage
import io.ymusic.ui.resources.legacy_import_searches
import io.ymusic.ui.resources.legacy_import_title
import io.ymusic.ui.resources.legacy_import_update_first
import io.ymusic.ui.resources.library_add_folder
import io.ymusic.ui.resources.library_tab_playlists
import io.ymusic.ui.resources.playlist_top_tracks
import io.ymusic.ui.resources.section_play_again
import io.ymusic.ui.resources.section_settings
import io.ymusic.ui.resources.settings_sponsor_block
import io.ymusic.ui.strings.StringResource
import io.ymusic.ui.strings.stringResource

private val LegacyCategory.label: StringResource
    get() = when (this) {
        LegacyCategory.History -> Res.string.playlist_top_tracks
        LegacyCategory.Playlists -> Res.string.library_tab_playlists
        LegacyCategory.Queues -> Res.string.section_play_again
        LegacyCategory.Searches -> Res.string.legacy_import_searches
        LegacyCategory.SponsorBlock -> Res.string.settings_sponsor_block
        LegacyCategory.Settings -> Res.string.section_settings
    }

/** The import from YMusic V3 ([LegacyImportController]); its app-start prompt waits while [otherPrompt] is up. */
@Composable
internal fun LegacyImportDialog(graph: AppGraph, otherPrompt: Boolean) {
    val controller = graph.legacyImport ?: return
    LaunchedEffect(controller) { controller.promptOnce() }
    val stage by controller.stage.collectAsStateWithLifecycle()
    val busy by controller.busy.collectAsStateWithLifecycle()
    when (val current = stage) {
        null -> Unit
        is LegacyImportStage.Choose -> if (!current.prompted || !otherPrompt) ChooseDialog(current, busy, controller)
        LegacyImportStage.UpdateFirst -> LegacyDialog(
            title = Res.string.legacy_import_title,
            onDismiss = controller::dismiss,
            buttons = { TextButton(onClick = controller::dismiss) { Text(stringResource(Res.string.dialog_ok), color = DesignColors.Accent) } },
        ) { BodyText(stringResource(Res.string.legacy_import_update_first)) }
        is LegacyImportStage.AddFolders -> AddFoldersDialog(current.paths, graph.scans.running, controller)
    }
}

@Composable
private fun ChooseDialog(stage: LegacyImportStage.Choose, busy: Boolean, controller: LegacyImportController) {
    var picked by remember(stage.categories) { mutableStateOf(stage.categories.toSet()) }
    val dismiss = { if (!busy) controller.dismiss() }
    LegacyDialog(
        title = Res.string.legacy_import_title,
        onDismiss = dismiss,
        dismissOnClickOutside = false,
        buttons = {
            if (stage.categories.isEmpty()) {
                TextButton(onClick = dismiss) { Text(stringResource(Res.string.dialog_ok), color = DesignColors.Accent) }
                return@LegacyDialog
            }
            if (busy) CircularProgressIndicator(Modifier.size(18.dp), color = DesignColors.Accent, strokeWidth = 2.dp)
            DialogSecondaryButton(
                stringResource(if (stage.prompted) Res.string.cookie_protect_skip else Res.string.dialog_cancel),
                enabled = !busy,
                onClick = dismiss,
            )
            val enabled = !busy && picked.isNotEmpty()
            TextButton(enabled = enabled, onClick = { controller.import(picked) }) {
                Text(stringResource(Res.string.legacy_import_confirm), color = if (enabled) DesignColors.Accent else DesignColors.InkFaint)
            }
        },
    ) {
        BodyText(stringResource(if (stage.categories.isEmpty()) Res.string.legacy_import_empty else Res.string.legacy_import_desc))
        for (category in stage.categories) {
            CheckRow(
                checked = category in picked,
                enabled = !busy,
                onToggle = { picked = if (category in picked) picked - category else picked + category },
            ) {
                Text(stringResource(category.label), Modifier.weight(1f), style = TextStyle(fontSize = 14.sp, color = DesignColors.Ink))
                Text(
                    category.count(stage.info).toString(),
                    Modifier.padding(end = DesignSpacing.Space8),
                    style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSecondary),
                )
            }
        }
        if (!stage.info.storageGranted) BodyText(stringResource(Res.string.legacy_import_no_storage), secondary = true)
        stage.error?.let { BodyText(errorMessage(it), color = MaterialTheme.colorScheme.error) }
    }
}

@Composable
private fun AddFoldersDialog(paths: List<String>, scanning: Boolean, controller: LegacyImportController) {
    LegacyDialog(
        title = Res.string.legacy_import_folders_title,
        onDismiss = controller::dismiss,
        dismissOnClickOutside = false,
        buttons = {
            if (scanning) CircularProgressIndicator(Modifier.size(18.dp), color = DesignColors.Accent, strokeWidth = 2.dp)
            DialogSecondaryButton(stringResource(Res.string.dialog_ok_done), onClick = controller::dismiss)
            TextButton(enabled = !scanning, onClick = controller::addFolder) {
                Text(stringResource(Res.string.library_add_folder), color = if (scanning) DesignColors.InkFaint else DesignColors.Accent)
            }
        },
    ) {
        BodyText(stringResource(Res.string.legacy_import_folders_desc))
        for (path in paths) BodyText(path.removePrefix("/storage/emulated/0/"), secondary = true)
    }
}

@Composable
private fun LegacyDialog(
    title: StringResource,
    onDismiss: () -> Unit,
    dismissOnClickOutside: Boolean = true,
    buttons: @Composable RowScope.() -> Unit,
    body: @Composable ColumnScope.() -> Unit,
) {
    val scroll = rememberScrollState()
    ElevatedBarDialog(
        title = stringResource(title),
        onDismiss = onDismiss,
        dismissOnClickOutside = dismissOnClickOutside,
        canScrollBackward = scroll.canScrollBackward,
        canScrollForward = scroll.canScrollForward,
        maxWidth = 420.dp,
        buttons = buttons,
    ) {
        Column(Modifier.fillMaxWidth().verticalScroll(scroll).padding(vertical = DesignSpacing.Space8), content = body)
    }
}

@Composable
private fun BodyText(text: String, secondary: Boolean = false, color: Color = if (secondary) DesignColors.InkSecondary else DesignColors.Ink) {
    Text(
        text,
        style = TextStyle(fontSize = if (secondary) 13.sp else 14.sp, lineHeight = 20.sp, color = color),
        modifier = Modifier.padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space8),
    )
}

/** Settings' "Import from YMusic V3", while that app is on this device. */
@Composable
internal fun LegacyImportRow(graph: AppGraph) {
    val controller = graph.legacyImport ?: return
    val state by produceState(LegacyAppState.Missing, controller) { value = controller.appState() }
    if (state == LegacyAppState.Missing) return
    val busy by controller.busy.collectAsStateWithLifecycle()
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(enabled = !busy, onClick = controller::open)
            .padding(horizontal = DesignSpacing.SettingsRowHorizontal, vertical = DesignSpacing.SettingsRowVertical),
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                stringResource(Res.string.legacy_import_title),
                style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.Ink),
            )
            Text(
                stringResource(Res.string.legacy_import_hint),
                style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSecondary),
                modifier = Modifier.padding(top = DesignSpacing.Space2),
            )
        }
        if (busy) CircularProgressIndicator(Modifier.size(18.dp), color = DesignColors.Accent, strokeWidth = 2.dp)
    }
}
