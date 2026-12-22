//! Stations by title, by creator and by a song in their playlist, as the station list's cards in its grid (the JVM
//! `StationSearchScreen` over `StationSearch`), and the station about to play a Discover or YT Music search result,
//! after that result (`SearchStationSongs`).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_common::log::Logger;
use ym_engine::yt::YtSection;
use ym_i18n::{Str, t, tf};
use ym_image_loader::async_image::async_image_of;
use ym_ymix::{YmixStation, YmixStationSearch, YmixStationSongs, YmixStations};
use ym_ymusic_account::YmusicAccounts;

use crate::a11y::FocusList;
use crate::action_icon::{action_icon, auto_mirrored};
use crate::assets::MaterialIcon;
use crate::feed::{FeedInsert, FeedView, playlist_stack, playlist_tab};
use crate::graph::{AppGraph, on_core};
use crate::lazy_rows::LazyRows;
use crate::settings_view::StackTones;
use crate::ymix_brand::thumb_tag;
use crate::ymix_live::ymix_thumbnail_url;
use crate::ymix_services::YmixServicesHandle;
use crate::ymix_station_creator_parts::creator_search_field;
use crate::ymix_station_parts::{
    ACCOUNT_AVATAR, StationListLayout, compact_count, list_message, list_spinner, rail_stable_width, retry_text_button,
    station_stats,
};
use crate::ymix_stations::{
    ROW_ESTIMATE, card_grid_margin, measured_layout, signed_in_nickname, station_cards, wide_stations_bar,
};
use crate::ymix_view::{Tones, account_button, capture_unless_environmental, ymix_error_text};
use crate::youtube_thumbnails::art_request_sources;

const SEARCH_DELAY: Duration = Duration::from_millis(400);
const MIN_QUERY: usize = 2;
const BAR_BACK: usize = 0;
const BAR_FIELD: usize = 1;
const BAR_ACCOUNT: usize = 2;
const RETRY: usize = 3;

/// Opens a station from a row.
pub(crate) type OnOpenStation = Rc<dyn Fn(YmixStation, &mut Window, &mut App)>;

pub(crate) enum StationSearchEvent {
    Back,
    Open(Box<YmixStation>),
    /// The bar's account button.
    Account,
}

/// A result's grid: its scroll, its rows and its cards' focus.
struct ResultGrid {
    scroll: ScrollHandle,
    rows: LazyRows,
    focus: FocusList,
}

impl ResultGrid {
    fn new() -> Self {
        let scroll = ScrollHandle::new();
        Self { rows: LazyRows::new(scroll.clone(), ROW_ESTIMATE), focus: FocusList::new(Some(scroll.clone())), scroll }
    }
}

/// The search page: its field as typed, searched `SEARCH_DELAY` after the typing stops, and the results. It keeps its
/// query, results and their scroll while a station opened from it shows.
pub(crate) struct StationSearchView {
    stations: Arc<YmixStations>,
    accounts: Arc<YmusicAccounts>,
    log: Logger,
    input: Entity<InputState>,
    query: String,
    result: Option<YmixStationSearch>,
    /// A new one with each `result`, so every result opens at its top.
    grid: ResultGrid,
    searching: bool,
    failure: Option<String>,
    focus_input: bool,
    /// The area under the bar as last laid out, the station list's own: the page opens in the list's layout.
    size: Rc<Cell<(f32, f32)>>,
    bar_focus: FocusList,
    _search: Option<Task<()>>,
    _input_events: Subscription,
}

impl EventEmitter<StationSearchEvent> for StationSearchView {}

