package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.ExpandMore
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.SwapVert
import androidx.compose.material.icons.outlined.Sensors
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_back
import io.ymusic.ui.resources.cd_menu
import io.ymusic.ui.resources.cd_sort
import io.ymusic.ui.resources.retry
import io.ymusic.ui.resources.ymix_all_countries
import io.ymusic.ui.resources.ymix_create_station
import io.ymusic.ui.resources.ymix_my_stations
import io.ymusic.ui.resources.ymix_search_stations
import io.ymusic.ui.resources.ymix_sort_liked
import io.ymusic.ui.resources.ymix_sort_liked_hint
import io.ymusic.ui.resources.ymix_sort_listening
import io.ymusic.ui.resources.ymix_sort_listening_hint
import io.ymusic.ui.resources.ymix_sort_newest
import io.ymusic.ui.resources.ymix_sort_newest_hint
import io.ymusic.ui.resources.ymix_sort_popular
import io.ymusic.ui.resources.ymix_sort_popular_hint
import io.ymusic.ui.resources.ymix_sort_recommended
import io.ymusic.ui.resources.ymix_sort_recommended_hint
import io.ymusic.ui.resources.ymix_stations_empty
import io.ymusic.ymix.YmixStation
import io.ymusic.ymix.YmixStationSort
import io.ymusic.ymusicaccount.YmusicAccountState
import kotlinx.coroutines.flow.distinctUntilChanged
import org.jetbrains.compose.resources.StringResource
import org.jetbrains.compose.resources.stringResource

/**
 * The ymix section (ST-*.dc.html): the station list, with the pages opened over it (search, a station, and the
 * creator's My stations and editor). Back walks the pages down to the list. Create station signed out, here or from a
 * playlist or the queue ([YmixStationsUi.pendingCreate]), asks to sign in first and opens the new station's editor once
 * that sign-in went through.
 */
@Composable
internal fun YmixStationsSection(graph: AppGraph, ymix: YmixServices, onDownload: ((String, Pager) -> Unit)?) {
    val ui = ymix.stationsUi
    val room = ymix.room
    val log = remember(graph) { graph.logger?.fork("ymix-stations") }
    val say = LocalSnackbar.current
    val voting = rememberYmixVoting(graph, ymix, log)
    val clock = remember(room) { YmixClock(room::serverNow) }
    val me by room.me.collectAsStateWithLifecycle()
    LaunchedEffect(ymix) {
        ymix.purchases?.outcomes?.collect { outcome ->
            if (!voting.showStore) say(loadStoreOutcomeText(outcome))
        }
    }
    val roomState = room.state.collectAsStateWithLifecycle()
    val freeTicketMs by remember(roomState) { derivedStateOf { roomState.value.rules.freeTicketMs } }
    var createAfterSignIn by remember(voting) { mutableStateOf<(() -> Unit)?>(null) }
    val create: () -> Unit = remember(ui, voting) {
        {
            if (voting.signedIn) {
                ui.openCreate()
            } else {
                createAfterSignIn = { ui.openCreate() }
                voting.showAccount = true
            }
        }
    }
    val pendingCreate = ui.pendingCreate
    LaunchedEffect(pendingCreate) {
        if (pendingCreate == null) return@LaunchedEffect
        ui.pendingCreate = null
        if (voting.signedIn) {
            ui.openCreate(pendingCreate)
        } else {
            createAfterSignIn = { ui.openCreate(pendingCreate) }
            voting.showAccount = true
        }
    }
    if (voting.showAccount) {
        YmusicAccountInScreen(
            ymix.accounts,
            graph.logger,
            startOnEmail = voting.accountOnEmail,
            ymix = accountYmix(voting, me),
            purchases = ymix.purchases,
            closeOnSignIn = true,
        ) {
            voting.showAccount = false
            voting.accountOnEmail = false
            val then = createAfterSignIn
            createAfterSignIn = null
            if (then != null && voting.signedIn) then()
        }
    } else {
        NestedBackHandler(enabled = ui.pages.isNotEmpty()) { ui.back() }
        when (val page = ui.top) {
            null -> StationListScreen(ymix, onAccount = { voting.showAccount = true }, onCreate = create)
            is StationPage.Search -> key(page) {
                StationSearchScreen(ymix, page.search, onBack = ui::back, onOpen = { ui.openStation(it.id, it) }, onAccount = { voting.showAccount = true })
            }
            is StationPage.Station -> key(page) { StationScreen(graph, ymix, page, voting, onDownload, onBack = ui::back) }
            StationPage.Mine -> MyStationsScreen(graph, ymix, voting, onBack = ui::back, onCreate = create)
            is StationPage.Editor -> key(page) { StationEditorScreen(graph, ymix, page, voting) }
        }
    }
    YmixVotingDialogs(voting, me, clock, freeTicketMs, accountInScreen = true)
}

