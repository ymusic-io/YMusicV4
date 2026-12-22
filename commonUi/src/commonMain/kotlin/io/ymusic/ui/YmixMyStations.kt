package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.outlined.Sensors
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_back
import io.ymusic.ui.resources.ymix_add_more_to_go_live
import io.ymusic.ui.resources.ymix_create_station
import io.ymusic.ui.resources.ymix_drafts_heading
import io.ymusic.ui.resources.ymix_edit
import io.ymusic.ui.resources.ymix_go_live
import io.ymusic.ui.resources.ymix_likes_kept
import io.ymusic.ui.resources.ymix_listening
import io.ymusic.ui.resources.ymix_mine_empty
import io.ymusic.ui.resources.ymix_mine_signed_out
import io.ymusic.ui.resources.ymix_my_stations
import io.ymusic.ui.resources.ymix_off_admin
import io.ymusic.ui.resources.ymix_off_air
import io.ymusic.ui.resources.ymix_off_air_heading
import io.ymusic.ui.resources.ymix_off_idle
import io.ymusic.ui.resources.ymix_off_stopped
import io.ymusic.ui.resources.ymix_off_unplayable
import io.ymusic.ui.resources.ymix_on_air_heading
import io.ymusic.ui.resources.ymix_on_air_now
import io.ymusic.ui.resources.ymix_ready_to_go_live
import io.ymusic.ui.resources.ymix_sign_in
import io.ymusic.ui.resources.ymix_station_listened
import io.ymusic.ui.resources.ymix_station_live_rule
import io.ymusic.ui.resources.ymix_video_count
import io.ymusic.ui.resources.ymix_videos_of
import io.ymusic.ymix.YmixMyStation
import io.ymusic.ymix.YmixRefusal
import io.ymusic.ymix.YmixStationOffReason
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.getString
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource

/**
 * My stations (ST-mine*.dc.html): the account's stations on air, off air and never live, and Create station. Signed out,
 * the way to sign in.
 */
@Composable
internal fun MyStationsScreen(graph: AppGraph, ymix: YmixServices, voting: YmixVoting, onBack: () -> Unit, onCreate: () -> Unit) {
    val ui = ymix.stationsUi
    val mine = ui.mine
    val log = remember(graph) { graph.logger?.fork("ymix-my-stations") }
    val say = LocalSnackbar.current
    val scope = rememberCoroutineScope()
    val accountId = ui.accountId
    LaunchedEffect(mine, accountId) { if (accountId != null) mine.refresh() }
    LocalRefreshRequests.current?.let { requests -> LaunchedEffect(requests, mine) { requests.collect { mine.refresh() } } }
    val me by ymix.room.me.collectAsStateWithLifecycle()
    var goLive by remember { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var size by rememberScreenSize()
    val layout = stationScreenLayout(size)

    ReplaceAppBar(enabled = true) {
        AppBarRow {
            ActionIcon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(Res.string.cd_back), onClick = onBack)
            AppBarTitle(stringResource(Res.string.ymix_my_stations))
        }
    }
    val actions = MineActions(
        asking = asking,
        onOpen = { ui.openStation(it.station.id, it.station) },
        onEdit = { ui.openEditor(it.station.id, it.station) },
        onGoLive = { station ->
            val id = station.station.id
            if (asking == null) {
                asking = id
                scope.launch {
                    try {
                        stationCall(log, "station live cost", say) { if (voting.canAskGoLive(id)) goLive = id }
                    } finally {
                        asking = null
                    }
                }
            }
        },
        onCreate = onCreate,
    )
    val density = LocalDensity.current
    Box(Modifier.fillMaxSize().background(DesignColors.Surface).onSizeChanged { size = with(density) { it.toSize().toDpSize() } }) {
        val items = mine.items
        val failure = mine.failure
        when {
            accountId == null -> SignedOutMine { voting.showAccount = true }
            items == null && failure != null -> ListMessage(failure.resolve(), onRetry = mine::refresh)
            items == null -> ListSpinner()
            else -> {
                val view = MineView(items)
                when (layout) {
                    StationListLayout.Phone -> PhoneMine(view, actions)
                    StationListLayout.TabletLandscape -> LandscapeMine(view, actions)
                    StationListLayout.TabletPortrait -> PortraitMine(view, actions)
                }
            }
        }
    }
    mine.items?.firstOrNull { it.station.id == goLive }?.let { station ->
        GoLiveDialog(
            station.station.title,
            liveCost = station.liveCost,
            tickets = me?.paidTickets,
            busy = busy,
            onConfirm = {
                if (busy) return@GoLiveDialog
                busy = true
                scope.launch {
                    try {
                        val refused = { refusal: YmixRefusal -> voting.goLiveRefused(refusal).also { if (it) goLive = null } }
                        val went = stationCall(log, "station go live", say, refused) { mine.onAirChanged(ymix.stations.goLive(station.station.id)) }
                        if (went) {
                            goLive = null
                            say(getString(Res.string.ymix_on_air_now, station.station.title))
                        }
                    } finally {
                        busy = false
                    }
                }
            },
            onDismiss = { goLive = null },
        )
    }
}