impl StationSearchView {
    pub(crate) fn new(
        stations: Arc<YmixStations>,
        accounts: Arc<YmusicAccounts>,
        log: Logger,
        size: Rc<Cell<(f32, f32)>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t(Str::YmixSearchStations)));
        let input_events = cx.subscribe_in(&input, window, |view, input, event: &InputEvent, _, cx| match event {
            InputEvent::Change => view.typed(input.read(cx).value().to_string(), cx),
            InputEvent::PressEnter { .. } => view.submit(cx),
            _ => {}
        });
        Self {
            stations,
            accounts,
            log,
            input,
            query: String::new(),
            result: None,
            grid: ResultGrid::new(),
            searching: false,
            failure: None,
            focus_input: true,
            size,
            bar_focus: FocusList::new(None),
            _search: None,
            _input_events: input_events,
        }
    }

    /// The page came back to the top: the field takes focus again while there is no result.
    pub(crate) fn raised(&mut self, cx: &mut Context<Self>) {
        self.focus_input = self.result.is_none();
        cx.notify();
    }

    /// Debug builds: types `query` and searches it at once.
    pub(crate) fn dev_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_value(query.to_owned(), window, cx));
        self.query = query.to_owned();
        self.submit(cx);
    }

    fn typed(&mut self, value: String, cx: &mut Context<Self>) {
        if value == self.query {
            return;
        }
        self.query = value;
        self.search(SEARCH_DELAY, cx);
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        self.search(Duration::ZERO, cx);
    }

    fn search(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self._search = None;
        let text = self.query.trim().to_owned();
        if text.chars().count() < MIN_QUERY {
            self.searching = false;
            self.result = None;
            self.failure = None;
            cx.notify();
            return;
        }
        let (stations, log) = (self.stations.clone(), self.log.clone());
        self._search = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(delay).await;
            let found = view.update(cx, |view, cx| {
                view.searching = true;
                view.failure = None;
                cx.notify();
                on_core(cx, async move { stations.search(&text).await })
            });
            let Ok(found) = found else { return };
            let Some(result) = found.await else { return };
            view.update(cx, |view, cx| {
                match result {
                    Ok(found) => {
                        view.result = Some(found);
                        view.grid = ResultGrid::new();
                    }
                    Err(error) => {
                        capture_unless_environmental(&log, &error, "ymix: station search failed");
                        view.result = None;
                        view.failure = Some(ymix_error_text(&error, false));
                    }
                }
                view.searching = false;
                cx.notify();
            })
            .ok();
        }));
    }

    /// A phone's is the app's search bar; a wide screen's the station list's own, its field live in the button's place.
    fn bar(&self, layout: StationListLayout, tones: Tones, window: &Window, cx: &mut Context<Self>) -> Div {
        let back = action_icon("ymix-station-search-back", auto_mirrored(MaterialIcon::ArrowBack), t(Str::CdBack))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(StationSearchEvent::Back)));
        if layout == StationListLayout::Phone {
            return crate::search_view::search_input_bar(&self.bar_focus, back, &self.input, cx)
                .bg(crate::shell::chrome_tone(cx));
        }
        let field = creator_search_field(&self.input, MaterialIcon::Search, (&self.bar_focus, BAR_FIELD), tones, cx);
        let account = account_button(
            signed_in_nickname(&self.accounts).as_deref(),
            (&self.bar_focus, BAR_ACCOUNT),
            ACCOUNT_AVATAR,
            tones,
            |_: &mut Self, _, cx| cx.emit(StationSearchEvent::Account),
            cx,
        );
        wide_stations_bar(Some(self.bar_focus.button(BAR_BACK, back, cx)), field, account, window, cx)
    }

    fn results(&self, layout: StationListLayout, tones: Tones, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(result) = &self.result else {
            if let Some(failure) = &self.failure {
                let retry = retry_text_button("ymix-station-search-retry", tones)
                    .on_click(cx.listener(|view, _, _, cx| view.submit(cx)));
                let retry = self.bar_focus.button(RETRY, retry, cx);
                return list_message("ymix-station-search-failure", failure.clone(), Some(retry), tones)
                    .into_any_element();
            }
            return match self.searching {
                true => div().size_full().flex().items_center().justify_center().child(list_spinner(tones)),
                false => div(),
            }
            .into_any_element();
        };
        let stations = result.all();
        if stations.is_empty() {
            return list_message("ymix-station-search-empty", t(Str::YmixNothingFound).to_owned(), None, tones)
                .into_any_element();
        }
        let grid = &self.grid;
        crate::shell::track_scroll(&grid.scroll, cx);
        let stops = grid.focus.list_stops(0..stations.len(), window, cx);
        let view = cx.entity().downgrade();
        let on_open: OnOpenStation = Rc::new(move |station, _, cx| {
            view.update(cx, |_, cx| cx.emit(StationSearchEvent::Open(Box::new(station)))).ok();
        });
        let cards = station_cards(&grid.rows, &grid.focus, &stations, layout, &on_open, None, tones, window, cx);
        let list = stops.wrap(div().id("ymix-station-results").role(Role::List).w_full(), None, cx).child(cards);
        div()
            .id("ymix-station-search-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&grid.scroll)
            .child(v_flex().w_full().px(px(card_grid_margin(layout))).pt_2().pb_4().child(list))
            .into_any_element()
    }
}