@Composable
private fun StationListScreen(ymix: YmixServices, onAccount: () -> Unit, onCreate: () -> Unit) {
    val ui = ymix.stationsUi
    val browser = ui.browser
    val account = (ymix.accounts.state.collectAsStateWithLifecycle().value as? YmusicAccountState.SignedIn)?.account
    LaunchedEffect(browser) { browser.show() }
    LocalRefreshRequests.current?.let { requests -> LaunchedEffect(requests, browser) { requests.collect { browser.refresh() } } }
    var size by rememberScreenSize()
    val layout = stationScreenLayout(size)
    val actions = remember(ui, onCreate) {
        StationListActions(
            onSearch = ui::openSearch,
            onOpen = { ui.openStation(it.id, it) },
            onMine = { ui.open(StationPage.Mine) },
            onCreate = onCreate,
            onAccount = onAccount,
        )
    }
    ReplaceAppBar(enabled = true) { StationListBar(layout, account?.nickname, actions) }
    val density = LocalDensity.current
    Box(Modifier.fillMaxSize().background(DesignColors.Surface).onSizeChanged { size = with(density) { it.toSize().toDpSize() } }) {
        StationList(browser, layout, actions)
    }
}

/** What the station list's controls do. */
internal class StationListActions(
    val onSearch: () -> Unit,
    val onOpen: (YmixStation) -> Unit,
    val onMine: () -> Unit,
    val onCreate: () -> Unit,
    val onAccount: () -> Unit,
)

/** The list's app bar: the drawer, the mark, the search (a phone folds it to its icon), then the account. */
@Composable
internal fun StationListBar(layout: StationListLayout, account: String?, actions: StationListActions) {
    if (layout != StationListLayout.Phone) {
        WideStationsBar(account, actions.onAccount, onBack = null) { SearchFieldButton(actions.onSearch, it) }
        return
    }
    AppBarRow {
        StationsBarLead(onBack = null)
        Spacer(Modifier.weight(1f))
        ActionIcon(Icons.Default.Search, stringResource(Res.string.ymix_search_stations), onClick = actions.onSearch)
        AccountButton(account, actions.onAccount, StationMetrics.AccountAvatar)
    }
}

/**
 * A wide screen's app bar, the list's (no [onBack]) and the search page's: the back arrow takes the drawer's place and a
 * live [field] the button's, and nothing else moves.
 */
@Composable
internal fun WideStationsBar(account: String?, onAccount: () -> Unit, onBack: (() -> Unit)?, field: @Composable (Modifier) -> Unit) {
    AppBarRow {
        StationsBarLead(onBack)
        Spacer(Modifier.width(DesignSpacing.Space8))
        Box(Modifier.weight(1f)) { field(Modifier.widthIn(max = StationMetrics.BarSearchMaxWidth).fillMaxWidth()) }
        AccountButton(account, onAccount, StationMetrics.AccountAvatar)
    }
}

/** The drawer's button, or [onBack]'s arrow, and the mark. Beside the rail there is no drawer button: the arrow covers the mark. */
@Composable
private fun StationsBarLead(onBack: (() -> Unit)?) {
    val openDrawer = LocalOpenNavDrawer.current
    val back: @Composable () -> Unit = {
        onBack?.let { ActionIcon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(Res.string.cd_back), onClick = it) }
    }
    if (openDrawer != null) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
            if (onBack != null) back() else ActionIcon(Icons.Default.Menu, stringResource(Res.string.cd_menu), onClick = openDrawer)
            YmixMark(StationsMarkSize)
        }
    } else {
        Box(contentAlignment = Alignment.CenterStart) {
            YmixMark(StationsMarkSize, Modifier.padding(start = DesignSpacing.Space16).alpha(if (onBack != null) 0f else 1f))
            back()
        }
    }
}

