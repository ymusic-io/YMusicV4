//! The ymix section (ST-*.dc.html; the JVM `YmixStationsSection`): the station list, with the pages opened over it
//! (search, a station, and the creator's My stations and editor). Back walks the pages down to the list. Create
//! station signed out asks to sign in first and opens the new station's editor once that sign-in went through.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{Icon, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_common::log::Logger;
use ym_i18n::{Str, t, tf};
use ym_ymix::{YmixResult, YmixStation, YmixStationCountries, YmixStationSort, YmixStations};
use ym_ymusic_account::{YmusicAccountState, YmusicAccounts};

use crate::a11y::FocusList;
use crate::action_icon::{HIT, action_icon};
use crate::assets::MaterialIcon;
use crate::graph::{AppGraph, on_core};
use crate::lazy_rows::LazyRows;
use crate::ymix_brand::chip_text;
use crate::ymix_live::YmixLive;
use crate::ymix_my_stations::MyStationsView;
use crate::ymix_services::YmixServices;
use crate::ymix_station_convert::{station_download, station_video_ids};
use crate::ymix_station_create::StationCreate;
use crate::ymix_station_creator_parts::LINE_ICON;
use crate::ymix_station_editor::{MyStations, StationEditor, no_refusal, station_call};
use crate::ymix_station_editor_screen::StationEditorView;
use crate::ymix_station_parts::{
    ACCOUNT_AVATAR, BAR_SEARCH_MAX_WIDTH, CARD_GAP, CARD_PADDING, CHIP_HEIGHT, CHIP_ICON, COMPACT_WIDE_THUMB_WIDTH,
    FAB_HEIGHT, FAB_ICON, MARGIN_EXPANDED, PHONE_THUMB, SEARCH_FIELD_HEIGHT, StationListLayout, THUMB_CORNER,
    WIDE_THUMB_WIDTH, country_badge, creator_line, list_message, list_spinner, now_playing_line, rail_stable_width,
    retry_text_button, station_card_ground, station_list_layout, station_stats, station_thumb, tabular,
    wide_video_thumb,
};
use crate::ymix_station_search::{OnOpenStation, StationSearchEvent, StationSearchView};
use crate::ymix_station_view::{StationEvent, StationPage, StationView};
use crate::ymix_view::{
    NATURAL_LINE, Tones, YmixEvent, YmixVoting, account_button, capture_unless_environmental, core, format_count,
    rail_mode, ymix_error_text, ymix_mark,
};
use crate::ymusic_account_dialog::{AccountPagesEvent, YmusicAccountPages};
use crate::yt_playlist::CreatePlaylist;

/// The service's list is a snapshot at most 5 s old; coming back after this long reads it again.
const STALE: Duration = Duration::from_secs(30);
/// The list asks for its next page this many stations before its end.
const LOAD_MORE_AHEAD: usize = 6;
/// A station card row's height until one has been measured.
pub(crate) const ROW_ESTIMATE: f32 = 104.;
const BAR_MENU: usize = 0;
const BAR_SEARCH: usize = 1;
const BAR_ACCOUNT: usize = 2;
const FILTER_SORT: usize = 0;
const FILTER_COUNTRY: usize = 1;
const FILTER_MINE: usize = 2;
const FILTER_CREATE: usize = 3;
const FILTER_RETRY: usize = 4;

/// The station list: on-air stations in `sort` order, of `country` (`None` for all), a page at a time. It opens on
/// the caller's country ([`YmixStationCountries::opens_on`]); the JVM `StationBrowser`.
pub(crate) struct StationBrowser {
    stations: Arc<YmixStations>,
    log: Logger,
    sort: YmixStationSort,
    country: Option<String>,
    countries: Option<YmixStationCountries>,
    items: Rc<Vec<YmixStation>>,
    /// A first page for `sort` and `country` is on screen.
    loaded: bool,
    loading_more: bool,
    failure: Option<String>,
    more_failure: Option<String>,
    next: Option<String>,
    /// The list's scroll, the filters and the cards under it.
    grid: ScrollHandle,
    loaded_at: Option<Instant>,
    /// A refresh or a next page is on its way; replacing it cancels it.
    job: Option<Task<()>>,
    job_running: bool,
    _countries: Option<Task<()>>,
}

impl StationBrowser {
    fn new(stations: Arc<YmixStations>, log: Logger) -> Self {
        Self {
            stations,
            log,
            sort: YmixStationSort::Recommended,
            country: None,
            countries: None,
            items: Rc::default(),
            loaded: false,
            loading_more: false,
            failure: None,
            more_failure: None,
            next: None,
            grid: ScrollHandle::new(),
            loaded_at: None,
            job: None,
            job_running: false,
            _countries: None,
        }
    }

    /// The list comes on screen: the first page, or a fresh one once the shown one is `STALE` old and the grid stands
    /// at its top, where a new first page moves nothing under the reader.
    fn show(&mut self, cx: &mut Context<Self>) {
        if self.job_running {
            return;
        }
        let at_top = self.grid.offset().y == px(0.);
        if self.loaded_at.is_none_or(|at| at_top && at.elapsed() > STALE) {
            self.refresh(cx);
        }
    }

    /// Drops the running refresh or next page; a next page dropped is no longer loading (the JVM job's `finally`).
    fn cancel_job(&mut self) {
        self.job = None;
        self.job_running = false;
        self.loading_more = false;
    }

    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.cancel_job();
        self.failure = None;
        self.job_running = true;
        let (stations, log) = (self.stations.clone(), self.log.clone());
        let (sort, country, countries) = (self.sort, self.country.clone(), self.countries.clone());
        let read = on_core(cx, async move {
            let countries = match countries {
                Some(_) => None,
                None => Some(stations.countries().await?),
            };
            let country = match &countries {
                Some(known) => known.opens_on().map(str::to_owned),
                None => country,
            };
            let page = stations.list(sort, country.as_deref(), None).await?;
            Ok((countries, country, page))
        });
        self.job = Some(cx.spawn(async move |browser, cx| {
            let Some(result) = read.await else { return };
            browser
                .update(cx, |browser, cx| {
                    match result {
                        Ok((countries, country, page)) => {
                            if let Some(countries) = countries {
                                browser.countries = Some(countries);
                                browser.country = country;
                            }
                            browser.items = Rc::new(distinct_by_id(page.items));
                            browser.next = page.next;
                            browser.more_failure = None;
                            browser.loaded = true;
                            browser.loaded_at = Some(Instant::now());
                        }
                        Err(error) => {
                            capture_unless_environmental(&log, &error, "ymix: station list failed");
                            browser.failure = Some(ymix_error_text(&error, false));
                        }
                    }
                    browser.job_running = false;
                    cx.notify();
                })
                .ok();
        }));
        cx.notify();
    }

    /// The countries' counts again, for the country menu.
    fn refresh_countries(&mut self, cx: &mut Context<Self>) {
        let (stations, log) = (self.stations.clone(), self.log.clone());
        let read = on_core(cx, async move { stations.countries().await });
        self._countries = Some(cx.spawn(async move |browser, cx| match read.await {
            Some(Ok(countries)) => {
                browser
                    .update(cx, |browser, cx| {
                        browser.countries = Some(countries);
                        cx.notify();
                    })
                    .ok();
            }
            Some(Err(error)) => log.warn("ymix: station countries failed", Some(&error)),
            None => {}
        }));
    }

    fn select(&mut self, sort: YmixStationSort, cx: &mut Context<Self>) {
        if sort != self.sort {
            self.sort = sort;
            self.restart(cx);
        }
    }

    fn select_country(&mut self, country: Option<String>, cx: &mut Context<Self>) {
        if country != self.country {
            self.country = country;
            self.restart(cx);
        }
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        self.loaded = false;
        self.items = Rc::default();
        self.next = None;
        self.grid.set_offset(point(px(0.), px(0.)));
        self.refresh(cx);
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(offset) = self.next.clone() else { return };
        if self.loading_more || self.job_running {
            return;
        }
        self.loading_more = true;
        self.job_running = true;
        self.more_failure = None;
        let (stations, log) = (self.stations.clone(), self.log.clone());
        let (sort, country) = (self.sort, self.country.clone());
        let read = on_core(cx, async move { stations.list(sort, country.as_deref(), Some(&offset)).await });
        self.job = Some(cx.spawn(async move |browser, cx| {
            let Some(result) = read.await else { return };
            browser
                .update(cx, |browser, cx| {
                    match result {
                        Ok(page) => {
                            let held = browser.items.iter().cloned();
                            browser.items = Rc::new(distinct_by_id(held.chain(page.items)));
                            browser.next = page.next;
                        }
                        Err(error) => {
                            capture_unless_environmental(&log, &error, "ymix: station list page failed");
                            browser.more_failure = Some(ymix_error_text(&error, false));
                        }
                    }
                    browser.loading_more = false;
                    browser.job_running = false;
                    cx.notify();
                })
                .ok();
        }));
        cx.notify();
    }
}

