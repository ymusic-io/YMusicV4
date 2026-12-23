//! A station (ST-station*.dc.html; the JVM `StationScreen`): the radio card (the square art, what plays and how far
//! it is) and Up next | Chat, on the voting room's layouts ([`station_layout`]): the phone's
//! collapsing radio card over pinned tabs, a short wide window's radio card beside the tabs, from 890 (710 wider than
//! tall) the player column beside the tabs, from 1500 beside Up next and Chat. Opening it plays nothing: the station
//! shows from the played room ([`YmixServices::room`]) when that is on it, else from [`YmixServices::preview`]
//! ([`StationSource`]), and the play button over the card tunes in, moving the played room to it; the player follows
//! its `now` through [`YmixLive`] and keeps the station when the screen is left. Up next is the station's whole
//! playlist, the song on for everyone marked live in it and the player's own in accent; a song tapped in it plays for
//! this listener alone, out of sync, until Sync with everyone or the live song is tapped. A video the player can't
//! play here shows why (ST-unavailable*.dc.html); [`YmixLive`] reports it. Opened by its creator it is the host's
//! screen ([`StationHost`]).

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::component::{Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Map;
use ym_common::log::Logger;
use ym_i18n::{Str, t, tf};
use ym_image_loader::async_image::async_image_of;
use ym_remote_play::RemoteLiveState;
use ym_ymix::{YmixConnection, YmixMe, YmixPlay, YmixRoom, YmixRoomState, YmixStation, YmixTrack, YmixViewer};
use ym_ymusic_account::YmusicAccountState;

use crate::a11y::{FocusList, announced, cached_view, heading, label, list_item};
use crate::action_icon::{ICON, action_icon, auto_mirrored, sized_action_icon};
use crate::assets::MaterialIcon;
use crate::graph::{AppGraph, on_core};
use crate::lazy_rows::LazyRows;
use crate::mini_player::clock;
use crate::playback::{PlaybackFailure, QueueItem};
use crate::spinner::Spinner;
use crate::spring::Spring;
use crate::ymix_ambience::{PHONE_STRENGTH, YmixAmbience, ambience_art};
use crate::ymix_brand::{chip_text, live_dot, station_row_heading};
use crate::ymix_chat::{ChatHost, YmixChat};
use crate::ymix_live::{LiveFailure, YMIX_QUEUE_PREFIX, YmixLive, live_first, ymix_thumbnail_url};
use crate::ymix_services::{PreviewHold, YmixServices};
use crate::ymix_station_editor::MyStations;
use crate::ymix_station_host::{HostRefresh, HostScreen, StationHost, host_bar_line};
use crate::ymix_station_parts::{
    ART_SHADOW, CANT_PLAY_DIM, CARD_GAP, CHIP_ICON, LANDSCAPE_ART_FROM, LANDSCAPE_COLUMN_FROM, LANDSCAPE_PLAYER_SHARE,
    LIKE_HEIGHT, MARGIN_EXPANDED, MENU_HIT, MENU_SPINNER, PANEL_CORNER, PANEL_TABS_WIDTH, PLAYER_COLUMN_SHARE,
    PLAYER_COLUMN_WIDTH, PORTRAIT_CHAT_MIN_SHOWN, PlayingRowFollow, RADIO_ART, RADIO_ART_LANDSCAPE_MIN,
    RADIO_ART_LARGE, RADIO_ART_LARGE_FROM, RADIO_ART_PHONE, RADIO_CORNER, RADIO_PROGRESS_HEIGHT, ROW_THUMB_WIDTH,
    STATE_ICON, StationLayout, UpNextMarks, UpNextRow, WIDE_ROW_THUMB_WIDTH, cant_play_on_picture, compact_count,
    creator_line, list_message, list_spinner, station_layout, tabular, up_next_item,
};
use crate::ymix_stations::{StationCopies, YmixStationsView};
use crate::ymix_view::{
    NATURAL_LINE, Reconnecting, ScreenList, Tones, YmixVoting, capture_unless_environmental, clock_tick, core,
    failed_status, format_count, join_overlay, joining_status, list_box, listening_badge, offline_status,
    played_fraction, retry_button, say, status_box, sync_overlay, tabs, weighted, ymix_error_text,
};
use crate::youtube_thumbnails::art_request_sources;

const BAR_BACK: usize = 0;
const BAR_LIKE: usize = 1;
const BAR_MORE: usize = 1;
const BAR_STATION_MENU: usize = 2;
const STOP_JOIN: usize = 0;
const STOP_RETRY: usize = 1;
const STOP_TAB_UP_NEXT: usize = 2;
const STOP_TAB_CHAT: usize = 3;
/// An Up next row's height until measured.
const UP_NEXT_ROW_ESTIMATE: f32 = 60.;

/// A song of Up next tapped: [`StationView::on_pick`].
pub(crate) type OnTrackPick = Rc<dyn Fn(&YmixTrack, &mut App)>;

/// A station opened in the ymix section (the JVM `StationPage.Station`); it outlives its screen.
pub(crate) struct StationPage {
    pub(crate) station_id: String,
    /// What the opener knew of the station, shown until the room or the service says more.
    pub(crate) seed: Option<YmixStation>,
    /// Leads back to where the station was opened from when that is outside the ymix section.
    pub(crate) return_to: RefCell<Option<ReturnTo>>,
}

/// Where back from a station opened from outside the ymix section goes (the JVM `StationPage.Station.returnTo`).
pub(crate) type ReturnTo = Rc<dyn Fn(&mut App)>;

impl StationPage {
    pub(crate) fn new(station_id: String, seed: Option<YmixStation>, return_to: Option<ReturnTo>) -> Self {
        Self { station_id, seed, return_to: RefCell::new(return_to) }
    }
}

/// Which room a station screen shows (the JVM `StationSource`): the played room ([`YmixServices::room`]) once it
/// holds the station's state (or is on the station and the preview hasn't loaded it); else the preview, held on the
/// station while [`Self::preview_wanted`]. Pressing play moves the played room to the station while the preview's
/// state stays on screen, until the played room's own `state` hands over.
#[derive(Clone)]
struct StationSource {
    station_id: String,
    room: Arc<YmixRoom>,
    preview: Arc<YmixRoom>,
}

impl StationSource {
    fn on_station(&self, state: &YmixRoomState) -> bool {
        state.room_id.as_deref() == Some(self.station_id.as_str())
    }

    /// The played room is on the station.
    fn played_here(&self) -> bool {
        self.on_station(&self.room.state())
    }

    fn shows_played(&self) -> bool {
        shows_played_room(&self.station_id, &self.room.state(), &self.preview.state())
    }

    /// The preview is needed: the played room is elsewhere, or is joining the station the preview already has.
    fn preview_wanted(&self) -> bool {
        let room = self.room.state();
        !self.on_station(&room) || (!room.loaded && self.on_station(&self.preview.state()))
    }

    fn shown(&self) -> &Arc<YmixRoom> {
        if self.shows_played() { &self.room } else { &self.preview }
    }

    fn state(&self) -> Arc<YmixRoomState> {
        let (room, preview) = (self.room.state(), self.preview.state());
        if shows_played_room(&self.station_id, &room, &preview) { room } else { preview }
    }

    /// What this install reported through either room: still hidden after the hand-over.
    fn reported(&self) -> BTreeSet<i64> {
        let mut reported = self.room.state().reported.clone();
        reported.extend(self.preview.state().reported.iter().copied());
        reported
    }
}

/// The played room once it has `station_id`'s state, or while it is joining it and the preview has none; else the
/// preview (the JVM `showsPlayedRoom`).
fn shows_played_room(station_id: &str, played: &YmixRoomState, preview: &YmixRoomState) -> bool {
    let here = |state: &YmixRoomState| state.room_id.as_deref() == Some(station_id);
    here(played) && (played.loaded || !(here(preview) && preview.loaded))
}

/// The newer of `held` and `other` by ver (the JVM `newerMe`).
fn newer_me(held: Option<YmixMe>, other: Option<YmixMe>) -> Option<YmixMe> {
    match (held, other) {
        (Some(held), Some(other)) if other.ver > held.ver => Some(other),
        (None, other) => other,
        (held, _) => held,
    }
}

/// What the screen keeps beside the room's state: the account's like, and the service's word on the station (the
/// JVM `StationExtras`).
#[derive(Default)]
struct StationExtras {
    liked: bool,
    /// The count a like or unlike answered, and the station's ver it answered on: shown until a newer ver comes.
    answered_likes: Option<(i64, i32)>,
    liking: bool,
    detail: Option<YmixStation>,
    /// The service doesn't know the station.
    missing: bool,
}

impl StationExtras {
    fn likes(&self, station: &YmixStation) -> i32 {
        self.answered_likes.filter(|(ver, _)| station.ver <= *ver).map_or(station.likes, |(_, likes)| likes)
    }
}

pub(crate) enum StationEvent {
    Back,
}

/// Save as YouTube playlist and Download for `station_id`, the station's ⋮ for anyone (the JVM `StationMenuItems`).
#[derive(Clone)]
pub(crate) struct StationMenuItems {
    pub(crate) copies: Entity<StationCopies>,
    pub(crate) station_id: String,
}

impl StationMenuItems {
    /// The JVM `StationMenuEntries`.
    pub(crate) fn entries(&self, menu: PopupMenu) -> PopupMenu {
        let (copies, station_id) = (self.copies.downgrade(), self.station_id.clone());
        let save = {
            let (copies, station_id) = (copies.clone(), station_id.clone());
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                copies.update(cx, |copies, cx| copies.save_as_playlist(station_id.clone(), window, cx)).ok();
            }
        };
        let download = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            copies.update(cx, |copies, cx| copies.download(station_id.clone(), window, cx)).ok();
        };
        menu.item(PopupMenuItem::new(t(Str::YmixSaveAsYtPlaylist)).on_click(save))
            .item(PopupMenuItem::new(t(Str::DownloadAction)).on_click(download))
    }
}