private val StationsMarkSize = 20.sp

/** The filter row and the stations, scrolling together under the bar. */
@Composable
internal fun StationList(browser: StationBrowser, layout: StationListLayout, actions: StationListActions) {
    val phone = layout == StationListLayout.Phone
    val miniInset = LocalMiniPlayerInset.current
    val density = LocalDensity.current
    var filtersHeight by remember { mutableStateOf(0.dp) }
    Box(Modifier.fillMaxSize()) {
        StationGrid(
            browser,
            layout,
            actions.onOpen,
            bottom = miniInset + if (phone) StationMetrics.FabHeight + DesignSpacing.Space24 else DesignSpacing.Space16,
        ) {
            StationFilters(browser, layout, actions, Modifier.onSizeChanged { filtersHeight = with(density) { it.height.toDp() } })
        }
        if (browser.items.isEmpty()) {
            val failure = browser.failure
            Box(Modifier.fillMaxSize().padding(top = filtersHeight), contentAlignment = Alignment.Center) {
                when {
                    failure != null -> ListMessage(failure.resolve(), onRetry = browser::refresh)
                    browser.loaded -> ListMessage(stringResource(Res.string.ymix_stations_empty), onRetry = null)
                    else -> ListSpinner()
                }
            }
        }
        if (phone) {
            Fab(
                stringResource(Res.string.ymix_create_station),
                actions.onCreate,
                Modifier.align(Alignment.BottomEnd).padding(end = DesignSpacing.Space16, bottom = miniInset + DesignSpacing.Space16),
            )
        }
    }
}

/** The sort, the country and My stations, wrapping where they don't fit in a row; a wide screen's Create station at the end. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun StationFilters(browser: StationBrowser, layout: StationListLayout, actions: StationListActions, modifier: Modifier) {
    Row(modifier.fillMaxWidth().padding(top = DesignSpacing.Space8), horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
        FlowRow(
            Modifier.weight(1f),
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
        ) {
            SortChip(browser)
            CountryChip(browser)
            MyStationsPill(actions.onMine)
        }
        if (layout != StationListLayout.Phone) CreateButton(actions.onCreate)
    }
}

@Composable
private fun StationGrid(
    browser: StationBrowser,
    layout: StationListLayout,
    onOpen: (YmixStation) -> Unit,
    bottom: Dp,
    filters: @Composable () -> Unit,
) {
    val state = browser.grid
    LaunchedEffect(state, browser) {
        snapshotFlow { (state.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) to browser.items.size }
            .distinctUntilChanged()
            .collect { (last, size) -> if (last > size - LOAD_MORE_AHEAD) browser.loadMore() }
    }
    TrackScroll { state.canScrollBackward }
    StationCardGrid(layout, state, top = 0.dp, bottom = bottom) {
        item(key = "filters", span = { GridItemSpan(maxLineSpan) }) { filters() }
        stationCards(browser.items, layout, onOpen)
        val moreFailure = browser.moreFailure
        if (browser.loadingMore || moreFailure != null) {
            item(key = "more", span = { GridItemSpan(maxLineSpan) }) {
                Box(Modifier.fillMaxWidth().padding(DesignSpacing.Space16), contentAlignment = Alignment.Center) {
                    if (moreFailure != null) {
                        TextButton(onClick = browser::loadMore) { Text(stringResource(Res.string.retry), color = YmixAccentInk) }
                    } else {
                        ListSpinner()
                    }
                }
            }
        }
    }
}

/** The grid station cards stand in: one column on a phone, two beyond, between the screen's margins. */
@Composable
internal fun StationCardGrid(layout: StationListLayout, state: LazyGridState, top: Dp, bottom: Dp, content: LazyGridScope.() -> Unit) {
    val phone = layout == StationListLayout.Phone
    val margin = if (phone) DesignSpacing.Space16 else DesignSpacing.MarginExpanded
    LazyVerticalGrid(
        GridCells.Fixed(if (phone) 1 else 2),
        Modifier.fillMaxSize(),
        state = state,
        contentPadding = PaddingValues(start = margin, top = top, end = margin, bottom = bottom),
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
        verticalArrangement = Arrangement.spacedBy(if (phone) StationMetrics.CardGap - DesignSpacing.Space2 else DesignSpacing.Space16),
        content = content,
    )
}