/// Each station once, where it first comes.
fn distinct_by_id(stations: impl IntoIterator<Item = YmixStation>) -> Vec<YmixStation> {
    let mut seen = HashSet::new();
    stations.into_iter().filter(|station| seen.insert(station.id.clone())).collect()
}

/// What one frame of the list shows of the [`StationBrowser`].
struct Browsed {
    sort: YmixStationSort,
    country: Option<String>,
    countries: Option<YmixStationCountries>,
    items: Rc<Vec<YmixStation>>,
    loaded: bool,
    loading_more: bool,
    failure: Option<String>,
    more_failure: Option<String>,
}

impl StationBrowser {
    fn browsed(&self) -> Browsed {
        Browsed {
            sort: self.sort,
            country: self.country.clone(),
            countries: self.countries.clone(),
            items: self.items.clone(),
            loaded: self.loaded,
            loading_more: self.loading_more,
            failure: self.failure.clone(),
            more_failure: self.more_failure.clone(),
        }
    }
}

/// A page of the section over the station list (the JVM `StationPage`).
/// What Create station does once the account pages close signed in.
type CreateAfterSignIn = Box<dyn FnOnce(&mut YmixStationsView, &mut Context<YmixStationsView>)>;

enum Page {
    /// Keeps its query and results while a station opened from it shows.
    Search {
        search: Entity<StationSearchView>,
        _events: Subscription,
    },
    Station(Rc<StationPage>),
    /// The account's own stations.
    Mine,
    /// A new station, or its creator's edit of one.
    Editor(Entity<StationEditor>),
}

pub struct YmixStationsView {
    services: Arc<YmixServices>,
    live: Entity<YmixLive>,
    log: Logger,
    voting: YmixVoting,
    browser: Entity<StationBrowser>,
    mine: Entity<MyStations>,
    /// Newest last.
    pages: Vec<Page>,
    /// The top page's station screen while it shows.
    station: Option<(Entity<StationView>, Subscription)>,
    /// The top page's editor while it shows.
    editor: Option<Entity<StationEditorView>>,
    /// My stations while it shows.
    mine_view: Option<Entity<MyStationsView>>,
    /// The account pages, shown in the section's place while open (the JVM `YmusicAccountInScreen`).
    account: Option<(Entity<YmusicAccountPages>, Subscription)>,
    /// Create station opened the account pages signed out: what opens the new station's editor once they close signed
    /// in.
    create_after_sign_in: Option<CreateAfterSignIn>,
    /// A Create station from a playlist or the queue whose sign-in went through elsewhere: the section opens it.
    pub(crate) pending_create: Option<StationCreate>,
    /// The signed-in ymix account [`Self::mine`] is read for, `None` signed out; a change of it has emptied `mine`
    /// already.
    account_id: Option<i64>,
    /// The account last signed in: the open editors of saved stations are its.
    owner: Option<i64>,
    /// The section is on screen.
    shown: bool,
    /// The window is in sight (the JVM `Lifecycle.State.STARTED`).
    started: bool,
    /// The list showed in the last frame: coming back to it reads it again once stale.
    list_shown: bool,
    /// The list's last visible row as last checked: a change near the end asks for the next page.
    last_visible: Cell<Option<usize>>,
    /// The area under the bar as last laid out, for the layout.
    size: Rc<Cell<(f32, f32)>>,
    bar_focus: FocusList,
    filter_focus: FocusList,
    /// The floating Create station, which doesn't scroll with the list.
    fab_focus: FocusList,
    focus: FocusList,
    rows: LazyRows,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<YmixEvent> for YmixStationsView {}

impl YmixStationsView {
    pub fn new(services: Arc<YmixServices>, live: Entity<YmixLive>, started: bool, cx: &mut Context<Self>) -> Self {
        let log = cx.global::<AppGraph>().log.fork("ymix-stations");
        crate::ymusic_account_dialog::follow(services.accounts.subscribe(), cx, |view: &mut Self, state, cx| {
            view.follow(signed_in_id(&state), cx);
            cx.notify();
        });
        let account_id = signed_in_id(&services.accounts.state());
        let browser = cx.new(|_| StationBrowser::new(services.stations.clone(), log.clone()));
        let mine = cx.new(|_| MyStations::new(services.stations.clone(), log.clone()));
        let screen = cx.weak_entity();
        // Deferred: a tap inside a page's own listener asks for it while the page is being updated.
        let account_in_screen = Rc::new(move |window: &mut Window, cx: &mut App| {
            let screen = screen.clone();
            window.defer(cx, move |_, cx| {
                screen.update(cx, |view, cx| view.open_account(cx)).ok();
            });
        });
        let voting = YmixVoting::new(log.clone(), Some(account_in_screen), cx);
        let grid = browser.read(cx).grid.clone();
        let observe = cx.observe(&browser, |_, _, cx| cx.notify());
        Self {
            services,
            live,
            log,
            voting,
            browser,
            mine,
            pages: Vec::new(),
            station: None,
            editor: None,
            mine_view: None,
            account: None,
            create_after_sign_in: None,
            pending_create: None,
            account_id,
            owner: account_id,
            shown: false,
            started,
            list_shown: false,
            last_visible: Cell::new(None),
            size: Rc::new(Cell::new((0., 0.))),
            bar_focus: FocusList::new(None),
            filter_focus: FocusList::new(Some(grid.clone())),
            fab_focus: FocusList::new(None),
            focus: FocusList::new(Some(grid.clone())),
            rows: LazyRows::new(grid, ROW_ESTIMATE),
            _subscriptions: vec![observe],
        }
    }