/// The ⋮ opening `entries`, a spinner while the station's videos are read for `menu` (the JVM `StationMenuButton`); the
/// bar's `index`th stop of `focus`.
pub(crate) fn station_menu_button(
    id: &'static str,
    menu: Option<&StationMenuItems>,
    (focus, index): (&FocusList, usize),
    entries: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    tones: Tones,
    cx: &App,
) -> Div {
    if menu.is_some_and(|menu| menu.copies.read(cx).reading) {
        return h_flex()
            .flex_shrink_0()
            .size(px(MENU_HIT))
            .items_center()
            .justify_center()
            .child(div().text_color(tones.ink_muted).child(Spinner::new().with_size(px(MENU_SPINNER))));
    }
    let button = sized_action_icon(id, MaterialIcon::MoreVert, t(Str::CdMore), ICON, MENU_HIT)
        .track_focus(&focus.handle(index, cx))
        .dropdown_menu_with_anchor(Anchor::TopRight, entries);
    focus.wrap(index, button, cx)
}

pub(crate) struct StationView {
    page: Rc<StationPage>,
    services: Arc<YmixServices>,
    source: StationSource,
    live: Entity<YmixLive>,
    log: Logger,
    voting: YmixVoting,
    /// The window is in sight (the JVM `Lifecycle.State.STARTED`): the rooms are held, their streams viewed and the
    /// clock ticking only then.
    started: bool,
    /// The played room's viewer, and the preview's.
    viewers: (YmixViewer, YmixViewer),
    /// The view last told to both rooms: the chat, Up next.
    viewed: Cell<(bool, bool)>,
    /// The played room is held for the screen ([`YmixLive::set_screen_shown`]): in sight while it is on the station.
    holds_room: bool,
    /// The preview, held while in sight and [`StationSource::preview_wanted`].
    preview_hold: Option<PreviewHold>,
    extras: StationExtras,
    account_id: Option<i64>,
    chat: YmixChat,
    chat_tab: bool,
    /// The area under the bar as last laid out, for the layout.
    size: Rc<Cell<(f32, f32)>>,
    /// The layout last rendered.
    layout: Cell<StationLayout>,
    /// The art and the audio's wave over the picture while this station plays here (Now Playing's audio-only view).
    ambience: Entity<YmixAmbience>,
    /// Phone portrait: the radio card's height as last laid out, how far it is collapsed (shared by both tabs), its
    /// collapsing on a short screen, and the list's bounds.
    radio_height: Rc<Cell<f32>>,
    collapse: f32,
    collapse_spring: Option<Spring>,
    check_short_chat: bool,
    portrait_list_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Landscape's player side as last laid out, for the radio card's height.
    landscape_height: Rc<Cell<f32>>,
    /// The player column's art area as last laid out, for the art's size.
    art_box: Rc<Cell<(f32, f32)>>,
    reconnecting: Reconnecting,
    bar_focus: FocusList,
    focus: FocusList,
    up_next_focus: FocusList,
    up_next_scroll: ScrollHandle,
    up_next_rows: LazyRows,
    up_next_follow: PlayingRowFollow,
    /// The video the player is on while it plays this station (the JVM `playingHere`): Up next's row in accent.
    playing_here: Option<String>,
    /// The live mode of the TV played on as last drawn, while it steers this screen.
    steered_live: Option<Option<RemoteLiveState>>,
    /// Up next's and the chat's scroll containers as views of their own ([`ScreenList`]).
    up_next_view: Entity<ScreenList<Self>>,
    chat_view: Entity<ScreenList<Self>>,
    copies: Entity<StationCopies>,
    /// The screen as its creator's, shown while the signed-in account made the station.
    host: Entity<StationHost>,
    host_refresh: HostRefresh,
    _tick: Option<Task<()>>,
    _detail: Option<Task<()>>,
}

impl EventEmitter<StationEvent> for StationView {}

impl ChatHost for StationView {
    fn chat(&mut self) -> &mut YmixChat {
        &mut self.chat
    }
}