/** What My stations' rows and buttons do; [asking] is the station whose Go live is reading what it takes. */
internal class MineActions(
    val asking: String?,
    val onOpen: (YmixMyStation) -> Unit,
    val onEdit: (YmixMyStation) -> Unit,
    val onGoLive: (YmixMyStation) -> Unit,
    val onCreate: () -> Unit,
)

/** The account's stations sorted into the board's sections. */
internal class MineView(items: List<YmixMyStation>) {
    val onAir = items.filter { it.station.onAir }
    val offAir = items.filter { !it.station.onAir && it.offReason != YmixStationOffReason.NEW }
    val drafts = items.filter { !it.station.onAir && it.offReason == YmixStationOffReason.NEW }
    val empty = items.isEmpty()
}

@Composable
private fun SignedOutMine(onSignIn: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(DesignSpacing.Space24).padding(bottom = LocalMiniPlayerInset.current),
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(Icons.Outlined.Sensors, null, Modifier.size(StationMetrics.StateIcon), tint = DesignColors.InkFaint)
        Text(stringResource(Res.string.ymix_mine_signed_out), style = TextStyle(fontSize = 15.sp, color = DesignColors.InkMuted, textAlign = TextAlign.Center))
        AccentPill(stringResource(Res.string.ymix_sign_in), onSignIn, height = CreatorMetrics.CompactPrimaryHeight)
    }
}

/** Phone (ST-mine.dc.html): one list, Create station fixed at the foot. */
@Composable
internal fun PhoneMine(view: MineView, actions: MineActions) {
    Column(Modifier.fillMaxSize()) {
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space8, bottom = DesignSpacing.Space16)) {
            stationSections(view, actions)
        }
        Column(Modifier.fillMaxWidth().background(DesignColors.SurfaceDim)) {
            HorizontalDivider(color = DesignColors.Divider)
            Column(
                Modifier.padding(
                    start = DesignSpacing.Space16,
                    end = DesignSpacing.Space16,
                    top = DesignSpacing.Space16 - DesignSpacing.Space4,
                    bottom = DesignSpacing.Space16 + LocalMiniPlayerInset.current,
                ),
                verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                AccentPill(stringResource(Res.string.ymix_create_station), actions.onCreate, Modifier.fillMaxWidth(), icon = Icons.Default.Add)
                TicketNote(TextAlign.Center)
            }
        }
    }
}

/** Tablet landscape (ST-mine-tablet-landscape.dc.html): Create station on the left, the stations on the right. */
@Composable
internal fun LandscapeMine(view: MineView, actions: MineActions) {
    Row(
        Modifier.fillMaxSize().padding(start = DesignSpacing.MarginExpanded, end = DesignSpacing.MarginExpanded, top = DesignSpacing.Space8),
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space24),
    ) {
        Column(Modifier.width(CreatorMetrics.MineSideWidth), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16)) {
            AccentPill(stringResource(Res.string.ymix_create_station), actions.onCreate, Modifier.fillMaxWidth(), icon = Icons.Default.Add)
            TicketNote()
        }
        LazyColumn(
            Modifier.weight(1f).fillMaxHeight(),
            contentPadding = PaddingValues(bottom = DesignSpacing.MarginExpanded + LocalMiniPlayerInset.current),
        ) {
            stationSections(view, actions)
        }
    }
}

/** Tablet portrait (ST-mine-tablet-portrait.dc.html): the stations, Create station at the foot. */
@Composable
internal fun PortraitMine(view: MineView, actions: MineActions) {
    Column(Modifier.fillMaxSize()) {
        LazyColumn(
            Modifier.weight(1f).fillMaxWidth(),
            contentPadding = PaddingValues(start = DesignSpacing.MarginExpanded, end = DesignSpacing.MarginExpanded, top = DesignSpacing.Space8, bottom = DesignSpacing.Space16),
        ) {
            stationSections(view, actions)
        }
        Column(Modifier.fillMaxWidth().background(DesignColors.SurfaceDim)) {
            HorizontalDivider(color = DesignColors.Divider)
            Row(
                Modifier.padding(
                    start = DesignSpacing.MarginExpanded,
                    end = DesignSpacing.MarginExpanded,
                    top = DesignSpacing.Space16 - DesignSpacing.Space4,
                    bottom = DesignSpacing.Space16 + LocalMiniPlayerInset.current,
                ),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space24),
            ) {
                Box(Modifier.weight(1f)) { TicketNote() }
                AccentPill(stringResource(Res.string.ymix_create_station), actions.onCreate, Modifier.width(CreatorMetrics.PortraitPrimaryWidth), icon = Icons.Default.Add)
            }
        }
    }
}