    pub(crate) fn account_id(&self) -> Option<i64> {
        self.account_id
    }

    pub(crate) fn voting(&self) -> &YmixVoting {
        &self.voting
    }

    /// Signing out keeps the pages, so a session that ends mid-edit loses no draft; another account signing in closes
    /// the editors of the stations of the one before.
    fn follow(&mut self, signed_in: Option<i64>, cx: &mut Context<Self>) {
        if signed_in == self.account_id {
            return;
        }
        self.account_id = signed_in;
        self.mine.update(cx, |mine, cx| mine.clear(cx));
        if signed_in.is_none() || signed_in == self.owner {
            return;
        }
        self.owner = signed_in;
        self.close_where(|page, cx| matches!(page, Page::Editor(editor) if !editor.read(cx).is_new()), cx);
        self.raise_top(cx);
    }

    /// The page at `index` goes; an editor stops what it was still reading (the JVM `close(page)`).
    fn close_at(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Page::Editor(editor) = self.pages.remove(index) {
            editor.update(cx, |editor, _| editor.close());
        }
        cx.notify();
    }

    pub fn shown(&mut self, cx: &mut Context<Self>) {
        if !self.shown {
            self.shown = true;
            cx.notify();
        }
    }

    /// The section went away: the station screen with it.
    pub fn hidden(&mut self, cx: &mut Context<Self>) {
        if self.shown {
            self.shown = false;
            self.list_shown = false;
            self.station = None;
            self.editor = None;
            self.mine_view = None;
            cx.notify();
        }
    }

    pub fn set_started(&mut self, started: bool, cx: &mut Context<Self>) {
        if started != self.started {
            self.started = started;
            if let Some((station, _)) = &self.station {
                station.update(cx, |station, cx| station.set_started(started, cx));
            }
        }
    }

    /// Esc steps back through the account pages, else the editor's own steps, else drops the top page; true when it
    /// did.
    pub fn back(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some((pages, _)) = &self.account {
            if !pages.update(cx, |pages, cx| pages.step_back(cx)) {
                self.close_account(cx);
            }
            return true;
        }
        if let Some(editor) = self.editor.clone()
            && matches!(self.pages.last(), Some(Page::Editor(top)) if top == editor.read(cx).editor())
            && editor.update(cx, |editor, cx| editor.back(cx))
        {
            return true;
        }
        if self.pages.is_empty() {
            return false;
        }
        if let Some(Page::Station(closed)) = self.pages.last()
            && let Some(return_to) = closed.return_to.take()
        {
            cx.defer(move |cx| return_to(cx));
        }
        self.close_at(self.pages.len() - 1, cx);
        self.raise_top(cx);
        cx.notify();
        true
    }

    /// The section was left another way: back from a station opened from outside stays in the section (the JVM
    /// `forgetReturns`).
    pub(crate) fn forget_returns(&self) {
        for page in &self.pages {
            if let Page::Station(page) = page {
                page.return_to.take();
            }
        }
    }