impl Render for StationSearchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus_input) {
            self.input.update(cx, |input, cx| input.focus(window, cx));
        }
        let tones = Tones::of(cx);
        let layout = measured_layout(&self.size, window);
        let bar = self.bar(layout, tones, window, cx);
        let measured = self.size.clone();
        let view = cx.entity().downgrade();
        v_flex().size_full().bg(tones.surface).child(bar).child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(self.results(layout, tones, window, cx))
                .child(
                    canvas(
                        move |bounds, window, _| {
                            let size = (
                                rail_stable_width(f32::from(bounds.size.width), window),
                                f32::from(bounds.size.height),
                            );
                            if measured.replace(size) != size {
                                let view = view.clone();
                                window.on_next_frame(move |_, cx| {
                                    view.update(cx, |_, cx| cx.notify()).ok();
                                });
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .children(crate::shell::bar_shadow(cx)),
        )
    }
}

/// The feed's list thumbnails, square or 16:9, and its thumbnail corners, which a station among its items takes.
const SQUARE_THUMB: (f32, f32) = (92., 92.);
const WIDE_THUMB: (f32, f32) = (160., 90.);
const LIST_THUMB_CORNER: f32 = 6.;
const GRID_THUMB_CORNER: f32 = 5.;

/// A station as a row of the feed's list (the JVM `StationListItem`): its picture, 16:9 unless `square`, stacked as a
/// playlist's and under the ymix tag, beside the song's title and [`station_item_line`].
fn station_list_item(
    stop: Stateful<Div>,
    ahead: &StationAhead,
    on_join: &OnOpenStation,
    square: bool,
    cx: &App,
) -> AnyElement {
    let (width, height) = if square { SQUARE_THUMB } else { WIDE_THUMB };
    let stack = playlist_stack(width, height, *cx.global::<StackTones>());
    joinable(stop, ahead, on_join)
        .child(
            h_flex()
                .px_4()
                .py(px(10.))
                .gap_4()
                .items_start()
                .child(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .w(px(width))
                        .h(px(height))
                        .children(stack)
                        .child(station_item_thumb(&ahead.station, div().size_full(), LIST_THUMB_CORNER, cx)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(div().text_sm().font_medium().line_clamp(2).child(ahead.title.clone()))
                        .child(station_item_line(&ahead.station, cx)),
                ),
        )
        .into_any_element()
}

/// A station as a card of the feed's grid (the JVM `StationGridCard`): its 16:9 picture, stacked as a playlist's and
/// under the ymix tag, over the song's title and [`station_item_line`].
fn station_grid_card(
    stop: Stateful<Div>,
    ahead: &StationAhead,
    on_join: &OnOpenStation,
    inset: f32,
    cx: &App,
) -> AnyElement {
    let thumb = div().w_full().aspect_ratio(16. / 9.);
    joinable(stop, ahead, on_join)
        .p(px(inset))
        .child(div().relative().w_full().child(playlist_tab(cx.global::<StackTones>().tab)).child(station_item_thumb(
            &ahead.station,
            thumb,
            GRID_THUMB_CORNER,
            cx,
        )))
        .child(
            v_flex()
                .pt_2()
                .w_full()
                .min_w_0()
                .gap_1()
                .child(div().text_sm().font_medium().line_clamp(2).child(ahead.title.clone()))
                .child(station_item_line(&ahead.station, cx)),
        )
        .into_any_element()
}

/// `stop` as the station's: it opens the station, read as the song, ymix, the station and its listeners.
fn joinable(stop: Stateful<Div>, ahead: &StationAhead, on_join: &OnOpenStation) -> Stateful<Div> {
    let label = [
        ahead.title.clone(),
        t(Str::YmixSection).to_owned(),
        ahead.station.title.clone(),
        tf(Str::YmixStationListened, &[&compact_count(ahead.station.listened)]),
    ]
    .join(", ");
    let (on_join, station) = (on_join.clone(), ahead.station.clone());
    stop.aria_label(label).on_click(move |_, window, cx| on_join(station.clone(), window, cx))
}

/// The station's playing song in `frame`, the ymix tag in its corner as far in as the feed's duration badge is in its
/// own (the JVM `StationItemThumb`).
fn station_item_thumb(station: &YmixStation, frame: Div, corner: f32, cx: &App) -> Div {
    frame
        .relative()
        .rounded(px(corner))
        .overflow_hidden()
        .bg(Tones::of(cx).placeholder)
        .when_some(station.now.as_ref(), |frame, now| {
            frame.child(
                async_image_of(Some(art_request_sources(&ymix_thumbnail_url(&now.video_id))))
                    .size_full()
                    .rounded(px(corner))
                    .object_fit(ObjectFit::Cover),
            )
        })
        .child(div().absolute().bottom_1().right_1().child(thumb_tag()))
}

/// The people who ever listened, as a station card counts them, then "· Lofi nights": the name gives way, the count
/// never (the JVM `StationItemLine`).
fn station_item_line(station: &YmixStation, cx: &App) -> Div {
    let stats_id = ElementId::Name(format!("ymix-station-item-stats-{}", station.id).into());
    h_flex()
        .w_full()
        .min_w_0()
        .gap_1()
        // gpui lays text out without a baseline, so `items_baseline` lines up box bottoms; two lines of one size and
        // line height centred share their baseline.
        .items_center()
        .child(station_stats(stats_id, None, Some(station.listened), None, 12., Tones::of(cx)).flex_shrink_0())
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!("· {}", station.title)),
        )
}