impl StationView {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        page: Rc<StationPage>,
        services: Arc<YmixServices>,
        live: Entity<YmixLive>,
        (mine, ui): (Entity<MyStations>, WeakEntity<YmixStationsView>),
        voting: YmixVoting,
        started: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut props = Map::new();
        props.insert("station".into(), page.station_id.clone().into());
        let log = cx.global::<AppGraph>().log.fork_with("ymix-station", props);
        let source = StationSource {
            station_id: page.station_id.clone(),
            room: services.room.clone(),
            preview: services.preview.clone(),
        };
        for room in [&source.room, &source.preview] {
            crate::ymusic_account_dialog::follow(room.subscribe(), cx, |view: &mut Self, _, cx| {
                view.rooms_changed(cx);
            });
        }
        crate::ymusic_account_dialog::follow(source.room.subscribe_me(), cx, |_: &mut Self, _, cx| cx.notify());
        crate::ymusic_account_dialog::follow(services.accounts.subscribe(), cx, |view: &mut Self, state, cx| {
            view.account_changed(&state, cx);
        });
        cx.observe(&live, |_, _, cx| cx.notify()).detach();
        let playback = live.read(cx).playback().clone();
        let playing_here = Self::playing_here_of(&page.station_id, cx);
        if let Some(player) = crate::routed_player::current(cx) {
            cx.observe(&player, |view: &mut Self, _, cx| {
                let playing_here = Self::playing_here_of(&view.page.station_id, cx);
                let steered_live = crate::ymix_live::steered(cx).map(|remote| remote.live_state.clone());
                if playing_here != view.playing_here || steered_live != view.steered_live {
                    view.playing_here = playing_here;
                    view.steered_live = steered_live;
                    cx.notify();
                }
            })
            .detach();
        }
        cx.on_release(|view: &mut Self, cx| {
            view.source.room.view(view.viewers.0, false, false, false, None);
            view.source.preview.view(view.viewers.1, false, false, false, None);
            if view.holds_room {
                view.live.update(cx, |live, cx| live.set_screen_shown(false, cx));
            }
        })
        .detach();
        let this = cx.entity();
        let up_next_view = cx.new(|cx| ScreenList::new(&this, Self::build_up_next, cx));
        let chat_view = cx.new(|cx| ScreenList::new(&this, Self::build_chat, cx));
        let ambience = cx.new(|cx| YmixAmbience::new(playback, cx));
        let chat = YmixChat::new(source.room.clone(), voting.clone(), log.clone(), Str::YmixChatInputStation, cx);
        let screen: HostScreen = {
            let view = this.downgrade();
            Rc::new(move |cx: &App| {
                let view = view.upgrade()?;
                let view = view.read(cx);
                let state = view.source.state();
                let station = view.station(&state)?;
                let listeners =
                    if view.live_here(&state) && state.loaded { state.listeners } else { station.listeners };
                Some((station, listeners))
            })
        };
        let copies = cx.new(|_| StationCopies::new(services.stations.clone(), log.clone(), ui.clone()));
        cx.observe(&copies, |_, _, cx| cx.notify()).detach();
        let host = cx.new(|_| {
            let played = (services.stations.clone(), services.room.clone());
            StationHost::new(page.station_id.clone(), played, (mine, ui), screen, log.clone())
        });
        let viewport = window.viewport_size();
        let up_next_scroll = ScrollHandle::new();
        let account_id = match services.accounts.state() {
            YmusicAccountState::SignedIn(account) => Some(account.id),
            YmusicAccountState::SignedOut => None,
        };
        let mut view = Self {
            viewers: (source.room.viewer(), source.preview.viewer()),
            page,
            services,
            source,
            live,
            log,
            voting,
            started: false,
            viewed: Cell::new((false, false)),
            holds_room: false,
            preview_hold: None,
            extras: StationExtras::default(),
            account_id,
            chat,
            chat_tab: false,
            size: Rc::new(Cell::new((f32::from(viewport.width), f32::from(viewport.height)))),
            layout: Cell::new(StationLayout::Portrait),
            ambience,
            radio_height: Rc::new(Cell::new(0.)),
            collapse: 0.,
            collapse_spring: None,
            check_short_chat: false,
            portrait_list_bounds: Rc::new(Cell::new(Bounds::default())),
            landscape_height: Rc::new(Cell::new(0.)),
            art_box: Rc::new(Cell::new((0., 0.))),
            reconnecting: Reconnecting::default(),
            bar_focus: FocusList::new(None),
            focus: FocusList::new(None),
            up_next_focus: FocusList::new(Some(up_next_scroll.clone())),
            up_next_rows: LazyRows::new(up_next_scroll.clone(), UP_NEXT_ROW_ESTIMATE),
            up_next_follow: PlayingRowFollow::default(),
            playing_here,
            steered_live: None,
            up_next_scroll,
            up_next_view,
            chat_view,
            copies,
            host,
            host_refresh: HostRefresh::default(),
            _tick: None,
            _detail: None,
        };
        view.set_started(started, cx);
        view.fetch_detail(cx);
        view.rooms_changed(cx);
        view
    }

    pub(crate) fn page(&self) -> &Rc<StationPage> {
        &self.page
    }

    /// The song the routed player plays of this station's queue (the JVM `playingHere`): this computer's, or the TV's.
    fn playing_here_of(station_id: &str, cx: &App) -> Option<String> {
        let player = crate::routed_player::current(cx)?;
        let player = player.read(cx).view(cx);
        let here = player.queue_id().strip_prefix(YMIX_QUEUE_PREFIX) == Some(station_id);
        player.current().and_then(QueueItem::video_id).filter(|_| here).map(str::to_owned)
    }

    /// In sight the screen views its streams and holds its rooms; out of sight it stops viewing them and lets go.
    pub(crate) fn set_started(&mut self, started: bool, cx: &mut Context<Self>) {
        if started == self.started {
            return;
        }
        self.started = started;
        self.tell_wanted_view();
        self.sync_holds(cx);
        self._tick = started.then(|| clock_tick(cx));
        cx.notify();
    }

    /// The streams the layout shows while in sight: the open tab's, or both beside each other.
    fn tell_wanted_view(&self) {
        let both = self.layout.get() == StationLayout::ThreeColumns;
        self.tell_view(self.started && (both || self.chat_tab), self.started && (both || !self.chat_tab));
    }

    /// On both rooms, for this station only: the played room's join to it then carries the view already.
    fn tell_view(&self, chat: bool, playlist: bool) {
        if self.viewed.replace((chat, playlist)) != (chat, playlist) {
            let station = Some(self.page.station_id.as_str());
            self.source.room.view(self.viewers.0, false, chat, playlist, station);
            self.source.preview.view(self.viewers.1, false, chat, playlist, station);
        }
    }

    /// The played room is held while in sight and on this station, the preview while in sight and wanted.
    fn sync_holds(&mut self, cx: &mut Context<Self>) {
        let holds_room = self.started && self.source.played_here();
        if holds_room != self.holds_room {
            self.holds_room = holds_room;
            self.live.update(cx, |live, cx| live.set_screen_shown(holds_room, cx));
        }
        let wants_preview = self.started && self.source.preview_wanted();
        if wants_preview != self.preview_hold.is_some() {
            self.preview_hold = wants_preview.then(|| self.services.hold_preview(&self.page.station_id));
        }
    }

    /// Either room changed: what shows, and which rooms are held.
    fn rooms_changed(&mut self, cx: &mut Context<Self>) {
        let state = self.source.state();
        let here = self.live_here(&state);
        self.chat.set_room(self.source.shown().clone());
        self.chat.note_play(&state, here);
        self.reconnecting.update(here && state.loaded && state.connection == YmixConnection::Reconnecting, cx);
        self.sync_holds(cx);
        self.sync_host(cx);
        cx.notify();
    }

    fn account_changed(&mut self, state: &YmusicAccountState, cx: &mut Context<Self>) {
        let account_id = match state {
            YmusicAccountState::SignedIn(account) => Some(account.id),
            YmusicAccountState::SignedOut => None,
        };
        if account_id != self.account_id {
            self.account_id = account_id;
            self.fetch_detail(cx);
            self.sync_host(cx);
        }
        cx.notify();
    }

    /// The signed-in account made the station: the screen is its host's.
    fn hosting(&self, state: &YmixRoomState) -> bool {
        self.account_id.is_some()
            && self.station(state).is_some_and(|station| station.creator.user_id == self.account_id)
    }

    /// The host's playlist kept in step with the play on now (as the clock moves too), the live playlist and the
    /// station's ver while the screen is its creator's (the JVM `HostRefresh`).
    fn sync_host(&mut self, cx: &mut Context<Self>) {
        let state = self.source.state();
        let here = self.live_here(&state);
        let server_now = self.source.shown().server_now();
        let key = self.hosting(&state).then(|| {
            (
                state.playing_at(server_now).filter(|_| here).map(|now| now.seq),
                state.playlist.clone().filter(|_| here),
                self.station(&state).map(|station| station.ver),
            )
        });
        self.host_refresh.update(&self.host, key, cx);
    }

    /// The station and the account's like, from the service.
    fn fetch_detail(&mut self, cx: &mut Context<Self>) {
        let (stations, station_id, log) =
            (self.services.stations.clone(), self.page.station_id.clone(), self.log.clone());
        let fetched = on_core(cx, async move { stations.get(&station_id).await });
        self._detail = Some(cx.spawn(async move |view, cx| {
            let Some(result) = fetched.await else { return };
            view.update(cx, |view, cx| {
                match result {
                    Ok(detail) => {
                        view.extras.detail = Some(detail.station);
                        view.extras.liked = detail.liked;
                        view.extras.missing = false;
                    }
                    Err(error) if error.refusal().is_some_and(|refusal| refusal.reason == "unknown_station") => {
                        view.extras.missing = true;
                    }
                    Err(error) => log.warn("ymix: station detail failed", Some(&error)),
                }
                view.sync_host(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Signed out, the account first; else the like or unlike shows at once and is rolled back if the service
    /// refuses it.
    fn like(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.account_id.is_none() {
            self.voting.show_account(window, cx);
            return;
        }
        if self.extras.liking {
            return;
        }
        let was = self.extras.liked;
        let station_id = self.page.station_id.clone();
        let state = self.source.state();
        let at_ver = state
            .station
            .as_ref()
            .filter(|station| station.id == station_id)
            .or(self.extras.detail.as_ref())
            .map_or(0, |station| station.ver);
        self.extras.liking = true;
        self.extras.liked = !was;
        cx.notify();
        let (stations, log) = (self.services.stations.clone(), self.log.clone());
        cx.spawn_in(window, async move |view, cx| {
            let answered = core(cx, async move {
                if was { stations.unlike(&station_id).await } else { stations.like(&station_id).await }
            })
            .await;
            let failure = match &answered {
                Some(Err(error)) => {
                    capture_unless_environmental(&log, error, "ymix: station like failed");
                    Some(ymix_error_text(error, false))
                }
                _ => None,
            };
            view.update(cx, |view, cx| {
                match answered {
                    Some(Ok(answer)) => {
                        view.extras.liked = answer.liked;
                        view.extras.answered_likes = Some((at_ver, answer.likes));
                    }
                    _ => view.extras.liked = was,
                }
                view.extras.liking = false;
                cx.notify();
            })
            .ok();
            if let Some(text) = failure {
                say(cx, text);
            }
        })
        .detach();
    }

    /// Up next | Chat. In phone portrait the chat opening on a short screen collapses the card.
    fn select_tab(&mut self, chat: bool, cx: &mut Context<Self>) {
        if chat != self.chat_tab {
            self.chat_tab = chat;
            self.check_short_chat = chat && self.layout.get() == StationLayout::Portrait;
            self.tell_wanted_view();
            cx.notify();
        }
    }

    /// Debug builds: `chat` opens the chat tab.
    pub(crate) fn dev_route(&mut self, spec: &str, cx: &mut Context<Self>) {
        if spec == "chat" {
            self.select_tab(true, cx);
        }
    }

    fn live_here(&self, state: &YmixRoomState) -> bool {
        state.room_id.as_deref() == Some(self.page.station_id.as_str())
    }

    /// The shown room's station while it watches this one, else what the service said, else what the opener knew.
    fn station(&self, state: &YmixRoomState) -> Option<YmixStation> {
        state
            .station
            .clone()
            .filter(|station| self.live_here(state) && station.id == self.page.station_id)
            .or_else(|| self.extras.detail.clone())
            .or_else(|| self.page.seed.clone())
    }

    /// Up next's list, as `up_next_view` draws it: the wide rows beside the player column.
    fn build_up_next(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.shown(cx);
        let thumb_width = match self.layout.get() {
            StationLayout::Portrait | StationLayout::Landscape => ROW_THUMB_WIDTH,
            StationLayout::PlayerTabs | StationLayout::ThreeColumns => WIDE_ROW_THUMB_WIDTH,
        };
        let list = self.up_next_list(&shown, thumb_width, Tones::of(cx), window, cx);
        v_flex().size_full().child(list).into_any_element()
    }

    /// The chat's scroll container and lines, as `chat_view` draws it.
    fn build_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (state, reported) = (self.source.state(), self.source.reported());
        let server_now = self.source.shown().server_now();
        self.chat.list("ymix-station-chat-scroll", &state, &reported, server_now, window, cx)
    }
}

/// What one frame of the screen shows: the shown room's state ([`StationSource`]) while it watches the station, else
/// the opener's.
struct Shown {
    state: Arc<YmixRoomState>,
    station: Option<YmixStation>,
    loaded: bool,
    connection: YmixConnection,
    now: Option<YmixPlay>,
    listeners: Option<i32>,
    likes: Option<i32>,
    server_now: i64,
    /// The newer of the shown room's `me` and the account's own ([`YmixRoom::me`] of the played room).
    me: Option<YmixMe>,
    /// The player plays this station: no play button, Sync with everyone while out of sync.
    following_here: bool,
    /// The player follows a station on its own way: this one's "Sync with everyone" shows while `following_here`.
    out_of_sync: bool,
    /// The player's failure on the play on now, while it is on.
    cant_play: Option<LiveFailure>,
    /// The screen is the station's creator's.
    hosting: bool,
}

impl StationView {
    fn shown(&self, cx: &App) -> Shown {
        let state = self.source.state();
        let here = self.live_here(&state);
        let station = self.station(&state);
        let loaded = here && state.loaded;
        let hosting = self.hosting(&state);
        let server_now = self.source.shown().server_now();
        let now = state.playing_at(server_now).cloned().filter(|_| here);
        Shown {
            station: station.clone(),
            loaded,
            connection: if here { state.connection } else { YmixConnection::Connecting },
            listeners: loaded.then_some(state.listeners),
            likes: station.as_ref().map(|station| self.extras.likes(station)),
            server_now,
            me: newer_me(state.me.clone(), self.source.room.me()),
            following_here: crate::ymix_live::live_following(cx) && self.source.played_here(),
            out_of_sync: crate::ymix_live::live_out_of_sync(cx),
            cant_play: crate::ymix_live::live_failed(cx).filter(|failed| {
                failed.room_id == self.page.station_id && now.as_ref().is_some_and(|now| now.seq == failed.seq)
            }),
            now,
            hosting,
            state,
        }
    }

    fn missing(&self, shown: &Shown) -> bool {
        (self.live_here(&shown.state) && shown.state.error.as_deref() == Some("unknown_room")) || self.extras.missing
    }

    fn off_air(shown: &Shown) -> bool {
        shown.loaded && shown.now.is_none() && shown.station.as_ref().is_some_and(|station| !station.on_air)
    }

    /// The station's title and creator, its like, and back; to its host, that it is theirs and its menu (the JVM
    /// `StationBar`).
    fn render_bar(&self, shown: &Shown, tones: Tones, cx: &mut Context<Self>) -> Div {
        let back = action_icon("ymix-station-back", auto_mirrored(MaterialIcon::ArrowBack), t(Str::CdBack))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(StationEvent::Back)));
        let title = v_flex()
            .flex_1()
            .min_w_0()
            .child(
                heading(
                    "ymix-station-title",
                    1,
                    shown.station.as_ref().map(|station| station.title.clone()).unwrap_or_default(),
                )
                .truncate()
                .text_size(px(17.))
                .font_bold()
                .text_color(tones.ink),
            )
            .map(|title| match &shown.station {
                _ if shown.hosting => {
                    title.child(host_bar_line(shown.station.as_ref().is_some_and(|station| station.on_air), tones))
                }
                Some(station) => title.child(creator_line(station, 12., tones, cx)),
                None => title,
            });
        let bar = crate::shell::top_bar(cx).child(self.bar_focus.button(BAR_BACK, back, cx)).child(title);
        let menu = StationMenuItems { copies: self.copies.clone(), station_id: self.page.station_id.clone() };
        if shown.hosting {
            let station = shown.station.as_ref();
            bar.child(StationHost::menu(&self.host, station, Some(menu), (&self.bar_focus, BAR_MORE), tones, cx))
        } else {
            let entries = {
                let menu = menu.clone();
                move |popup, _: &mut Window, _: &mut Context<PopupMenu>| menu.entries(popup)
            };
            let station_menu = station_menu_button(
                "ymix-station-more",
                Some(&menu),
                (&self.bar_focus, BAR_STATION_MENU),
                entries,
                tones,
                cx,
            );
            bar.children(shown.likes.map(|likes| self.like_button(likes, tones, cx))).child(station_menu)
        }
    }

    /// The host's strip: under the radio card on a phone, a `card` under the player column.
    fn host_strip(&self, shown: &Shown, card: bool, tones: Tones, cx: &App) -> Option<Div> {
        shown.hosting.then(|| StationHost::strip(&self.host, shown.station.as_ref(), card, tones, cx))
    }

    fn like_button(&self, likes: i32, tones: Tones, cx: &mut Context<Self>) -> Div {
        let liked = self.extras.liked;
        let action = t(if liked { Str::YmixUnlike } else { Str::YmixLike });
        let count = compact_count(likes);
        let fill = tones.field_pill;
        let button = crate::ymix_view::solid_button(
            "ymix-station-like",
            (
                fill,
                tones.ink_strong,
                fill.blend(tones.ink_strong.opacity(0.06)),
                fill.blend(tones.ink_strong.opacity(0.1)),
            ),
            cx,
        )
        .rounded_full()
        .h(px(LIKE_HEIGHT))
        .pl_3()
        .pr_4()
        .gap(px(6.))
        .accessibility_label(format!("{action}, {count}"))
        .tooltip(action)
        .child(
            Icon::new(if liked { MaterialIcon::Favorite } else { MaterialIcon::FavoriteBorderOutlined })
                .size(px(CHIP_ICON + 4.))
                .text_color(if liked { tones.accent_ink } else { tones.ink_strong }),
        )
        .child(div().text_size(px(14.)).font_bold().text_color(tones.ink_strong).font_features(tabular()).child(count))
        .on_click(cx.listener(|view, _, window, cx| view.like(window, cx)));
        self.bar_focus.button(BAR_LIKE, button, cx)
    }

    /// The station's picture before it plays (the JVM `RadioStatus`): joining it, offline with Try again, failed, or
    /// waiting for its next play.
    fn radio_status(&self, shown: &Shown, tones: Tones, cx: &mut Context<Self>) -> AnyElement {
        let retry = || retry_button(self.source.shown(), (&self.focus, STOP_RETRY), tones, cx);
        let failure = shown.state.failure.as_deref().filter(|_| self.live_here(&shown.state));
        match failure {
            Some(code) if !shown.loaded && shown.connection == YmixConnection::Failed => failed_status(code, retry()),
            _ if !shown.loaded && shown.connection == YmixConnection::Offline => {
                offline_status(shown.state.retry_at, shown.server_now, retry())
            }
            _ if !shown.loaded => {
                let name = shown.station.as_ref().map(|station| station.title.as_str()).unwrap_or_default();
                joining_status(name, tones, cx)
            }
            _ => list_spinner(tones).into_any_element(),
        }
    }

    /// Over the whole card while the station doesn't play here as it plays for everyone: why the player can't play
    /// it, the play button while the player doesn't follow it, or Sync with everyone while out of sync (the JVM
    /// `CardOverlay`). The button stands in the card's middle, or over its art where that is beside the text:
    /// `art_beside` wide at the card's start.
    fn card_overlay(
        &self,
        shown: &Shown,
        corner: f32,
        art_beside: Option<f32>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if let Some(failed) = &shown.cant_play {
            return Some(cant_play_overlay(&failed.failure, corner).into_any_element());
        }
        if !shown.following_here {
            let station_id = self.page.station_id.clone();
            let on_start = move |cx: &mut App| crate::ymix_live::live_join(&station_id, cx);
            return Some(join_overlay(on_start, (&self.focus, STOP_JOIN), corner, art_beside, cx).into_any_element());
        }
        shown
            .out_of_sync
            .then(|| sync_overlay(&self.live, (&self.focus, STOP_JOIN), corner, art_beside, cx).into_any_element())
    }

    /// Behind the art: the thumbnail dimmed, with the ambience while the station plays here (the JVM
    /// `RadioBackdrop`).
    fn radio_backdrop(
        &self,
        shown: &Shown,
        now: &YmixPlay,
        strength: f32,
        ambience: bool,
        corner: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if ambience && shown.following_here && !shown.out_of_sync {
            let thumbnail = ymix_thumbnail_url(&now.video_id);
            self.ambience.update(cx, |ambience, cx| {
                ambience.set_strength(strength);
                ambience.set_corner(corner);
                ambience.set_thumbnail(thumbnail, cx);
            });
            return self.ambience.clone().into_any_element();
        }
        div()
            .absolute()
            .inset_0()
            .child(
                async_image_of(Some(art_request_sources(&ymix_thumbnail_url(&now.video_id))))
                    .size_full()
                    .rounded(px(corner))
                    .object_fit(ObjectFit::Cover),
            )
            .child(div().absolute().inset_0().rounded(px(corner)).bg(black().opacity(0.6)))
            .into_any_element()
    }

    /// The square art of the radio card and column (the JVM `RadioArt`).
    fn radio_art(&self, now: &YmixPlay, side: f32, tones: Tones, cx: &App) -> Div {
        div()
            .relative()
            .size(px(side))
            .flex_shrink_0()
            .rounded(px(RADIO_CORNER))
            .overflow_hidden()
            .bg(tones.video_ground)
            .shadow(art_shadow())
            .child(
                div().absolute().inset_0().child(
                    async_image_of(Some(art_request_sources(&ymix_thumbnail_url(&now.video_id))))
                        .size_full()
                        .rounded(px(RADIO_CORNER))
                        .object_fit(ObjectFit::Cover),
                ),
            )
            .child(ambience_art(&self.ambience.read(cx).anchor(), RADIO_CORNER))
    }

    /// The phone's radio card (the JVM `RadioCard`): the art beside the title, the artist and the station's likes,
    /// the progress and the listener count. `narrow` (a narrow landscape player side) drops the art and the ambience.
    /// `min_height` grows it to fill a landscape player side, its content centred.
    #[allow(clippy::too_many_arguments)]
    fn radio_card(
        &self,
        shown: &Shown,
        art: f32,
        narrow: bool,
        min_height: f32,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> Div {
        let card = div()
            .relative()
            .w_full()
            .min_h(px(min_height))
            .flex()
            .flex_col()
            .justify_center()
            .rounded(px(RADIO_CORNER))
            .overflow_hidden()
            .bg(tones.video_ground);
        let Some(now) = shown.now.clone().filter(|_| shown.loaded) else {
            let status = self.radio_status(shown, tones, cx);
            return card.child(div().w_full().min_h(px(art)).flex().items_center().justify_center().child(status));
        };
        let space = px(16.);
        let listening = shown.listeners.map(|listeners| listening_line(listeners, tones, cx));
        card.child(self.radio_backdrop(shown, &now, PHONE_STRENGTH, !narrow, RADIO_CORNER, cx))
            .child(
                h_flex()
                    .relative()
                    .p(space)
                    .gap(space)
                    .items_center()
                    .when(!narrow, |row| row.child(self.radio_art(&now, art, tones, cx)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .child(radio_title(&now, shown.likes, (20., 14., 12.), false))
                            .child(div().pt_2().child(radio_progress(&now, shown.server_now, tones)))
                            .children(listening),
                    ),
            )
            .children(self.card_overlay(shown, RADIO_CORNER, (!narrow).then_some(art), cx))
    }

    /// The player column (the JVM `RadioColumn`): the listener count in its corner, the radio art centred and the
    /// title under it.
    fn radio_column(&self, shown: &Shown, art: f32, tones: Tones, cx: &mut Context<Self>) -> Div {
        let column = div().relative().size_full().rounded(px(PANEL_CORNER)).overflow_hidden().bg(tones.video_ground);
        let Some(now) = shown.now.clone().filter(|_| shown.loaded) else {
            let status = self.radio_status(shown, tones, cx);
            return column.flex().items_center().justify_center().child(status);
        };
        let (area_width, area_height) = self.art_box.get();
        let side = if area_width > 0. { art.min(area_width).min(area_height * 0.5) } else { art };
        let (measured, view) = (self.art_box.clone(), cx.entity().downgrade());
        let art_area = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(self.radio_art(&now, side, tones, cx))
                    .child(radio_title(
                        &now,
                        shown.likes,
                        (if art == RADIO_ART_LARGE { 26. } else { 24. }, 15., 13.),
                        true,
                    ))
                    .child(div().w(px(side)).child(radio_progress(&now, shown.server_now, tones))),
            )
            .child(
                canvas(
                    move |bounds, window, _| {
                        let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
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
                .inset_0(),
            );
        let listening = shown
            .listeners
            .map(|listeners| listening_badge(listeners, tones, cx).absolute().top(px(16.)).left(px(16.)));
        column
            .child(self.radio_backdrop(shown, &now, 1., true, PANEL_CORNER, cx))
            .child(v_flex().relative().size_full().p_4().child(art_area))
            .children(listening)
            .children(self.card_overlay(shown, PANEL_CORNER, None, cx))
    }

    /// The player's place: `content` over the creator's strip (the JVM `PlayerSide`).
    fn player_side(&self, shown: &Shown, content: impl IntoElement, tones: Tones, cx: &App) -> Div {
        v_flex()
            .size_full()
            .gap_4()
            .child(div().relative().flex_1().min_h_0().w_full().child(content))
            .children(self.host_strip(shown, true, tones, cx))
    }

    /// Up next (the JVM `UpNextList`): the station's playlist from the song on for everyone on ([`live_first`]),
    /// without start times, opening on the song playing and following it; to the station's host,
    /// [`StationHost::up_next_list`].
    fn up_next_list(&self, shown: &Shown, thumb_width: f32, tones: Tones, window: &Window, cx: &App) -> Div {
        let marks = UpNextMarks {
            playing: self.playing_here.as_deref(),
            live: shown.now.as_ref().map(|now| now.video_id.as_str()),
            next: shown.state.next.as_ref().filter(|_| self.live_here(&shown.state)).map(|next| next.video_id.as_str()),
            cant_play: shown.cant_play.is_some(),
        };
        if shown.hosting {
            let on_air = shown.station.as_ref().is_some_and(|station| station.on_air);
            let on_pick = self.on_pick();
            return StationHost::up_next_list(&self.host, marks, on_air, on_pick, thumb_width, tones, window, cx);
        }
        let playlist = shown.state.playlist.as_ref().filter(|_| self.live_here(&shown.state));
        let Some(playlist) = playlist.map(|playlist| &playlist.items).filter(|_| shown.loaded) else {
            return status_box(shown.connection, tones);
        };
        let tracks = live_first(playlist, marks.live, marks.next, |track| track.video_id.as_str());
        let starts_live = tracks.first().is_some_and(|track| Some(track.video_id.as_str()) == marks.live);
        let playing = marks.playing.or(marks.live);
        let playing = tracks.iter().position(|track| Some(track.video_id.as_str()) == playing);
        let on_pick = self.on_pick();
        let stops = self.up_next_focus.list_stops(0..tracks.len(), window, cx);
        let list = self.up_next_rows.render(tracks.len(), 0., stops.kept(), window, |index| {
            let track = tracks[index];
            let pick = on_pick.clone();
            let picked = track.clone();
            let row = UpNextRow::new(track, Rc::new(move |_, cx| pick(&picked, cx)));
            let item = up_next_item(("ymix-up-next", index), row, marks, thumb_width, tones, cx);
            v_flex()
                .w_full()
                .children(station_row_heading(index, starts_live, cx))
                .child(self.up_next_focus.item(index, list_item(item, index), cx))
                .into_any_element()
        });
        div().flex_1().min_h_0().w_full().child(
            stops
                .wrap(
                    div()
                        .id("ymix-station-up-next")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.up_next_scroll)
                        .py_1(),
                    Some(t(Str::YmixTabUpNext).into()),
                    cx,
                )
                .child(list)
                .child(self.up_next_follow.tracker(
                    &self.up_next_rows,
                    &self.up_next_scroll,
                    playing,
                    marks.playing.or(marks.live),
                )),
        )
    }

    /// A song of Up next tapped (the JVM `onPick`): it plays for this listener alone, out of sync; the live one in
    /// sync.
    fn on_pick(&self) -> OnTrackPick {
        let (source, station_id) = (self.source.clone(), self.page.station_id.clone());
        Rc::new(move |track, cx| {
            let state = source.state();
            let is_live =
                state.playing_at(source.shown().server_now()).is_some_and(|now| now.video_id == track.video_id);
            let in_sync =
                crate::ymix_live::live_following(cx) && source.played_here() && !crate::ymix_live::live_out_of_sync(cx);
            if !is_live {
                crate::ymix_live::live_pick(&station_id, track, cx);
            } else if !in_sync {
                crate::ymix_live::live_join(&station_id, cx);
            }
        })
    }

    /// Up next's list as its own view, the whole area (`fill`) or the rest of a column.
    fn up_next_panel(&self, fill: bool, window: &Window) -> AnyElement {
        cached_view(self.up_next_view.clone(), list_box(fill), window)
    }

    /// The station's chat, kept at the newest line, as its own view once the room loaded.
    fn chat_list(&self, shown: &Shown, fill: bool, tones: Tones, window: &Window) -> AnyElement {
        self.chat.mark_drawn();
        if !shown.loaded {
            return status_box(shown.connection, tones).when(fill, |status| status.size_full()).into_any_element();
        }
        cached_view(self.chat_view.clone(), list_box(fill), window)
    }

    /// The chat and its footer under it once the room loaded (the JVM `ChatPanel`).
    fn chat_panel(&self, shown: &Shown, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(self.chat_list(shown, false, tones, window))
            .children(shown.loaded.then(|| self.chat.footer(shown.me.as_ref(), window, cx)))
    }

    /// The open tab's panel (the JVM `TabPanel`).
    fn tab_panel(&self, shown: &Shown, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.chat_tab {
            self.chat_panel(shown, tones, window, cx).into_any_element()
        } else {
            self.up_next_panel(false, window)
        }
    }

    /// Up next | Chat (the JVM `StationTabs`).
    fn tabs(&self, compact: bool, tones: Tones, cx: &mut Context<Self>) -> Stateful<Div> {
        tabs::<Self>(
            self.chat_tab,
            (Str::YmixTabUpNext, Str::YmixTabChat),
            compact,
            (&self.focus, STOP_TAB_UP_NEXT, STOP_TAB_CHAT),
            tones,
            Self::select_tab,
            cx,
        )
    }

    /// Phone portrait (F-phone-portrait*.dc.html; the JVM `PortraitStation`): the radio card, the creator's strip
    /// under it, over the pinned Up next | Chat tabs and the tab's list. The card is a collapsing header: every wheel
    /// or trackpad scroll, in either direction, moves it first and the list takes the rest; the app's own scrolls (the
    /// chat opening on its newest line) leave it alone. Each tab keeps its own scroll position.
    fn render_portrait(
        &mut self,
        shown: &Shown,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let radio_height = self.radio_height.get();
        if let Some(spring) = &self.collapse_spring {
            let now = Instant::now();
            self.collapse = spring.value(now);
            if spring.settled(now) {
                self.collapse_spring = None;
            } else {
                window.request_animation_frame();
            }
        }
        self.collapse = self.collapse.clamp(0., radio_height);
        if std::mem::take(&mut self.check_short_chat) {
            let view = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                view.update(cx, |view, cx| view.collapse_if_short(cx)).ok();
            });
        }
        let pinned = radio_height > 0. && self.collapse >= radio_height;
        let (measured, view) = (self.radio_height.clone(), cx.entity().downgrade());
        let card = div()
            .relative()
            .w_full()
            .px_4()
            .pt_2()
            .pb(px(CARD_GAP))
            .child(
                v_flex()
                    .w_full()
                    .gap(px(CARD_GAP))
                    .child(self.radio_card(shown, RADIO_ART_PHONE, false, 0., tones, cx))
                    .children(self.host_strip(shown, false, tones, cx)),
            )
            .child(
                canvas(
                    move |bounds, window, _| {
                        let tall = f32::from(bounds.size.height);
                        if (measured.replace(tall) - tall).abs() > 0.5 {
                            let view = view.clone();
                            window.on_next_frame(move |_, cx| {
                                view.update(cx, |_, cx| cx.notify()).ok();
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        let collapsing = div()
            .w_full()
            .overflow_hidden()
            .when(radio_height > 0., |frame| frame.h(px(radio_height - self.collapse)))
            .child(div().relative().top(px(-self.collapse)).w_full().child(card));
        let tabs = v_flex()
            .w_full()
            .bg(tones.surface)
            .pb_1()
            .when(pinned, |header| header.border_b_1().border_color(tones.divider))
            .child(div().w_full().px_4().pt_1().child(self.tabs(false, tones, cx)));
        let list =
            if self.chat_tab { self.chat_list(shown, true, tones, window) } else { self.up_next_panel(true, window) };
        let list_bounds = self.portrait_list_bounds.clone();
        let list_area = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(list)
            .when(pinned, |area| area.child(crate::shell::elevation_shadow(false)))
            .child(canvas(move |bounds, _, _| list_bounds.set(bounds), |_, _, _, _| {}).absolute().inset_0());
        let footer = (self.chat_tab && shown.loaded).then(|| self.chat.footer(shown.me.as_ref(), window, cx));
        let (view, list_bounds) = (cx.entity().downgrade(), self.portrait_list_bounds.clone());
        let collapse_first = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let (view, list_bounds) = (view.clone(), list_bounds.clone());
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || !bounds.contains(&event.position) {
                        return;
                    }
                    let delta = f32::from(event.delta.pixel_delta(window.line_height()).y);
                    if delta == 0. {
                        return;
                    }
                    let over_list = list_bounds.get().contains(&event.position);
                    view.update(cx, |view, cx| view.scroll_portrait(delta, over_list, cx)).ok();
                    cx.stop_propagation();
                });
            },
        )
        .absolute()
        .inset_0();
        v_flex()
            .size_full()
            .bg(tones.surface)
            .child(
                v_flex()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(collapsing)
                    .child(tabs)
                    .child(list_area)
                    .child(collapse_first),
            )
            .children(footer)
            .into_any_element()
    }

    /// A wheel or trackpad scroll of `delta` over phone portrait's card and list: the card collapses or comes back
    /// first, the list under the pointer (`over_list`) takes the rest.
    fn scroll_portrait(&mut self, delta: f32, over_list: bool, cx: &mut Context<Self>) {
        self.collapse_spring = None;
        let max = self.radio_height.get();
        let held = self.collapse.min(max);
        let next = (held - delta).clamp(0., max);
        self.collapse = next;
        let rest = delta - (held - next);
        if over_list && rest != 0. {
            let scroll = if self.chat_tab {
                self.chat.scroll().clone()
            } else if self.hosting(&self.source.state()) {
                self.host.read(cx).scroll().clone()
            } else {
                self.up_next_scroll.clone()
            };
            let offset = scroll.offset();
            let lowest = -scroll.max_offset().y;
            scroll.set_offset(point(offset.x, (offset.y + px(rest)).clamp(lowest, px(0.))));
        }
        cx.notify();
    }

    /// Phone portrait's chat just opened: with less than `PORTRAIT_CHAT_MIN_SHOWN` of chat under it, the card
    /// collapses.
    fn collapse_if_short(&mut self, cx: &mut Context<Self>) {
        if !self.chat_tab || f32::from(self.chat.scroll().bounds().size.height) >= PORTRAIT_CHAT_MIN_SHOWN {
            return;
        }
        let target = self.radio_height.get();
        if crate::reorder::reduce_motion(cx) {
            self.collapse = target;
        } else {
            let now = Instant::now();
            let mut spring = Spring::at_rest(self.collapse, now);
            spring.retarget(target, now);
            self.collapse_spring = Some(spring);
        }
        cx.notify();
    }

    /// A short wide window, a phone in landscape at any width (F-phone-landscape.dc.html; the JVM
    /// `LandscapeStation`): the player on the left (`LANDSCAPE_PLAYER_SHARE` of the width), the player column from
    /// `LANDSCAPE_COLUMN_FROM` of height, else the phone's radio card with its art scaled to fit; Up next | Chat and
    /// the tab's list on the right.
    fn render_landscape(
        &mut self,
        shown: &Shown,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (width, height) = self.size.get();
        let player_width = width * LANDSCAPE_PLAYER_SHARE;
        let art = ((player_width - 64.) * 0.4).clamp(RADIO_ART_LANDSCAPE_MIN, RADIO_ART_PHONE);
        let content = if height >= LANDSCAPE_COLUMN_FROM {
            self.radio_column(shown, RADIO_ART, tones, cx).into_any_element()
        } else {
            let side = self.landscape_height.get();
            let card = self.radio_card(shown, art, player_width < LANDSCAPE_ART_FROM, side, tones, cx);
            let measured = self.landscape_height.clone();
            div()
                .relative()
                .size_full()
                .child(div().id("ymix-station-landscape-card").size_full().overflow_y_scroll().child(card))
                .child(
                    canvas(move |bounds, _, _| measured.set(f32::from(bounds.size.height)), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .into_any_element()
        };
        let left = div()
            .w(px(player_width))
            .flex_shrink_0()
            .h_full()
            .pl_4()
            .pt_1()
            .pb_2()
            .child(self.player_side(shown, content, tones, cx));
        let right = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .pl_4()
            .pr_2()
            .child(div().w_full().py_1().child(self.tabs(true, tones, cx)))
            .child(self.tab_panel(shown, tones, window, cx));
        h_flex().size_full().bg(tones.surface).child(left).child(right).into_any_element()
    }

    /// From `PLAYER_TABS_FROM` (F-tablet-landscape*.dc.html, F-desktop.dc.html; the JVM `ColumnsStation`): the player
    /// column (the radio art centred over its title) beside Up next | Chat tabs, or from `THREE_COLUMNS_FROM`
    /// beside Up next and Chat, weighted 1 : 1.3 : 1.4.
    fn render_columns(
        &mut self,
        shown: &Shown,
        three: bool,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let art =
            if f32::from(window.viewport_size().width) >= RADIO_ART_LARGE_FROM { RADIO_ART_LARGE } else { RADIO_ART };
        let row = h_flex().size_full().bg(tones.surface_dim).p(px(MARGIN_EXPANDED)).gap(px(MARGIN_EXPANDED));
        let column = self.radio_column(shown, art, tones, cx);
        let player = self.player_side(shown, column, tones, cx);
        if three {
            let up_next = self.up_next_panel(false, window);
            let chat = self.chat_panel(shown, tones, window, cx);
            row.child(weighted(1.).h_full().child(player))
                .child(weighted(1.3).h_full().child(station_panel(
                    "ymix-station-up-next-heading",
                    Some(t(Str::YmixTabUpNext)),
                    up_next,
                    tones,
                )))
                .child(weighted(1.4).h_full().child(station_panel(
                    "ymix-station-chat-heading",
                    Some(t(Str::YmixTabChat)),
                    chat,
                    tones,
                )))
                .into_any_element()
        } else {
            let width = self.size.get().0;
            let player_width = PLAYER_COLUMN_WIDTH.min((width - MARGIN_EXPANDED * 3.) * PLAYER_COLUMN_SHARE);
            let tabs = div().w_full().max_w(px(PANEL_TABS_WIDTH)).child(self.tabs(false, tones, cx));
            let content = v_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(div().w_full().px_4().pt_4().pb_1().child(tabs))
                .child(self.tab_panel(shown, tones, window, cx));
            row.child(div().w(px(player_width)).flex_shrink_0().h_full().child(player))
                .child(weighted(1.).h_full().child(station_panel("ymix-station-tabs-panel", None, content, tones)))
                .into_any_element()
        }
    }
}

/// Compose's `shadow(ART_SHADOW)`: Skia's ambient and spot shadows at Material's alphas. A box shadow is not clipped
/// to the card's rounded corners, so a heavier one shows in them.
fn art_shadow() -> Vec<BoxShadow> {
    let shadow = |alpha: f32, drop: f32| BoxShadow {
        color: black().opacity(alpha),
        offset: point(px(0.), px(drop)),
        blur_radius: px(ART_SHADOW),
        spread_radius: px(0.),
        inset: false,
    };
    vec![shadow(0.039, 0.), shadow(0.19, ART_SHADOW / 2.)]
}

/// A panel beside the player column, its `title` heading it (the JVM `Panel`).
fn station_panel(id: &'static str, title: Option<&'static str>, content: impl IntoElement, tones: Tones) -> Div {
    v_flex()
        .h_full()
        .rounded(px(PANEL_CORNER))
        .overflow_hidden()
        .bg(tones.surface)
        .border_1()
        .border_color(tones.divider)
        .children(title.map(|title| {
            div()
                .px_4()
                .pt_4()
                .pb_1()
                .child(heading(id, 2, title).text_size(px(17.)).font_bold().text_color(tones.ink_strong))
        }))
        .child(content)
}

/// The play the player can't play here, over a picture with its `corner`, and why (`failure`); the next one's `now`
/// brings the station back (the JVM `CantPlayOverlay`).
pub(crate) fn cant_play_overlay(failure: &PlaybackFailure, corner: f32) -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded(px(corner))
        .bg(black().opacity(CANT_PLAY_DIM))
        .flex()
        .items_center()
        .justify_center()
        .child(
            v_flex()
                .max_w_full()
                .p_4()
                .gap_1()
                .items_center()
                .text_center()
                .child(
                    Icon::new(MaterialIcon::BlockOutlined).size(px(STATE_ICON - 4.)).text_color(cant_play_on_picture()),
                )
                .child(
                    announced("ymix-station-cant-play", t(Str::YmixCantPlayTitle))
                        .pt_1()
                        .text_size(px(17.))
                        .font_bold()
                        .text_color(white()),
                )
                .child(
                    label("ymix-station-cant-play-why", failure.text())
                        .line_clamp(2)
                        .text_ellipsis()
                        .text_size(px(13.))
                        .text_color(white().opacity(0.72)),
                ),
        )
}

/// Title, artist and the station's likes over the station's picture (the JVM `RadioTitle`).
fn radio_title(now: &YmixPlay, likes: Option<i32>, sizes: (f32, f32, f32), center: bool) -> Div {
    let (title_size, artist_size, likes_size) = sizes;
    let column = v_flex().min_w_0();
    let column = if center { column.items_center().text_center() } else { column };
    column
        .child(
            heading("ymix-station-play", 2, now.title.clone())
                .line_clamp(2)
                .text_ellipsis()
                .text_size(px(title_size))
                .font_extrabold()
                .text_color(white()),
        )
        .when(!now.channel.is_empty() || likes.is_some(), |column| {
            let liked = likes.map(|likes| tf(Str::YmixStationLikes, &[&compact_count(likes)]));
            let line = h_flex().pt_1().w_full().min_w_0().items_baseline();
            let line = if center { line.justify_center() } else { line };
            // The likes stay whole; the channel gives way with an ellipsis.
            column.child(
                line.when(!now.channel.is_empty(), |line| {
                    line.child(
                        label("ymix-station-channel", now.channel.clone())
                            .min_w_0()
                            .flex_shrink(1.)
                            .truncate()
                            .text_size(px(artist_size))
                            .text_color(white().opacity(0.78)),
                    )
                })
                .children(liked.map(|liked| {
                    let text = if now.channel.is_empty() { liked } else { format!(" · {liked}") };
                    label("ymix-station-likes", text)
                        .flex_none()
                        .whitespace_nowrap()
                        .text_size(px(likes_size))
                        .text_color(white().opacity(0.6))
                })),
            )
        })
}

/// The play's progress over the station's picture, elapsed and length under it (the JVM `RadioProgress`).
fn radio_progress(now: &YmixPlay, server_now: i64, tones: Tones) -> Div {
    let elapsed = (server_now - now.starts_at).clamp(0, now.playable_ms());
    v_flex()
        .w_full()
        .layout_direction(LayoutDirection::Ltr)
        .child(
            div()
                .w_full()
                .h(px(RADIO_PROGRESS_HEIGHT))
                .rounded_full()
                .bg(white().opacity(0.15))
                .child(div().h_full().rounded_full().w(relative(played_fraction(now, server_now))).bg(tones.accent)),
        )
        .child(
            h_flex()
                .w_full()
                .pt_1()
                .text_size(px(12.))
                .text_color(white().opacity(0.6))
                .font_features(tabular())
                .child(div().flex_1().child(clock(elapsed)))
                .child(clock(now.playable_ms())),
        )
}

/// "• 1,204 listening" as a line of the phone's radio card, under the progress (the JVM `ListeningLine`).
fn listening_line(listeners: i32, tones: Tones, cx: &App) -> Div {
    h_flex().gap_1().items_center().child(live_dot(tones.accent_on_picture)).child(
        chip_text(tf(Str::YmixListening, &[&format_count(listeners)]), 12., cx)
            .font_medium()
            .text_color(white().opacity(0.78)),
    )
}

/// Off air with nothing left playing: the station and that it is off air, then its host's `actions` (the JVM
/// `OffAirStation`).
fn off_air_station(station: Option<&YmixStation>, actions: Option<Div>, tones: Tones) -> Div {
    v_flex()
        .size_full()
        .p_6()
        .gap_2()
        .items_center()
        .justify_center()
        .text_center()
        .child(Icon::new(MaterialIcon::SensorsOffOutlined).size(px(STATE_ICON)).text_color(tones.ink_faint))
        .children(station.map(|station| {
            heading("ymix-station-off-air-title", 2, station.title.clone())
                .line_clamp(2)
                .text_ellipsis()
                .text_size(px(20.))
                .font_extrabold()
                .text_color(tones.ink_strong)
        }))
        .child(
            announced("ymix-station-off-air", t(Str::YmixOffAir))
                .text_size(px(15.))
                .font_bold()
                .text_color(tones.ink_muted),
        )
        .child(label("ymix-station-off-air-body", t(Str::YmixOffAirBody)).text_size(px(14.)).text_color(tones.ink_soft))
        .children(actions)
}

impl Render for StationView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.chat.ensure_input(window, cx);
        self.sync_host(cx);
        let tones = Tones::of(cx);
        let shown = self.shown(cx);
        let layout = station_layout(self.size.get().0, window);
        self.layout.set(layout);
        self.chat.begin_frame();
        let content: AnyElement = if self.missing(&shown) {
            list_message("ymix-station-missing", t(Str::YmixErrorUnknownStation).to_owned(), None, tones)
                .into_any_element()
        } else if Self::off_air(&shown) {
            let actions =
                shown.hosting.then(|| StationHost::off_air_actions(&self.host, shown.station.as_ref(), tones, cx));
            off_air_station(shown.station.as_ref(), actions, tones).into_any_element()
        } else {
            match layout {
                StationLayout::Portrait => self.render_portrait(&shown, tones, window, cx),
                StationLayout::Landscape => self.render_landscape(&shown, tones, window, cx),
                StationLayout::PlayerTabs => self.render_columns(&shown, false, tones, window, cx),
                StationLayout::ThreeColumns => self.render_columns(&shown, true, tones, window, cx),
            }
        };
        self.tell_wanted_view();
        self.chat.end_frame();
        let bar = self.render_bar(&shown, tones, cx);
        let measured = self.size.clone();
        let view = cx.entity().downgrade();
        v_flex()
            .size_full()
            .bg(tones.surface)
            .line_height(relative(NATURAL_LINE))
            .child(bar)
            .children(self.reconnecting.bar(tones))
            .child(
                div().relative().flex_1().min_h_0().w_full().child(content).child(
                    canvas(
                        move |bounds, window, _| {
                            let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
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
                ),
            )
    }
}