    /// The list or My stations on screen, as F5 asks: read it again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.account.is_some() {
            return;
        }
        match self.pages.last() {
            None => self.browser.update(cx, |browser, cx| browser.refresh(cx)),
            Some(Page::Mine) => self.mine.update(cx, |mine, cx| mine.refresh(cx)),
            Some(_) => {}
        }
    }

    /// Opens `station_id` over the current page; one already open further down moves up.
    pub(crate) fn open_station(&mut self, station_id: &str, seed: Option<YmixStation>, cx: &mut Context<Self>) {
        self.open_station_returning(station_id, seed, None, cx);
    }

    /// [`Self::open_station`] from outside the ymix section: back from it runs `return_to` instead of landing on the
    /// page below.
    pub(crate) fn open_station_returning(
        &mut self,
        station_id: &str,
        seed: Option<YmixStation>,
        return_to: Option<crate::ymix_station_view::ReturnTo>,
        cx: &mut Context<Self>,
    ) {
        self.pages.retain(|page| !matches!(page, Page::Station(open) if open.station_id == station_id));
        self.pages.push(Page::Station(Rc::new(StationPage::new(station_id.to_owned(), seed, return_to))));
        self.account = None;
        self.create_after_sign_in = None;
        cx.notify();
    }

    /// The search page, the one already open when there is one.
    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.pages.iter().position(|page| matches!(page, Page::Search { .. })) {
            Some(open) => {
                let page = self.pages.remove(open);
                self.pages.push(page);
                self.raise_top(cx);
            }
            None => {
                let (stations, accounts, log) =
                    (self.services.stations.clone(), self.services.accounts.clone(), self.log.clone());
                let size = self.size.clone();
                let search = cx.new(|cx| StationSearchView::new(stations, accounts, log, size, window, cx));
                let events = cx.subscribe(&search, |view, _, event: &StationSearchEvent, cx| match event {
                    StationSearchEvent::Back => {
                        view.back(cx);
                    }
                    StationSearchEvent::Open(station) => {
                        view.open_station(&station.id.clone(), Some(station.as_ref().clone()), cx)
                    }
                    StationSearchEvent::Account => view.open_account(cx),
                });
                self.pages.push(Page::Search { search, _events: events });
            }
        }
        cx.notify();
    }

    fn open_mine(&mut self, cx: &mut Context<Self>) {
        self.pages.retain(|page| !matches!(page, Page::Mine));
        self.pages.push(Page::Mine);
        cx.notify();
    }

    /// Create station, from the list or My stations: signed in, the new station's editor; signed out, the account
    /// pages first, the editor once they close signed in.
    pub(crate) fn create(&mut self, cx: &mut Context<Self>) {
        if self.voting.signed_in() {
            self.open_create(cx);
        } else {
            self.create_after_sign_in = Some(Box::new(|view, cx| view.open_create(cx)));
            self.open_account(cx);
        }
    }

    /// The section takes up a [`Self::pending_create`]: signed in, its editor; signed out, the account pages first.
    fn sync_pending_create(&mut self, cx: &mut Context<Self>) {
        let Some(create) = self.pending_create.take() else { return };
        if self.voting.signed_in() {
            self.open_create_with(create, cx);
        } else {
            self.create_after_sign_in = Some(Box::new(move |view, cx| view.open_create_with(create, cx)));
            self.open_account(cx);
        }
    }

    /// The new station's editor: the draft already open when there is one.
    pub(crate) fn open_create(&mut self, cx: &mut Context<Self>) {
        let open = self.pages.iter().position(|page| matches!(page, Page::Editor(editor) if editor.read(cx).is_new()));
        match open {
            Some(open) => {
                let page = self.pages.remove(open);
                self.pages.push(page);
            }
            None => {
                let (stations, log) = (self.services.stations.clone(), self.log.clone());
                let editor = cx.new(|_| StationEditor::new(stations, log, None, None));
                self.pages.push(Page::Editor(editor));
            }
        }
        cx.notify();
    }

    /// A new station's editor filled from `create`'s playlist or queue (the JVM `openCreate(create)`). An open draft
    /// stays below it.
    pub(crate) fn open_create_with(&mut self, create: StationCreate, cx: &mut Context<Self>) {
        let (stations, log) = (self.services.stations.clone(), self.log.clone());
        let editor = cx.new(|cx| {
            let mut editor = StationEditor::new(stations, log, None, None);
            editor.start_from(create.read, cx);
            editor
        });
        self.pages.push(Page::Editor(editor));
        cx.notify();
    }

    /// `station_id`'s editor, over the current page: the one already open when it holds unsaved edits, else a fresh
    /// read.
    pub(crate) fn open_editor(&mut self, station_id: &str, seed: Option<YmixStation>, cx: &mut Context<Self>) {
        let held = |page: &Page, cx: &App| matches!(page, Page::Editor(open) if open.read(cx).station_id() == Some(station_id));
        let unsaved = self
            .pages
            .iter()
            .position(|page| held(page, cx) && matches!(page, Page::Editor(open) if open.read(cx).dirty()));
        if let Some(unsaved) = unsaved {
            let page = self.pages.remove(unsaved);
            self.pages.push(page);
            cx.notify();
            return;
        }
        self.close_where(|page, cx| held(page, cx), cx);
        let (stations, log) = (self.services.stations.clone(), self.log.clone());
        let editor = cx.new(|cx| {
            let mut editor = StationEditor::new(stations, log, Some(station_id.to_owned()), seed.as_ref());
            editor.load(cx);
            editor
        });
        self.pages.push(Page::Editor(editor));
        cx.notify();
    }

    /// `editor`'s page goes, and stops what it was still reading.
    pub(crate) fn close_editor(&mut self, editor: &Entity<StationEditor>, cx: &mut Context<Self>) {
        self.close_where(|page, _| matches!(page, Page::Editor(open) if open == editor), cx);
        self.raise_top(cx);
        cx.notify();
    }

    /// `editor`'s page gives way to `station_id`'s screen, as a station just saved or gone live opens.
    pub(crate) fn replace_with_station(
        &mut self,
        editor: &Entity<StationEditor>,
        station_id: &str,
        seed: Option<YmixStation>,
        cx: &mut Context<Self>,
    ) {
        self.close_where(|page, _| matches!(page, Page::Editor(open) if open == editor), cx);
        self.open_station(station_id, seed, cx);
    }

    /// A deleted station's pages go.
    pub(crate) fn close_station(&mut self, station_id: &str, cx: &mut Context<Self>) {
        self.close_where(
            |page, cx| match page {
                Page::Station(open) => open.station_id == station_id,
                Page::Editor(editor) => editor.read(cx).station_id() == Some(station_id),
                Page::Search { .. } | Page::Mine => false,
            },
            cx,
        );
        self.raise_top(cx);
        cx.notify();
    }

    /// Every page `closes` picks goes, through [`Self::close_at`].
    fn close_where(&mut self, closes: impl Fn(&Page, &App) -> bool, cx: &mut Context<Self>) {
        let mut index = self.pages.len();
        while index > 0 {
            index -= 1;
            if closes(&self.pages[index], cx) {
                self.close_at(index, cx);
            }
        }
    }

    fn raise_top(&mut self, cx: &mut Context<Self>) {
        if let Some(Page::Search { search, .. }) = self.pages.last() {
            search.update(cx, |search, cx| search.raised(cx));
        }
    }

    fn open_account(&mut self, cx: &mut Context<Self>) {
        if self.account.is_some() {
            return;
        }
        let ymix = self.voting.account_ymix();
        let accounts = self.services.accounts.clone();
        let pages = cx.new(|cx| YmusicAccountPages::in_screen(accounts, false, Some(ymix), true, cx));
        let dismissed = cx.subscribe(&pages, |view, _, AccountPagesEvent::Dismiss, cx| view.close_account(cx));
        self.account = Some((pages, dismissed));
        cx.notify();
    }

    /// The account pages close: Create station's editor, when it asked for the sign-in and the account is signed in.
    fn close_account(&mut self, cx: &mut Context<Self>) {
        self.account = None;
        if let Some(then) = self.create_after_sign_in.take()
            && self.voting.signed_in()
        {
            then(self, cx);
        }
        self.raise_top(cx);
        cx.notify();
    }

    /// Debug builds: `YMUSIC_DEV_ROUTE=ymix:<spec>`: `account[:<page>]` opens the account pages (on that page), `store`
    /// the store over them, `search[:<query>]` the search page (searching), `station:<id>[:chat]` a station (on its chat
    /// tab), `mine` and `create` the creator's pages.
    pub fn dev_route(&mut self, spec: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (name, argument) = spec.split_once(':').unwrap_or((spec, ""));
        match name {
            "account" | "store" => {
                self.open_account(cx);
                if let Some((pages, _)) = &self.account {
                    pages.update(cx, |pages, cx| pages.dev_page(argument, cx));
                }
                if name == "store" {
                    self.voting.open_store(window, cx);
                }
            }
            "search" => {
                self.open_search(window, cx);
                if let Some(Page::Search { search, .. }) = self.pages.last()
                    && !argument.is_empty()
                {
                    search.update(cx, |search, cx| search.dev_query(argument, window, cx));
                }
            }
            "station" => {
                let (station_id, tab) = argument.split_once(':').unwrap_or((argument, ""));
                self.open_station(station_id, None, cx);
                if tab == "chat" {
                    let view = cx.entity().downgrade();
                    window.on_next_frame(move |_, cx| {
                        view.update(cx, |view, cx| {
                            if let Some((station, _)) = &view.station {
                                station.update(cx, |station, cx| station.dev_route("chat", cx));
                            }
                        })
                        .ok();
                    });
                }
            }
            "mine" => self.open_mine(cx),
            "create" => self.open_create(cx),
            _ => {}
        }
    }

    /// The top page's station screen, made while it shows and dropped once it doesn't.
    fn sync_station(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Entity<StationView>> {
        let page = match self.pages.last() {
            Some(Page::Station(page)) if self.shown && self.account.is_none() => page.clone(),
            _ => {
                self.station = None;
                return None;
            }
        };
        if let Some((station, _)) = &self.station
            && Rc::ptr_eq(station.read(cx).page(), &page)
        {
            return Some(station.clone());
        }
        let services = self.services.clone();
        let (live, voting, started) = (self.live.clone(), self.voting.clone(), self.started);
        let creator = (self.mine.clone(), cx.weak_entity());
        let station = cx.new(|cx| StationView::new(page, services, live, creator, voting, started, window, cx));
        let events = cx.subscribe(&station, |view, _, event: &StationEvent, cx| match event {
            StationEvent::Back => {
                view.back(cx);
            }
        });
        self.station = Some((station.clone(), events));
        Some(station)
    }

    /// The top page's editor, made while it shows and dropped once it doesn't.
    fn sync_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<StationEditorView>> {
        let editor = match self.pages.last() {
            Some(Page::Editor(editor)) if self.shown && self.account.is_none() => editor.clone(),
            _ => {
                self.editor = None;
                return None;
            }
        };
        if let Some(view) = &self.editor
            && view.read(cx).editor() == &editor
        {
            return Some(view.clone());
        }
        let (ui, mine, browser) = (cx.weak_entity(), self.mine.clone(), self.browser.downgrade());
        let (accounts, voting) = ((self.services.accounts.clone(), self.account_id), self.voting.clone());
        let yours = Rc::new(move |cx: &App| {
            browser.upgrade().and_then(|browser| browser.read(cx).countries.as_ref()?.yours.clone())
        });
        let view = cx.new(|cx| StationEditorView::new(editor, ui, mine, accounts, voting, yours, window, cx));
        self.editor = Some(view.clone());
        Some(view)
    }

    /// My stations' page, made while it shows and dropped once it doesn't.
    fn sync_mine(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Entity<MyStationsView>> {
        if !(matches!(self.pages.last(), Some(Page::Mine)) && self.shown && self.account.is_none()) {
            self.mine_view = None;
            return None;
        }
        if let Some(view) = &self.mine_view {
            return Some(view.clone());
        }
        let (ui, mine, voting) = (cx.weak_entity(), self.mine.clone(), self.voting.clone());
        let (stations, account_id) = (self.services.stations.clone(), self.account_id);
        let view = cx.new(|cx| MyStationsView::new(mine, ui, stations, voting, account_id, window, cx));
        self.mine_view = Some(view.clone());
        Some(view)
    }
}

/// The layout for the area under the bar as last laid out, for the window before that.
pub(crate) fn measured_layout(size: &Cell<(f32, f32)>, window: &Window) -> StationListLayout {
    let (width, height) = size.get();
    if width <= 0. {
        let viewport = window.viewport_size();
        return station_list_layout(rail_stable_width(f32::from(viewport.width), window), f32::from(viewport.height));
    }
    station_list_layout(width, height)
}

/// The head of the station bars: the drawer's button, or a page's back arrow, and the mark (the JVM
/// `StationsBarLead`). Beside the rail there is no drawer button: the arrow covers the mark.
fn stations_bar_lead(button: Option<Div>, window: &Window, cx: &App) -> Div {
    let covered = rail_mode(window) && button.is_some();
    let mark = ymix_mark(20., cx);
    let mark: AnyElement = if covered {
        mark.opacity(0.).into_any_element()
    } else {
        mark.id("ymix-mark").role(Role::Heading).aria_level(1).aria_label(t(Str::YmixSection)).into_any_element()
    };
    if !rail_mode(window) {
        return h_flex().gap_2().items_center().children(button).child(mark);
    }
    h_flex()
        .relative()
        .h(px(HIT))
        .items_center()
        .child(div().pl_4().child(mark))
        .children(button.map(|button| button.absolute().left_0().top_0()))
}

/// A wide screen's app bar, the list's and the search page's: `button` is the drawer's or the back arrow, `field` the
/// list's button or the page's live field, and nothing else moves between the two (the JVM `WideStationsBar`).
pub(crate) fn wide_stations_bar(
    button: Option<Div>,
    field: Div,
    account: AnyElement,
    window: &Window,
    cx: &App,
) -> Div {
    crate::shell::top_bar(cx)
        .line_height(relative(NATURAL_LINE))
        .child(stations_bar_lead(button, window, cx))
        .child(div().flex_1().min_w_0().pl_4().child(field.max_w(px(BAR_SEARCH_MAX_WIDTH))))
        .child(account)
}

/// A grey pill of the filter row around `content` (the JVM `Pill`).
fn pill(id: impl Into<ElementId>, content: Div, tones: Tones) -> Button {
    Button::new(id)
        .ghost()
        .rounded_full()
        .h(px(CHIP_HEIGHT))
        .min_h(px(CHIP_HEIGHT))
        .pl_3()
        .pr(px(10.))
        .bg(tones.field_pill)
        .child(content.gap(px(6.)).items_center())
}

fn pill_text(text: impl Into<SharedString>, tones: Tones, cx: &App) -> Div {
    chip_text(text, 13., cx).font_semibold().text_color(tones.ink_strong)
}

fn sort_label(sort: YmixStationSort) -> Str {
    match sort {
        YmixStationSort::Recommended => Str::YmixSortRecommended,
        YmixStationSort::Listening => Str::YmixSortListening,
        YmixStationSort::Popular => Str::YmixSortPopular,
        YmixStationSort::Liked => Str::YmixSortLiked,
        YmixStationSort::Newest => Str::YmixSortNewest,
    }
}

fn sort_hint(sort: YmixStationSort) -> Str {
    match sort {
        YmixStationSort::Recommended => Str::YmixSortRecommendedHint,
        YmixStationSort::Listening => Str::YmixSortListeningHint,
        YmixStationSort::Popular => Str::YmixSortPopularHint,
        YmixStationSort::Liked => Str::YmixSortLikedHint,
        YmixStationSort::Newest => Str::YmixSortNewestHint,
    }
}

/// The card's words as one: its title, by-line, what it plays and its numbers.
fn card_spoken(station: &YmixStation) -> String {
    let mut parts = vec![station.title.clone(), tf(Str::YmixStationBy, &[&station.creator.nickname])];
    if let Some(now) = &station.now {
        parts.push(if now.channel.is_empty() {
            now.title.clone()
        } else {
            format!("{} · {}", now.title, now.channel)
        });
    }
    parts.push(tf(Str::YmixListening, &[&format_count(station.listeners)]));
    parts.join(", ")
}

/// The signed-in account's id, `None` signed out (the JVM `signedInId`).
pub(crate) fn signed_in_id(state: &YmusicAccountState) -> Option<i64> {
    match state {
        YmusicAccountState::SignedIn(account) => Some(account.id),
        YmusicAccountState::SignedOut => None,
    }
}

/// The signed-in account's nickname, for the bars' account button.
pub(crate) fn signed_in_nickname(accounts: &YmusicAccounts) -> Option<String> {
    match accounts.state() {
        YmusicAccountState::SignedIn(account) => Some(account.nickname),
        YmusicAccountState::SignedOut => None,
    }
}

impl YmixStationsView {
    /// The list's app bar: the drawer, the mark, the search (a phone folds it to its icon), then the account (the JVM
    /// `StationListBar`).
    fn list_bar(&self, layout: StationListLayout, tones: Tones, window: &Window, cx: &mut Context<Self>) -> Div {
        let menu = (!rail_mode(window)).then(|| {
            let menu = action_icon("ymix-drawer", MaterialIcon::Menu, t(Str::CdMenu))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(YmixEvent::OpenDrawer)));
            self.bar_focus.button(BAR_MENU, menu, cx)
        });
        let account = account_button(
            signed_in_nickname(&self.services.accounts).as_deref(),
            (&self.bar_focus, BAR_ACCOUNT),
            ACCOUNT_AVATAR,
            tones,
            |view: &mut Self, _, cx| view.open_account(cx),
            cx,
        );
        if layout != StationListLayout::Phone {
            return wide_stations_bar(menu, self.search_field(tones, cx), account, window, cx);
        }
        let search = action_icon("ymix-station-search", MaterialIcon::Search, t(Str::YmixSearchStations))
            .on_click(cx.listener(|view, _, window, cx| view.open_search(window, cx)));
        crate::shell::top_bar(cx)
            .child(stations_bar_lead(menu, window, cx))
            .child(div().flex_1())
            .child(self.bar_focus.button(BAR_SEARCH, search, cx))
            .child(account)
    }

    /// The wide bar's search field, a button that opens the search page: the look of its
    /// [`creator_search_field`](crate::ymix_station_creator_parts::creator_search_field).
    fn search_field(&self, tones: Tones, cx: &mut Context<Self>) -> Div {
        let field = Button::new("ymix-station-search")
            .ghost()
            .w_full()
            .h(px(SEARCH_FIELD_HEIGHT))
            .rounded_full()
            .pl(px(14.))
            .pr_1()
            .bg(tones.field_pill)
            .border_1()
            .border_color(tones.divider)
            .accessibility_label(t(Str::YmixSearchStations))
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap(px(10.))
                    .items_center()
                    .child(Icon::new(MaterialIcon::Search).size(px(LINE_ICON)).text_color(tones.ink_muted))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(15.))
                            .text_color(tones.ink_secondary)
                            .child(t(Str::YmixSearchStations)),
                    ),
            )
            .on_click(cx.listener(|view, _, window, cx| view.open_search(window, cx)));
        self.bar_focus.button(BAR_SEARCH, field, cx).w_full()
    }

    /// My stations, the creator's way in.
    fn mine_pill(&self, tones: Tones, cx: &mut Context<Self>) -> Button {
        let content = h_flex()
            .child(Icon::new(MaterialIcon::SensorsOutlined).size(px(CHIP_ICON)).text_color(tones.ink_strong))
            .child(pill_text(t(Str::YmixMyStations), tones, cx));
        pill("ymix-my-stations", content, tones).on_click(cx.listener(|view, _, _, cx| view.open_mine(cx)))
    }

    /// The wide filter row's Create station button.
    fn create_button(&self, tones: Tones, cx: &mut Context<Self>) -> Button {
        crate::ymix_view::solid_button(
            "ymix-create-station",
            (tones.accent, tones.on_accent, tones.accent.opacity(0.9), tones.accent.opacity(0.8)),
            cx,
        )
        .rounded_full()
        .h(px(CHIP_HEIGHT))
        .min_h(px(CHIP_HEIGHT))
        .pl(px(10.))
        .pr_3()
        .child(
            h_flex()
                .gap_1()
                .items_center()
                .child(Icon::new(MaterialIcon::Add).size(px(CHIP_ICON)).text_color(tones.on_accent))
                .child(chip_text(t(Str::YmixCreateStation), 13., cx).font_bold().text_color(tones.on_accent)),
        )
        .on_click(cx.listener(|view, _, _, cx| view.create(cx)))
    }

    /// The phone's floating Create station.
    fn fab(&self, tones: Tones, cx: &mut Context<Self>) -> Div {
        let fab = crate::ymix_view::solid_button(
            "ymix-create-station-fab",
            (tones.accent, tones.on_accent, tones.accent.opacity(0.9), tones.accent.opacity(0.8)),
            cx,
        )
        .rounded_full()
        .h(px(FAB_HEIGHT))
        .pl_3()
        .pr_4()
        .shadow_lg()
        .child(
            h_flex()
                .gap(px(6.))
                .items_center()
                .child(Icon::new(MaterialIcon::Add).size(px(FAB_ICON)).text_color(tones.on_accent))
                .child(chip_text(t(Str::YmixCreateStation), 14., cx).font_bold().text_color(tones.on_accent)),
        )
        .on_click(cx.listener(|view, _, _, cx| view.create(cx)));
        self.fab_focus.button(0, fab, cx)
    }

    /// The sort, a menu of the orders, each with its one-line explanation; it reads "Sort" while none is chosen
    /// (Recommended) (the JVM `SortChip`).
    fn sort_chip(&self, sort: YmixStationSort, tones: Tones, cx: &mut Context<Self>) -> Div {
        let browser = self.browser.downgrade();
        let label = t(if sort == YmixStationSort::Recommended { Str::CdSort } else { sort_label(sort) });
        let content = h_flex()
            .child(Icon::new(MaterialIcon::SwapVert).size(px(CHIP_ICON)).text_color(tones.ink_muted))
            .child(pill_text(label, tones, cx))
            .child(Icon::new(MaterialIcon::ExpandMore).size(px(CHIP_ICON)).text_color(tones.ink_muted));
        let chip = pill("ymix-station-sort", content, tones)
            .accessibility_label(label)
            .track_focus(&self.filter_focus.handle(FILTER_SORT, cx))
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu.restyle(|style| style.check_visible = Some(false));
                for option in YmixStationSort::ALL {
                    let selected = option == sort;
                    let row = move |_: &mut Window, _: &mut App| {
                        h_flex()
                            .w_full()
                            .gap_3()
                            .items_center()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .py_1()
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_bold()
                                            .text_color(tones.ink_strong)
                                            .child(t(sort_label(option))),
                                    )
                                    .child(
                                        div().text_size(px(12.)).text_color(tones.ink_soft).child(t(sort_hint(option))),
                                    ),
                            )
                            .when(selected, |row| {
                                row.child(Icon::new(MaterialIcon::Check).size(px(20.)).text_color(tones.accent_ink))
                            })
                    };
                    let browser = browser.clone();
                    menu = menu.item(PopupMenuItem::element(row).checked(selected).on_click(move |_, _, cx| {
                        browser.update(cx, |browser, cx| browser.select(option, cx)).ok();
                    }));
                }
                menu
            });
        self.filter_focus.wrap(FILTER_SORT, chip, cx)
    }

    /// The country filter: All countries, then every country with stations on air and how many (the JVM
    /// `CountryChip`).
    fn country_chip(&self, browser: &Browsed, tones: Tones, cx: &mut Context<Self>) -> Div {
        let country = browser.country.clone();
        let name = |code: Option<&str>, voting: &YmixVoting| match code {
            Some(code) => voting.room_name(Some(code)),
            None => t(Str::YmixAllCountries).to_owned(),
        };
        let shown_name = name(country.as_deref(), &self.voting);
        let entries: Vec<(Option<String>, Option<i32>, String)> =
            std::iter::once((None, None, name(None, &self.voting)))
                .chain(browser.countries.iter().flat_map(|countries| countries.countries.iter()).map(|entry| {
                    (Some(entry.country.clone()), Some(entry.on_air), name(Some(&entry.country), &self.voting))
                }))
                .collect();
        let entries = Rc::new(entries);
        let (weak, opened) = (self.browser.downgrade(), self.browser.downgrade());
        let content = h_flex()
            .children(country.as_deref().map(|code| country_badge(code, tones, cx)))
            .child(pill_text(shown_name.clone(), tones, cx))
            .child(Icon::new(MaterialIcon::ExpandMore).size(px(CHIP_ICON)).text_color(tones.ink_muted));
        let chip = pill("ymix-station-country", content, tones)
            .accessibility_label(shown_name)
            .track_focus(&self.filter_focus.handle(FILTER_COUNTRY, cx))
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu.restyle(|style| style.check_visible = Some(false)).scrollable(true).max_h(px(420.));
                for (code, on_air, name) in entries.iter().cloned() {
                    let selected = code == country;
                    let badge_code = code.clone();
                    let row = move |_: &mut Window, cx: &mut App| {
                        h_flex()
                            .w_full()
                            .gap_3()
                            .items_center()
                            .children(badge_code.as_deref().map(|code| country_badge(code, tones, cx)))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(15.))
                                    .when(selected, |text| text.font_bold())
                                    .when(!selected, |text| text.font_medium())
                                    .text_color(tones.ink_strong)
                                    .child(name.clone()),
                            )
                            .children(on_air.map(|on_air| {
                                div()
                                    .text_size(px(13.))
                                    .text_color(tones.ink_soft)
                                    .font_features(tabular())
                                    .child(format_count(on_air))
                            }))
                            .when(selected, |row| {
                                row.child(Icon::new(MaterialIcon::Check).size(px(20.)).text_color(tones.accent_ink))
                            })
                    };
                    let browser = weak.clone();
                    menu = menu.item(PopupMenuItem::element(row).checked(selected).on_click(move |_, _, cx| {
                        let code = code.clone();
                        browser.update(cx, |browser, cx| browser.select_country(code, cx)).ok();
                    }));
                }
                menu
            })
            .on_open_change(move |open, _, cx| {
                if *open {
                    opened.update(cx, |browser, cx| browser.refresh_countries(cx)).ok();
                }
            });
        self.filter_focus.wrap(FILTER_COUNTRY, chip, cx)
    }

    /// The stations, one or two to a row, a page at a time as the list nears its end (the JVM `StationGrid`).
    fn grid(
        &self,
        browser: &Browsed,
        layout: StationListLayout,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let columns = card_columns(layout);
        let items = &browser.items;
        if let Some(visible) = self.rows.visible_rows(window) {
            let last = visible.end.saturating_sub(1);
            if self.last_visible.replace(Some(last)) != Some(last)
                && (last + 1) * columns >= items.len().saturating_sub(LOAD_MORE_AHEAD)
            {
                let browser = self.browser.downgrade();
                window.defer(cx, move |_, cx| {
                    browser.update(cx, |browser, cx| browser.load_more(cx)).ok();
                });
            }
        }
        let more = (browser.loading_more || browser.more_failure.is_some()).then(|| {
            let content: AnyElement = match &browser.more_failure {
                Some(_) => {
                    let retry = retry_text_button("ymix-stations-more-retry", tones).on_click(
                        cx.listener(|view, _, _, cx| view.browser.update(cx, |browser, cx| browser.load_more(cx))),
                    );
                    self.filter_focus.button(FILTER_RETRY, retry, cx).into_any_element()
                }
                None => list_spinner(tones).into_any_element(),
            };
            h_flex().w_full().p_4().justify_center().child(content).into_any_element()
        });
        let view = cx.entity().downgrade();
        let on_open: OnOpenStation = Rc::new(move |station, _, cx| {
            let station_id = station.id.clone();
            view.update(cx, |view, cx| view.open_station(&station_id, Some(station), cx)).ok();
        });
        let stops = self.focus.list_stops(0..items.len(), window, cx);
        let stations: Vec<&YmixStation> = items.iter().collect();
        let cx = &*cx;
        let rows = station_cards(&self.rows, &self.focus, &stations, layout, &on_open, more, tones, window, cx);
        let bottom = if layout == StationListLayout::Phone { FAB_HEIGHT + 24. } else { 16. };
        stops
            .wrap(div().id("ymix-stations-list").role(Role::List).w_full(), None, cx)
            .pb(px(bottom))
            .child(rows)
            .into_any_element()
    }

    /// The sort, the country and My stations, wrapping where they don't fit in a row; a wide screen's Create station at
    /// the end (the JVM `StationFilters`).
    fn filters(&self, browser: &Browsed, layout: StationListLayout, tones: Tones, cx: &mut Context<Self>) -> Div {
        let chips = h_flex()
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .gap_2()
            .child(self.sort_chip(browser.sort, tones, cx))
            .child(self.country_chip(browser, tones, cx))
            .child(self.filter_focus.button(FILTER_MINE, self.mine_pill(tones, cx), cx));
        h_flex()
            .w_full()
            .pt_2()
            .pb(px(card_spacing(layout)))
            .gap_2()
            .items_start()
            .child(chips)
            .when(layout != StationListLayout::Phone, |row| {
                row.child(self.filter_focus.button(FILTER_CREATE, self.create_button(tones, cx), cx))
            })
    }

    /// The filter row and the stations, scrolling together under the bar (the JVM `StationList`).
    fn list(&mut self, layout: StationListLayout, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let grid = self.browser.read(cx).grid.clone();
        crate::shell::track_scroll(&grid, cx);
        let browser = self.browser.read(cx).browsed();
        if !browser.loaded || browser.items.is_empty() {
            self.last_visible.set(None);
        }
        let filters = self.filters(&browser, layout, tones, cx);
        let body: AnyElement = match &browser.failure {
            _ if !browser.items.is_empty() => self.grid(&browser, layout, tones, window, cx),
            Some(failure) => {
                let retry = retry_text_button("ymix-stations-retry", tones)
                    .on_click(cx.listener(|view, _, _, cx| view.browser.update(cx, |browser, cx| browser.refresh(cx))));
                let retry = self.filter_focus.button(FILTER_RETRY, retry, cx);
                list_message("ymix-stations-failure", failure.clone(), Some(retry), tones)
                    .h_auto()
                    .flex_1()
                    .into_any_element()
            }
            None if browser.loaded => {
                list_message("ymix-stations-empty", t(Str::YmixStationsEmpty).to_owned(), None, tones)
                    .h_auto()
                    .flex_1()
                    .into_any_element()
            }
            None => h_flex().flex_1().justify_center().child(list_spinner(tones)).into_any_element(),
        };
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("ymix-stations-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&grid)
                    .child(v_flex().w_full().min_h_full().px(px(card_grid_margin(layout))).child(filters).child(body)),
            )
            .when(layout == StationListLayout::Phone, |area| {
                area.child(div().absolute().bottom_4().right_4().child(self.fab(tones, cx)))
            })
    }
}