internal fun LazyGridScope.stationCards(stations: List<YmixStation>, layout: StationListLayout, onOpen: (YmixStation) -> Unit) {
    items(stations, key = { it.id }) { station ->
        when (layout) {
            StationListLayout.Phone -> StationCard(station, onOpen)
            StationListLayout.TabletPortrait -> WideStationCard(station, StationMetrics.CompactWideThumbWidth, onOpen)
            StationListLayout.TabletLandscape -> WideStationCard(station, StationMetrics.WideThumbWidth, onOpen)
        }
    }
}

/** A phone's station card: the square picture beside the title, the creator, what plays and the numbers. */
@Composable
internal fun StationCard(station: YmixStation, onOpen: (YmixStation) -> Unit) {
    Row(
        Modifier.fillMaxWidth().stationCardGround().clickable(role = Role.Button) { onOpen(station) }.padding(StationMetrics.CardPadding),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(StationMetrics.CardGap),
    ) {
        StationThumb(station, Modifier.size(StationMetrics.PhoneThumb))
        StationCardText(station, Modifier.weight(1f))
    }
}

/** A tablet's station card: the 16:9 picture beside the same lines. */
@Composable
internal fun WideStationCard(station: YmixStation, thumbWidth: Dp, onOpen: (YmixStation) -> Unit) {
    Row(
        Modifier.fillMaxWidth().stationCardGround().clickable(role = Role.Button) { onOpen(station) }.padding(StationMetrics.CardPadding),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
    ) {
        WideVideoThumb(station.now?.videoId, thumbWidth, StationMetrics.ThumbCorner)
        StationCardText(station, Modifier.weight(1f))
    }
}

@Composable
private fun StationCardText(station: YmixStation, modifier: Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
        Text(
            station.title,
            style = TextStyle(fontSize = 15.sp, lineHeight = 19.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        CreatorLine(station)
        station.now?.let { NowPlayingLine(it) }
        StationStats(station.listeners, station.listened, station.likes)
    }
}

/** The search field's look, a button that opens the search page. */
@Composable
private fun SearchFieldButton(onClick: () -> Unit, modifier: Modifier) {
    SearchFieldFrame(modifier, onClick = onClick) {
        Text(stringResource(Res.string.ymix_search_stations), style = TextStyle(fontSize = 15.sp, color = DesignColors.InkFaint), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** A grey pill of the filter row. */
@Composable
private fun Pill(onClick: () -> Unit, content: @Composable () -> Unit) {
    Row(
        Modifier.height(StationMetrics.ChipHeight).focusClip(RoundedCornerShape(50)).background(DesignColors.FieldPill)
            .clickable(role = Role.Button, onClick = onClick).padding(start = DesignSpacing.Space8 + DesignSpacing.Space4, end = DesignSpacing.Space8 + DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2),
    ) { content() }
}

@Composable
private fun PillText(text: String) {
    ChipText(text, style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.InkStrong))
}

/** My stations, the creator's way in. */
@Composable
private fun MyStationsPill(onClick: () -> Unit) {
    Pill(onClick) {
        Icon(Icons.Outlined.Sensors, null, Modifier.size(StationMetrics.ChipIcon), tint = DesignColors.InkStrong)
        PillText(stringResource(Res.string.ymix_my_stations))
    }
}

/** The wide filter row's Create station button. */
@Composable
private fun CreateButton(onClick: () -> Unit) {
    Row(
        Modifier.height(StationMetrics.ChipHeight).focusClip(RoundedCornerShape(50)).background(YmixAccent)
            .clickable(role = Role.Button, onClick = onClick).padding(start = DesignSpacing.Space8 + DesignSpacing.Space2, end = DesignSpacing.Space8 + DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
    ) {
        Icon(Icons.Default.Add, null, Modifier.size(StationMetrics.ChipIcon), tint = OnYmixAccent)
        ChipText(stringResource(Res.string.ymix_create_station), style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Bold, color = OnYmixAccent))
    }
}

/** The phone's floating Create station. */
@Composable
private fun Fab(text: String, onClick: () -> Unit, modifier: Modifier) {
    Row(
        modifier.height(StationMetrics.FabHeight).shadow(DesignSpacing.Space8, RoundedCornerShape(50)).focusClip(RoundedCornerShape(50)).background(YmixAccent)
            .clickable(role = Role.Button, onClick = onClick).padding(start = DesignSpacing.Space8 + DesignSpacing.Space4, end = DesignSpacing.Space16),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2),
    ) {
        Icon(Icons.Default.Add, null, Modifier.size(StationMetrics.FabIcon), tint = OnYmixAccent)
        ChipText(text, style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = OnYmixAccent))
    }
}

private val YmixStationSort.label: StringResource
    get() = when (this) {
        YmixStationSort.RECOMMENDED -> Res.string.ymix_sort_recommended
        YmixStationSort.LISTENING -> Res.string.ymix_sort_listening
        YmixStationSort.POPULAR -> Res.string.ymix_sort_popular
        YmixStationSort.LIKED -> Res.string.ymix_sort_liked
        YmixStationSort.NEWEST -> Res.string.ymix_sort_newest
    }

private val YmixStationSort.hint: StringResource
    get() = when (this) {
        YmixStationSort.RECOMMENDED -> Res.string.ymix_sort_recommended_hint
        YmixStationSort.LISTENING -> Res.string.ymix_sort_listening_hint
        YmixStationSort.POPULAR -> Res.string.ymix_sort_popular_hint
        YmixStationSort.LIKED -> Res.string.ymix_sort_liked_hint
        YmixStationSort.NEWEST -> Res.string.ymix_sort_newest_hint
    }

/** The sort, a menu of the orders, each with its one-line explanation; it reads "Sort" while none is chosen (Recommended). */
@Composable
private fun SortChip(browser: StationBrowser) {
    var open by remember { mutableStateOf(false) }
    Box {
        Pill({ open = true }) {
            Icon(Icons.Default.SwapVert, null, Modifier.size(StationMetrics.ChipIcon), tint = DesignColors.InkMuted)
            PillText(stringResource(if (browser.sort == YmixStationSort.RECOMMENDED) Res.string.cd_sort else browser.sort.label))
            Icon(Icons.Default.ExpandMore, null, Modifier.size(StationMetrics.ChipIcon), tint = DesignColors.InkMuted)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            YmixStationSort.entries.forEach { sort ->
                DropdownMenuItem(
                    text = {
                        Column(Modifier.padding(vertical = DesignSpacing.Space4)) {
                            Text(stringResource(sort.label), style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong))
                            Text(stringResource(sort.hint), style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft))
                        }
                    },
                    trailingIcon = if (sort == browser.sort) ({ Icon(Icons.Default.Check, null, tint = YmixAccentInk) }) else null,
                    onClick = {
                        open = false
                        browser.select(sort)
                    },
                )
            }
        }
    }
}