private fun LazyListScope.stationSections(view: MineView, actions: MineActions) {
    if (view.empty) {
        item(key = "empty") {
            Text(
                stringResource(Res.string.ymix_mine_empty),
                style = TextStyle(fontSize = 15.sp, color = DesignColors.InkMuted),
                modifier = Modifier.padding(vertical = DesignSpacing.Space24),
            )
        }
        return
    }
    var top = true
    fun section(key: String, title: org.jetbrains.compose.resources.StringResource, rows: List<YmixMyStation>, row: @Composable (YmixMyStation) -> Unit) {
        if (rows.isEmpty()) return
        val pad = if (top) DesignSpacing.Space8 else DesignSpacing.Space24
        top = false
        item(key = "h:$key") { CreatorLabel(stringResource(title), Modifier.padding(top = pad, bottom = DesignSpacing.Space8)) }
        items(rows, key = { "$key:${it.station.id}" }) { row(it) }
    }
    section("on", Res.string.ymix_on_air_heading, view.onAir) { OnAirRow(it, actions) }
    section("off", Res.string.ymix_off_air_heading, view.offAir) { OffAirRow(it, actions) }
    section("draft", Res.string.ymix_drafts_heading, view.drafts) { DraftRow(it, actions) }
}

/** A row of My stations: the station's picture, title and [line], then [end]. */
@Composable
private fun MineRow(station: YmixMyStation, line: String, onClick: () -> Unit, end: @Composable () -> Unit) {
    Row(
        Modifier.fillMaxWidth().focusClip(RoundedCornerShape(StationMetrics.ThumbCorner)).clickable(role = Role.Button, onClick = onClick)
            .padding(vertical = DesignSpacing.Space8, horizontal = DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(StationMetrics.CardGap),
    ) {
        StationThumb(station.station, Modifier.size(StationMetrics.RowThumbWidth), corner = StationMetrics.SmallThumbCorner)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
            Text(station.station.title, style = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(line, style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft, fontFeatureSettings = "tnum"), maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        end()
    }
}

@Composable
private fun OnAirRow(mine: YmixMyStation, actions: MineActions) {
    val line = stringResource(Res.string.ymix_listening, formatCount(mine.station.listeners)) + " · " + stringResource(Res.string.ymix_station_listened, compactCount(mine.station.listened))
    MineRow(mine, line, { actions.onOpen(mine) }) {
        Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, Modifier.size(CreatorMetrics.LineIcon + DesignSpacing.Space4), tint = DesignColors.InkMuted)
    }
}

@Composable
private fun OffAirRow(mine: YmixMyStation, actions: MineActions) {
    val why = when (mine.offReason) {
        YmixStationOffReason.STOPPED -> stringResource(Res.string.ymix_off_stopped)
        YmixStationOffReason.ADMIN -> stringResource(Res.string.ymix_off_admin)
        YmixStationOffReason.UNPLAYABLE -> stringResource(Res.string.ymix_off_unplayable)
        YmixStationOffReason.IDLE -> stringResource(Res.string.ymix_off_idle)
        else -> stringResource(Res.string.ymix_off_air)
    }
    val likes = mine.station.likes.takeIf { it > 0 }?.let { pluralStringResource(Res.plurals.ymix_likes_kept, it, compactCount(it)) }
    MineRow(mine, listOfNotNull(why, likes).joinToString(" · "), { actions.onOpen(mine) }) {
        if (mine.offReason != YmixStationOffReason.ADMIN) OutlinedPill(stringResource(Res.string.ymix_go_live), { actions.onGoLive(mine) }, icon = Icons.Outlined.Sensors, busy = actions.asking == mine.station.id)
    }
}

@Composable
private fun DraftRow(mine: YmixMyStation, actions: MineActions) {
    val need = StationEditor.MIN_LIVE_VIDEOS - mine.videoCount
    val line = if (need > 0) {
        stringResource(Res.string.ymix_videos_of, mine.videoCount, StationEditor.MIN_LIVE_VIDEOS) + " · " + pluralStringResource(Res.plurals.ymix_add_more_to_go_live, need, need)
    } else {
        pluralStringResource(Res.plurals.ymix_video_count, mine.videoCount, mine.videoCount) + " · " + stringResource(Res.string.ymix_ready_to_go_live)
    }
    MineRow(mine, line, { actions.onEdit(mine) }) {
        OutlinedPill(stringResource(Res.string.ymix_edit), { actions.onEdit(mine) }, icon = Icons.Default.Edit)
    }
}

@Composable
private fun TicketNote(align: TextAlign = TextAlign.Start) {
    Text(stringResource(Res.string.ymix_station_live_rule), style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft, textAlign = align))
}