/// Between the list's rows, and under the filters.
fn card_spacing(layout: StationListLayout) -> f32 {
    if layout == StationListLayout::Phone { CARD_GAP - 2. } else { 16. }
}

/// The station card grid's columns: one on a phone, two beyond.
fn card_columns(layout: StationListLayout) -> usize {
    if layout == StationListLayout::Phone { 1 } else { 2 }
}

/// The screen's margins either side of the station card grid.
pub(crate) fn card_grid_margin(layout: StationListLayout) -> f32 {
    if layout == StationListLayout::Phone { 16. } else { MARGIN_EXPANDED }
}

/// The rows of the grid station cards stand in (the JVM `StationCardGrid` and `stationCards`): `stations` as cards,
/// [`card_columns`] to a row, [`card_spacing`] apart, then `after` in a row of its own; inside a scroll container
/// that `rows` follows, between [`card_grid_margin`]s.
#[allow(clippy::too_many_arguments)]
pub(crate) fn station_cards(
    rows: &LazyRows,
    focus: &FocusList,
    stations: &[&YmixStation],
    layout: StationListLayout,
    on_open: &OnOpenStation,
    mut after: Option<AnyElement>,
    tones: Tones,
    window: &Window,
    cx: &App,
) -> Div {
    let columns = card_columns(layout);
    let card_rows = stations.len().div_ceil(columns);
    let count = card_rows + usize::from(after.is_some());
    rows.render(count, card_spacing(layout), [], window, |row| {
        if row == card_rows {
            return after.take().unwrap_or_else(|| div().into_any_element());
        }
        let mut line = h_flex().w_full().gap_4().items_stretch();
        for column in 0..columns {
            let index = row * columns + column;
            line = line.child(match stations.get(index) {
                Some(station) => div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .child(station_card(focus, index, station, layout, on_open, tones, cx))
                    .into_any_element(),
                None => div().flex_1().into_any_element(),
            });
        }
        line.into_any_element()
    })
}