/// A station among a search's results, after the video titled `title`, which it is about to play (the JVM
/// `StationAhead`).
struct StationAhead {
    station: YmixStation,
    title: String,
}

/// The most stations a search's results hold.
const STATIONS_AMONG_RESULTS_MAX: usize = 2;

/// How long after a search's results land an answer about its stations still adds to them.
const LATE_STATIONS: Duration = Duration::from_millis(1_000);

/// `found` among `page`'s videos, by the id of the video each follows: from the top, a video takes the first station
/// in `found`'s order that starts it and has no place yet, up to [`STATIONS_AMONG_RESULTS_MAX`] stations.
fn place_stations(page: &[YtSection], found: &[YmixStationSongs]) -> HashMap<String, StationAhead> {
    let mut placed = HashMap::new();
    if found.is_empty() {
        return placed;
    }
    let mut taken = HashSet::new();
    for section in page {
        if matches!(section.layout.as_str(), "tags" | "carousel") {
            continue;
        }
        for item in &section.items {
            if item.kind != "video" || placed.contains_key(&item.id) {
                continue;
            }
            let Some(entry) = found
                .iter()
                .find(|entry| !taken.contains(entry.station.id.as_str()) && entry.video_ids.contains(&item.id))
            else {
                continue;
            };
            taken.insert(entry.station.id.as_str());
            placed.insert(item.id.clone(), StationAhead { station: entry.station.clone(), title: item.title.clone() });
            if placed.len() == STATIONS_AMONG_RESULTS_MAX {
                return placed;
            }
        }
    }
    placed
}

/// An ask in flight; dropping it cancels it, its request with it.
struct Asking {
    request: tokio::task::AbortHandle,
    _answer: Task<()>,
}

impl Drop for Asking {
    fn drop(&mut self) {
        self.request.abort();
    }
}

/// The stations about to play a song a search matched, for its results to hold (the JVM `SearchStationSongs` and
/// `rememberStationInserts`). Each load of the results from the top asks at its start, for the query it loads, and
/// the answer is that load's alone: the results never wait for it, and one later than [`LATE_STATIONS`] after they
/// landed is dropped with its request. A failed ask is logged and finds nothing. While ymix is on, the stations the
/// answer for the results' load places ([`place_stations`] over their first page) follow their videos, each a row or
/// a card of the feed's own that opens its station.
pub(crate) struct SearchStationSongs {
    feed: WeakEntity<FeedView>,
    query: String,
    log: Logger,
    on_join: OnOpenStation,
    /// The answers by load, each once it came in time.
    answers: HashMap<u64, Rc<Vec<YmixStationSongs>>>,
    /// The newest load from the top, and whether its results landed.
    following: u64,
    landed: bool,
    _asking: Option<Asking>,
    _late: Option<Task<()>>,
    /// What the feed's inserts were placed from: its page's load and that load's answer while ymix is on.
    placed: Option<(u64, Option<Rc<Vec<YmixStationSongs>>>)>,
    _observe: Subscription,
    _services: Subscription,
}

impl SearchStationSongs {
    /// Asks for the stations of `feed`'s results of `query` for as long as the feed lives.
    pub(crate) fn attach(feed: &Entity<FeedView>, query: String, on_join: OnOpenStation, cx: &mut App) {
        let songs = cx.new(|cx| Self::new(feed, query, on_join, cx));
        songs.update(cx, |songs, cx| songs.sync(cx));
        feed.update(cx, |feed, _| feed.attach(songs.into()));
    }