/** The country filter: All countries, then every country with stations on air and how many. */
@Composable
private fun CountryChip(browser: StationBrowser) {
    var open by remember { mutableStateOf(false) }
    val country = browser.country
    Box {
        Pill({
            open = true
            browser.refreshCountries()
        }) {
            country?.let { CountryBadge(it) }
            PillText(country?.let { countryDisplayName(it) } ?: stringResource(Res.string.ymix_all_countries))
            Icon(Icons.Default.ExpandMore, null, Modifier.size(StationMetrics.ChipIcon), tint = DesignColors.InkMuted)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            CountryItem(null, null, selected = country == null) {
                open = false
                browser.selectCountry(null)
            }
            browser.countries?.countries.orEmpty().forEach { entry ->
                CountryItem(entry.country, entry.onAir, selected = entry.country == country) {
                    open = false
                    browser.selectCountry(entry.country)
                }
            }
        }
    }
}

@Composable
private fun CountryItem(code: String?, onAir: Int?, selected: Boolean, onClick: () -> Unit) {
    DropdownMenuItem(
        leadingIcon = code?.let { { CountryBadge(it) } },
        text = {
            Text(
                code?.let { countryDisplayName(it) } ?: stringResource(Res.string.ymix_all_countries),
                style = TextStyle(fontSize = 15.sp, fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium, color = DesignColors.InkStrong),
            )
        },
        trailingIcon = {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
                onAir?.let { Text(formatCount(it), style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft, fontFeatureSettings = "tnum")) }
                if (selected) Icon(Icons.Default.Check, null, tint = YmixAccentInk)
            }
        },
        onClick = onClick,
    )
}

/** The list asks for its next page this many stations before its end. */
private const val LOAD_MORE_AHEAD = 6