/// A phone's card: the square picture beside the title, the creator, what plays and the numbers; a tablet's: the
/// 16:9 picture beside the same lines (the JVM `StationCard` / `WideStationCard`).
fn station_card(
    focus: &FocusList,
    index: usize,
    station: &YmixStation,
    layout: StationListLayout,
    on_open: &OnOpenStation,
    tones: Tones,
    cx: &App,
) -> Stateful<Div> {
    let thumb = match layout {
        StationListLayout::Phone => station_thumb(station, PHONE_THUMB, THUMB_CORNER, tones),
        StationListLayout::TabletPortrait => wide_video_thumb(
            station.now.as_ref().map(|now| now.video_id.as_str()),
            COMPACT_WIDE_THUMB_WIDTH,
            THUMB_CORNER,
            tones,
        ),
        StationListLayout::TabletLandscape => wide_video_thumb(
            station.now.as_ref().map(|now| now.video_id.as_str()),
            WIDE_THUMB_WIDTH,
            THUMB_CORNER,
            tones,
        ),
    };
    let text = v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(
            div()
                .truncate()
                .text_size(px(15.))
                .line_height(px(19.))
                .font_bold()
                .text_color(tones.ink_strong)
                .child(station.title.clone()),
        )
        .child(creator_line(station, 12., tones, cx))
        .children(station.now.as_ref().map(|now| now_playing_line(now, 12., tones)))
        .child(station_stats(
            ("ymix-station-card-stats", index),
            Some(station.listeners),
            Some(station.listened),
            Some(station.likes),
            12.,
            tones,
        ));
    let card = div().id(("ymix-station-card", index)).role(Role::Button).aria_label(card_spoken(station));
    let (on_open, station) = (on_open.clone(), station.clone());
    station_card_ground(focus.item(index, card, cx), tones)
        .w_full()
        .p(px(CARD_PADDING))
        .cursor_pointer()
        .on_click(move |_, window, cx| on_open(station.clone(), window, cx))
        .child(
            h_flex()
                .w_full()
                .items_center()
                .gap(px(if layout == StationListLayout::Phone { CARD_GAP } else { 16. }))
                .child(thumb)
                .child(text),
        )
}