    fn new(feed: &Entity<FeedView>, query: String, on_join: OnOpenStation, cx: &mut Context<Self>) -> Self {
        Self::follow_enabled(cx);
        Self {
            feed: feed.downgrade(),
            query,
            log: cx.global::<AppGraph>().log.fork("ymix-station-songs"),
            on_join,
            answers: HashMap::new(),
            following: 0,
            landed: false,
            _asking: None,
            _late: None,
            placed: None,
            _observe: cx.observe(feed, |songs, _, cx| songs.sync(cx)),
            _services: cx.observe_global::<YmixServicesHandle>(|songs, cx| {
                Self::follow_enabled(cx);
                songs.place(cx);
            }),
        }
    }

    fn follow_enabled(cx: &mut Context<Self>) {
        if let Some(ymix) = crate::ymix_services::current(cx) {
            crate::ymusic_account_dialog::follow(ymix.room.subscribe_enabled(), cx, |songs: &mut Self, _, cx| {
                songs.place(cx);
            });
        }
    }

    /// Follows the feed's newest load from the top until its results land.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let Some(feed) = self.feed.upgrade() else { return };
        let (loads, ready) = {
            let feed = feed.read(cx);
            (feed.loads(), feed.ready().map(|(load, _)| load))
        };
        if loads > 0 && loads != self.following {
            self.follow(loads, cx);
        }
        if !self.landed && self.following > 0 && ready == Some(self.following) {
            self.land(cx);
        }
        self.place(cx);
    }

    /// `load` started: it asks while ymix is on, and the load before's answer stays with its results until these land.
    fn follow(&mut self, load: u64, cx: &mut Context<Self>) {
        self.following = load;
        self.landed = false;
        self._late = None;
        self._asking = None;
        let Some(ymix) = crate::ymix_services::current(cx).filter(|ymix| ymix.room.enabled()) else { return };
        let (stations, query, log) = (ymix.stations.clone(), self.query.clone(), self.log.clone());
        let request = cx.global::<AppGraph>().tokio.spawn(async move { stations.search_songs(&query).await });
        let abort = request.abort_handle();
        let answer = cx.spawn(async move |songs, cx| {
            let Ok(result) = request.await else { return };
            songs
                .update(cx, |songs, cx| match result {
                    Ok(found) => {
                        songs.answers.insert(load, Rc::new(found));
                        songs.place(cx);
                    }
                    Err(error) => log.warn("ymix: search station songs failed", Some(&error)),
                })
                .ok();
        });
        self._asking = Some(Asking { request: abort, _answer: answer });
    }

    /// The followed load's results landed: an answer still adds to them for [`LATE_STATIONS`], then the ask goes.
    fn land(&mut self, cx: &mut Context<Self>) {
        self.landed = true;
        let load = self.following;
        self._late = Some(cx.spawn(async move |songs, cx| {
            cx.background_executor().timer(LATE_STATIONS).await;
            songs
                .update(cx, |songs, _| {
                    songs._asking = None;
                    songs.answers.retain(|answered, _| *answered == load);
                })
                .ok();
        }));
    }

    /// Gives the feed the stations the answer for its page's load places, none while ymix is off.
    fn place(&mut self, cx: &mut Context<Self>) {
        let Some(feed) = self.feed.upgrade() else { return };
        let enabled = crate::ymix_services::current(cx).is_some_and(|ymix| ymix.room.enabled());
        let (load, stations) = {
            let Some((load, page)) = feed.read(cx).ready() else { return };
            let found = self.answers.get(&load).filter(|_| enabled).cloned();
            let unchanged = self.placed.as_ref().is_some_and(|(placed_load, placed)| {
                *placed_load == load
                    && match (placed, &found) {
                        (Some(placed), Some(found)) => Rc::ptr_eq(placed, found),
                        (placed, found) => placed.is_none() && found.is_none(),
                    }
            });
            if unchanged {
                return;
            }
            let stations = found.as_deref().map(|found| place_stations(page, found)).unwrap_or_default();
            self.placed = Some((load, found));
            (load, stations)
        };
        let inserts = stations.into_iter().map(|(video_id, ahead)| (video_id, self.insert(ahead))).collect();
        feed.update(cx, |feed, cx| feed.set_inserts(load, inserts, cx));
    }

    fn insert(&self, ahead: StationAhead) -> FeedInsert {
        let key = format!("station:{}", ahead.station.id);
        let ahead = Rc::new(ahead);
        let (row_ahead, row_join) = (ahead.clone(), self.on_join.clone());
        let (card_ahead, card_join) = (ahead, self.on_join.clone());
        FeedInsert {
            key,
            row: Rc::new(move |stop, square, cx| station_list_item(stop, &row_ahead, &row_join, square, cx)),
            card: Rc::new(move |stop, inset, cx| station_grid_card(stop, &card_ahead, &card_join, inset, cx)),
        }
    }
}