impl Render for YmixStationsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_pending_create(cx);
        let station = self.sync_station(window, cx);
        let editor = self.sync_editor(window, cx);
        let mine = self.sync_mine(window, cx);
        // Only a page that tracks its own scroll lifts the bar.
        crate::shell::untrack_scroll(cx);
        let view = cx.entity().downgrade();
        window.on_next_frame(move |_, cx| {
            if crate::shell::bar_lift_stale(cx) {
                view.update(cx, |_, cx| cx.notify()).ok();
            }
        });
        if let Some((pages, _)) = &self.account {
            self.list_shown = false;
            return div().size_full().child(pages.clone());
        }
        let tones = Tones::of(cx);
        let list_shown = self.pages.is_empty();
        if list_shown && !std::mem::replace(&mut self.list_shown, true) {
            let browser = self.browser.downgrade();
            window.defer(cx, move |_, cx| {
                browser.update(cx, |browser, cx| browser.show(cx)).ok();
            });
        }
        self.list_shown = list_shown;
        let page: AnyElement = match self.pages.last() {
            Some(Page::Search { search, .. }) => search.clone().into_any_element(),
            Some(Page::Station(_)) => match station {
                Some(station) => station.into_any_element(),
                None => div().into_any_element(),
            },
            Some(Page::Mine) => match mine {
                Some(mine) => mine.into_any_element(),
                None => div().into_any_element(),
            },
            Some(Page::Editor(_)) => match editor {
                Some(editor) => editor.into_any_element(),
                None => div().into_any_element(),
            },
            None => {
                let layout = measured_layout(&self.size, window);
                let bar = self.list_bar(layout, tones, window, cx);
                let list = self.list(layout, tones, window, cx);
                let measured = self.size.clone();
                let view = cx.entity().downgrade();
                v_flex()
                    .size_full()
                    .bg(tones.surface)
                    .line_height(relative(NATURAL_LINE))
                    .child(bar)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(list)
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
                    .into_any_element()
            }
        };
        div().size_full().child(page)
    }
}

/// A station's Save as YouTube playlist and Download (FP-save-playlist*.dc.html; the JVM `StationCopies`), for anyone:
/// each reads the station's videos first (`reading` meanwhile), then opens the queue's Save as YouTube playlist dialog
/// or the playlist download page. A failed read is said.
pub(crate) struct StationCopies {
    stations: Arc<YmixStations>,
    log: Logger,
    ui: WeakEntity<YmixStationsView>,
    pub(crate) reading: bool,
    _read: Option<Task<()>>,
}

impl StationCopies {
    pub(crate) fn new(stations: Arc<YmixStations>, log: Logger, ui: WeakEntity<YmixStationsView>) -> Self {
        Self { stations, log, ui, reading: false, _read: None }
    }

    pub(crate) fn save_as_playlist(&mut self, station_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let stations = self.stations.clone();
        let read = async move { station_video_ids(&stations, &station_id).await };
        self.read("station videos to save", read, window, cx, |ids, window, cx| {
            if ids.is_empty() {
                window.push_notification(t(Str::YmixOffUnplayable), cx);
            } else {
                CreatePlaylist::open(ids, true, window, cx);
            }
        });
    }

    pub(crate) fn download(&mut self, station_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let stations = self.stations.clone();
        let ui = self.ui.clone();
        let read = async move { stations.videos(&station_id).await };
        self.read("station videos to download", read, window, cx, move |videos, _, cx| {
            let view = cx.new(|cx| station_download(&videos, cx));
            ui.update(cx, |_, cx| cx.emit(YmixEvent::OpenPlaylistDownload(view))).ok();
        });
    }

    fn read<T: Send + 'static>(
        &mut self,
        what: &'static str,
        read: impl Future<Output = YmixResult<T>> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(T, &mut Window, &mut App) + 'static,
    ) {
        if self.reading {
            return;
        }
        self.reading = true;
        cx.notify();
        let log = self.log.clone();
        self._read = Some(cx.spawn_in(window, async move |this, cx| {
            if let Some(result) = core(cx, read).await
                && let Some(value) = station_call(result, &log, what, no_refusal, cx)
            {
                cx.update(|window, cx| then(value, window, cx)).ok();
            }
            this.update(cx, |copies, cx| {
                copies.reading = false;
                cx.notify();
            })
            .ok();
        }));
    }
}
