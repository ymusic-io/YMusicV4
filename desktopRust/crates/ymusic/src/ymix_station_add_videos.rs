//! Add videos (ST-add*.dc.html; the JVM `YmixStationAddVideos`) for a station being edited: YouTube search, the
//! signed-in YouTube account's playlists, or a pasted link. A tap adds a video to the end of the draft or takes it
//! out again; a row without a length asks YouTube for it. A page on a phone, a dialog on tablets.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use futures::future::BoxFuture;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Icon, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_common::log::Logger;
use ym_engine::EngineError;
use ym_engine::yt::{YtFeedItem, YtFeedPage, YtLinkTarget, YtSection};
use ym_i18n::{Plural, Str, plural, t, tf};
use ym_image_loader::async_image::async_image_of;
use ym_ymix::YmixVideoClaim;

use crate::a11y::FocusList;
use crate::account::AccountController;
use crate::action_icon::{action_icon, auto_mirrored};
use crate::assets::MaterialIcon;
use crate::elevated_dialog::{button_bar, chrome, title_bar_with};
use crate::feed::{capture_unless_environmental, error_text};
use crate::graph::{AppGraph, on_core};
use crate::lazy_rows::LazyRows;
use crate::spinner::Spinner;
use crate::ymix_station_creator_parts::{
    ADD_DIALOG_HEIGHT, ADD_DIALOG_WIDTH, ADD_THUMB_WIDTH, COMPACT_PRIMARY_HEIGHT, LINE_ICON, OnPress, ROUND_BUTTON,
    ROUND_ICON, TAB_CORNER, TAB_HEIGHT, accent_pill, creator_search_field, hint, length_label, on_view, outlined_pill,
    pressable,
};
use crate::ymix_station_editor::{MAX_VIDEOS, StationEditor};
use crate::ymix_station_parts::{
    SMALL_THUMB_CORNER, list_message, list_spinner, retry_text_button, tabular, wide_video_thumb,
};
use crate::ymix_view::{NATURAL_LINE, Tones, format_count};
use crate::youtube_thumbnails::art_request_sources;

const SEARCH_DELAY: Duration = Duration::from_millis(400);
const MIN_QUERY: usize = 2;
/// The signed-in YouTube account's playlists, the app's own feed link like its library's fixed rows.
const OWN_PLAYLISTS: &str = "/feed/playlists";
const KIND_VIDEO: &str = "video";
const KIND_PLAYLIST: &str = "playlist";
const LIVE_BADGE_RED: u32 = 0xE53935;
const DISABLED_ALPHA: f32 = 0.4;
/// The list asks for its next page this many rows before its end.
const LOAD_AHEAD: usize = 6;
const ROW_ESTIMATE: f32 = 54.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AddTab {
    Search,
    Playlists,
    Link,
}

impl AddTab {
    const ALL: [AddTab; 3] = [AddTab::Search, AddTab::Playlists, AddTab::Link];

    fn label(self) -> Str {
        match self {
            AddTab::Search => Str::YmixAddVideosSearch,
            AddTab::Playlists => Str::YmixAddVideosPlaylists,
            AddTab::Link => Str::YmixAddVideosLink,
        }
    }
}

type Fetch = Rc<dyn Fn(Option<String>) -> BoxFuture<'static, Result<YtFeedPage, EngineError>>>;

/// A YouTube feed read a page at a time, its `kind` items only, once each (the JVM `FeedPages`).
pub(crate) struct FeedPages {
    log: Logger,
    what: &'static str,
    kind: &'static str,
    items: Option<Vec<YtFeedItem>>,
    failure: Option<String>,
    loading_more: bool,
    started: bool,
    loading_all: bool,
    next: Option<String>,
    fetch: Option<Fetch>,
    job: Option<Task<()>>,
    /// `job` is on its way.
    running: bool,
}

impl FeedPages {
    fn new(log: Logger, what: &'static str, kind: &'static str) -> Self {
        Self {
            log,
            what,
            kind,
            items: None,
            failure: None,
            loading_more: false,
            started: false,
            loading_all: false,
            next: None,
            fetch: None,
            job: None,
            running: false,
        }
    }

    fn start(&mut self, delay: Duration, fetch: Fetch, cx: &mut Context<Self>) {
        self.fetch = Some(fetch);
        self.items = None;
        self.next = None;
        self.failure = None;
        self.loading_more = false;
        self.loading_all = false;
        self.started = true;
        self.load(None, delay, cx);
    }

    fn more(&self) -> bool {
        self.next.is_some()
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.next.clone() else { return };
        if self.running || self.failure.is_some() {
            return;
        }
        self.loading_more = true;
        self.load(Some(token), Duration::ZERO, cx);
    }

    /// Reads the pages left until the rows are `enough` or none is left, then hands `done` all rows; a failed page
    /// stops it and shows like any other.
    fn load_all(
        &mut self,
        enough: impl Fn(&[YtFeedItem], &App) -> bool + 'static,
        done: impl FnOnce(Vec<YtFeedItem>, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading_all || self.items.is_none() || self.fetch.is_none() {
            return;
        }
        self.loading_all = true;
        self.loading_more = false;
        self.running = true;
        self.job = Some(cx.spawn_in(window, async move |pages, cx| {
            let mut read = true;
            while let Ok(Some(token)) = pages.read_with(cx, |pages, cx| {
                if enough(pages.items.as_deref().unwrap_or_default(), cx) { None } else { pages.next.clone() }
            }) {
                read = Self::read_page(&pages, Some(token), cx).await;
                if !read {
                    break;
                }
            }
            let items = pages.update(cx, |pages, cx| {
                pages.loading_all = false;
                pages.running = false;
                cx.notify();
                pages.items.clone().unwrap_or_default()
            });
            if read && let Ok(items) = items {
                cx.update(|window, cx| done(items, window, cx)).ok();
            }
        }));
        cx.notify();
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        let Some(read) = self.fetch.clone() else { return };
        if self.items.is_none() {
            self.start(Duration::ZERO, read, cx);
        } else {
            self.failure = None;
            self.load_more(cx);
        }
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.job = None;
        self.running = false;
        self.loading_more = false;
        self.loading_all = false;
        self.fetch = None;
        self.items = None;
        self.next = None;
        self.failure = None;
        self.started = false;
        cx.notify();
    }

    fn load(&mut self, continuation: Option<String>, delay: Duration, cx: &mut Context<Self>) {
        if self.fetch.is_none() {
            return;
        }
        self.running = true;
        self.job = Some(cx.spawn(async move |pages, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            Self::read_page(&pages, continuation, cx).await;
            pages
                .update(cx, |pages, cx| {
                    pages.running = false;
                    pages.loading_more = false;
                    cx.notify();
                })
                .ok();
        }));
        cx.notify();
    }

    /// Reads one page onto `items`; false when it failed or the pages are gone.
    async fn read_page(pages: &WeakEntity<Self>, continuation: Option<String>, cx: &mut AsyncApp) -> bool {
        let Ok(Some((read, log, what, kind))) = pages.update(cx, |pages, cx| {
            let read = pages.fetch.clone()?;
            pages.failure = None;
            cx.notify();
            Some((on_core(cx, read(continuation)), pages.log.clone(), pages.what, pages.kind))
        }) else {
            return false;
        };
        let Some(result) = read.await else { return false };
        pages
            .update(cx, |pages, cx| {
                let read = match result {
                    Ok(page) => {
                        let held = pages.items.get_or_insert_with(Vec::new);
                        let mut ids: HashSet<String> = held.iter().map(|item| item.id.clone()).collect();
                        held.extend(
                            page.sections
                                .into_iter()
                                .flat_map(|section| section.items)
                                .filter(|item| item.kind == kind && ids.insert(item.id.clone())),
                        );
                        pages.next = page.continuation;
                        true
                    }
                    Err(error) => {
                        capture_unless_environmental(&log, &error, &format!("ymix: {what} failed"));
                        pages.failure = Some(error_text(&error));
                        false
                    }
                };
                cx.notify();
                read
            })
            .unwrap_or(false)
    }
}

/// Add videos for `editor` (the JVM `AddVideosState`): the tab, what each tab found, and the videos whose length is
/// being asked for before they go in.
pub(crate) struct AddVideosState {
    pub(crate) editor: Entity<StationEditor>,
    log: Logger,
    tab: AddTab,
    query_input: Entity<InputState>,
    /// The search as typed last.
    query: String,
    search: Entity<FeedPages>,
    playlists: Entity<FeedPages>,
    open_playlist: Option<YtFeedItem>,
    playlist: Entity<FeedPages>,
    link_input: Entity<InputState>,
    linked: Entity<FeedPages>,
    link_failure: Option<String>,
    resolving: bool,
    /// Videos whose length is being asked for before they go in.
    looking: HashSet<String>,
    link_job: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl AddVideosState {
    pub(crate) fn new(editor: Entity<StationEditor>, log: Logger, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query_input = cx.new(|cx| InputState::new(window, cx).placeholder(t(Str::SearchYoutube)));
        let link_input = cx.new(|cx| InputState::new(window, cx).placeholder(t(Str::YmixLinkHint)));
        let pages = |what, kind, cx: &mut Context<Self>| cx.new(|_| FeedPages::new(log.clone(), what, kind));
        let search = pages("station video search", KIND_VIDEO, cx);
        let playlists = pages("station playlists", KIND_PLAYLIST, cx);
        let playlist = pages("station playlist videos", KIND_VIDEO, cx);
        let linked = pages("station link", KIND_VIDEO, cx);
        let subscriptions = vec![
            cx.subscribe_in(&query_input, window, |state, input, event: &InputEvent, _, cx| match event {
                InputEvent::Change => {
                    let value = input.read(cx).value().to_string();
                    state.type_query(value, cx);
                }
                InputEvent::PressEnter { .. } => state.search_now(Duration::ZERO, cx),
                _ => {}
            }),
            cx.subscribe_in(&link_input, window, |state, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let _ = input;
                    state.link_failure = None;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => state.resolve_link(window, cx),
                _ => {}
            }),
            cx.observe(&editor, |_, _, cx| cx.notify()),
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.observe(&playlists, |_, _, cx| cx.notify()),
            cx.observe(&playlist, |_, _, cx| cx.notify()),
            cx.observe(&linked, |_, _, cx| cx.notify()),
        ];
        Self {
            editor,
            log,
            tab: AddTab::Search,
            query_input,
            query: String::new(),
            search,
            playlists,
            open_playlist: None,
            playlist,
            link_input,
            linked,
            link_failure: None,
            resolving: false,
            looking: HashSet::new(),
            link_job: None,
            _subscriptions: subscriptions,
        }
    }

    fn set_tab(&mut self, tab: AddTab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    fn type_query(&mut self, value: String, cx: &mut Context<Self>) {
        let changed = value.trim() != self.query.trim();
        self.query = value;
        if changed {
            self.search_now(SEARCH_DELAY, cx);
        }
    }

    fn search_now(&mut self, delay: Duration, cx: &mut Context<Self>) {
        let text = self.query.trim().to_owned();
        if text.chars().count() < MIN_QUERY {
            self.search.update(cx, |search, cx| search.clear(cx));
            return;
        }
        let (engine, log) = (cx.global::<AppGraph>().engine(), self.log.clone());
        let fetch: Fetch = Rc::new(move |continuation| {
            let (engine, log, text) = (engine.clone(), log.clone(), text.clone());
            Box::pin(async move { engine.search(Some(&text), None, continuation.as_deref(), &log).await })
        });
        self.search.update(cx, |search, cx| search.start(delay, fetch, cx));
    }

    fn show_playlists(&mut self, cx: &mut Context<Self>) {
        if self.playlists.read(cx).started {
            return;
        }
        let (engine, log) = (cx.global::<AppGraph>().engine(), self.log.clone());
        let fetch: Fetch = Rc::new(move |continuation| {
            let (engine, log) = (engine.clone(), log.clone());
            Box::pin(async move { engine.channel_detail(OWN_PLAYLISTS, continuation.as_deref(), &log).await })
        });
        self.playlists.update(cx, |playlists, cx| playlists.start(Duration::ZERO, fetch, cx));
    }

    fn playlist_fetch(&self, url: String, cx: &App) -> Fetch {
        let (engine, log) = (cx.global::<AppGraph>().engine(), self.log.clone());
        Rc::new(move |continuation| {
            let (engine, log, url) = (engine.clone(), log.clone(), url.clone());
            Box::pin(async move { engine.playlist_detail(&url, continuation.as_deref(), &log).await })
        })
    }

    fn open(&mut self, item: YtFeedItem, cx: &mut Context<Self>) {
        let Some(url) = item.url.clone() else { return };
        self.open_playlist = Some(item);
        let fetch = self.playlist_fetch(url, cx);
        self.playlist.update(cx, |playlist, cx| playlist.start(Duration::ZERO, fetch, cx));
        cx.notify();
    }

    /// A playlist of the account was open: true when it closed.
    pub(crate) fn close_playlist(&mut self, cx: &mut Context<Self>) -> bool {
        if self.tab != AddTab::Playlists || self.open_playlist.take().is_none() {
            return false;
        }
        self.playlist.update(cx, |playlist, cx| playlist.clear(cx));
        cx.notify();
        true
    }

    fn resolve_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.link_input.read(cx).value().trim().to_owned();
        if url.is_empty() {
            return;
        }
        self.linked.update(cx, |linked, cx| linked.clear(cx));
        self.link_failure = None;
        self.resolving = true;
        let (engine, log) = (cx.global::<AppGraph>().engine(), self.log.clone());
        let resolve_log = log.clone();
        let resolve = on_core(cx, async move { engine.resolve_link(&url, &resolve_log).await });
        self.link_job = Some(cx.spawn_in(window, async move |state, cx| {
            let Some(result) = resolve.await else { return };
            state
                .update(cx, |state, cx| {
                    match result {
                        Err(error) => {
                            log.warn("resolve link failed", Some(&error));
                            state.link_failure = Some(error_text(&error));
                        }
                        Ok(Some(YtLinkTarget::Video { item, playlist_url: Some(list_url), .. })) => {
                            let _ = item;
                            let fetch = state.playlist_fetch(list_url, cx);
                            state.linked.update(cx, |linked, cx| linked.start(Duration::ZERO, fetch, cx));
                        }
                        Ok(Some(YtLinkTarget::Video { item, playlist_url: None, .. })) => {
                            let fetch: Fetch = Rc::new(move |_| {
                                let page = YtFeedPage {
                                    sections: vec![YtSection { items: vec![(*item).clone()], ..Default::default() }],
                                    ..Default::default()
                                };
                                Box::pin(async move { Ok(page) })
                            });
                            state.linked.update(cx, |linked, cx| linked.start(Duration::ZERO, fetch, cx));
                        }
                        Ok(Some(YtLinkTarget::Playlist(url))) => {
                            let fetch = state.playlist_fetch(url, cx);
                            state.linked.update(cx, |linked, cx| linked.start(Duration::ZERO, fetch, cx));
                        }
                        Ok(_) => state.link_failure = Some(t(Str::YmixLinkUnknown).to_owned()),
                    }
                    state.resolving = false;
                    cx.notify();
                })
                .ok();
        }));
        cx.notify();
    }

    fn added(&self, video_id: &str, cx: &App) -> bool {
        self.editor.read(cx).videos().iter().any(|video| video.video_id() == video_id)
    }

    fn toggle(&mut self, item: &YtFeedItem, window: &mut Window, cx: &mut Context<Self>) {
        if item.live || self.looking.contains(&item.id) {
            return;
        }
        if self.added(&item.id, cx) {
            self.editor.update(cx, |editor, cx| editor.remove(&item.id, cx));
        } else {
            self.add(vec![item.clone()], window, cx);
        }
    }

    /// Every row of `pages` not in the draft yet, in order, live ones left out, once its pages are read: all of them,
    /// or enough to fill the station and show it is full.
    fn add_all(&mut self, pages: &Entity<FeedPages>, window: &mut Window, cx: &mut Context<Self>) {
        let state = cx.weak_entity();
        let enough = {
            let state = state.clone();
            move |items: &[YtFeedItem], cx: &App| {
                state.upgrade().is_none_or(|state| {
                    let state = state.read(cx);
                    let room = MAX_VIDEOS.saturating_sub(state.editor.read(cx).videos().len());
                    items.iter().filter(|item| state.addable(item, cx)).count() > room
                })
            }
        };
        let done = move |items: Vec<YtFeedItem>, window: &mut Window, cx: &mut App| {
            state
                .update(cx, |state, cx| {
                    let fresh: Vec<YtFeedItem> = items.into_iter().filter(|item| state.addable(item, cx)).collect();
                    state.add(fresh, window, cx);
                })
                .ok();
        };
        pages.update(cx, |pages, cx| pages.load_all(enough, done, window, cx));
    }

    fn addable(&self, item: &YtFeedItem, cx: &App) -> bool {
        !item.live && !self.added(&item.id, cx) && !self.looking.contains(&item.id)
    }

    fn add(&mut self, items: Vec<YtFeedItem>, window: &mut Window, cx: &mut Context<Self>) {
        let known = items.iter().take_while(|item| item.duration_ms.unwrap_or(0) > 0).count();
        let claims = items[..known].iter().map(|item| claim(item, item.duration_ms.unwrap_or(0))).collect();
        let rest: Vec<YtFeedItem> = items.into_iter().skip(known).collect();
        if !put(&self.editor, claims, !rest.is_empty(), window, cx) || rest.is_empty() {
            return;
        }
        self.looking.extend(rest.iter().map(|item| item.id.clone()));
        cx.notify();
        let (editor, log) = (self.editor.clone(), self.log.clone());
        cx.spawn_in(window, async move |state, cx| {
            let ids: Vec<String> = rest.iter().map(|item| item.id.clone()).collect();
            let last = rest.len() - 1;
            for (index, item) in rest.into_iter().enumerate() {
                let more = index < last;
                let length = item.duration_ms.unwrap_or(0);
                if length > 0 {
                    looked(&state, &item.id, cx);
                    let claim = claim(&item, length);
                    if !cx.update(|window, cx| put(&editor, vec![claim], more, window, cx)).unwrap_or(false) {
                        break;
                    }
                    continue;
                }
                let Ok(read) = cx.update(|_, cx| {
                    let (engine, log, id) = (cx.global::<AppGraph>().engine(), log.clone(), item.id.clone());
                    on_core(cx, async move { engine.video_meta(&id, &log).await })
                }) else {
                    break;
                };
                let meta = match read.await {
                    Some(Ok(meta)) => meta,
                    Some(Err(error)) => {
                        capture_unless_environmental(&log, &error, "ymix: station video meta failed");
                        crate::ymix_view::say(cx, error_text(&error));
                        break;
                    }
                    None => break,
                };
                looked(&state, &item.id, cx);
                let went_in = cx.update(|window, cx| {
                    if meta.not_found {
                        window.push_notification(t(Str::YmixErrorNotFound).to_owned(), cx);
                        true
                    } else if meta.live {
                        window.push_notification(t(Str::YmixLiveCantGoIn).to_owned(), cx);
                        true
                    } else {
                        let claim = YmixVideoClaim {
                            video_id: item.id.clone(),
                            title: if meta.title.is_empty() { item.title.clone() } else { meta.title.clone() },
                            channel: if meta.channel.is_empty() {
                                item.channel_title.clone().unwrap_or_default()
                            } else {
                                meta.channel.clone()
                            },
                            duration_ms: meta.duration_ms,
                            live: false,
                        };
                        put(&editor, vec![claim], more, window, cx)
                    }
                });
                if !went_in.unwrap_or(false) {
                    break;
                }
            }
            state
                .update(cx, |state, cx| {
                    for id in &ids {
                        state.looking.remove(id);
                    }
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }
}

fn claim(item: &YtFeedItem, duration_ms: i64) -> YmixVideoClaim {
    YmixVideoClaim {
        video_id: item.id.clone(),
        title: item.title.clone(),
        channel: item.channel_title.clone().unwrap_or_default(),
        duration_ms,
        live: false,
    }
}

/// `video_id`'s length is known: its row stops spinning.
fn looked(state: &WeakEntity<AddVideosState>, video_id: &str, cx: &mut AsyncWindowContext) {
    state
        .update(cx, |state, cx| {
            state.looking.remove(video_id);
            cx.notify();
        })
        .ok();
}

/// Puts `claims` in the draft. False once the station is full with some of them, or `more` rows after them, left
/// out, which it says.
fn put(
    editor: &Entity<StationEditor>,
    claims: Vec<YmixVideoClaim>,
    more: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let (left, held) = editor.update(cx, |editor, cx| (editor.add(claims, cx), editor.videos().len()));
    let full = left > 0 || (more && held >= MAX_VIDEOS);
    if full {
        let max = MAX_VIDEOS as i64;
        window.push_notification(plural(Plural::YmixStationFull, max, &[&max]), cx);
    }
    !full
}

/// Where Add videos shows: a phone's page with its footer, or a tablet's dialog with the summary in its bar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AddMode {
    Page,
    Dialog,
}

const STOP_TABS: usize = 0;
const STOP_FIELD: usize = 3;
const STOP_BACK: usize = 4;
const STOP_ADD_ALL: usize = 5;
const STOP_RETRY: usize = 6;
const STOP_CLOSE: usize = 7;
const STOP_DONE: usize = 8;

/// One list of the tabs: its scroll, lazy rows, row stops, and the last row seen, to ask for the next page near the
/// end.
struct FeedList {
    scroll: ScrollHandle,
    rows: LazyRows,
    focus: FocusList,
    last_visible: Cell<Option<usize>>,
}

impl FeedList {
    fn new(mode: AddMode, cx: &App) -> Self {
        let scroll = ScrollHandle::new();
        let focus = match mode {
            AddMode::Page => FocusList::new(Some(scroll.clone())),
            AddMode::Dialog => FocusList::modal(Some(scroll.clone()), cx),
        };
        Self { rows: LazyRows::new(scroll.clone(), ROW_ESTIMATE), scroll, focus, last_visible: Cell::new(None) }
    }

    /// The list is off screen: results that come next open at their top.
    fn forget(&self) {
        self.last_visible.set(None);
        self.scroll.set_offset(point(px(0.), px(0.)));
    }
}

/// The tabs, then the tab's field and list; on a page, the count and Done under them (the JVM `AddVideosContent`
/// and, in a dialog, `AddVideosDialog`).
pub(crate) struct AddVideosView {
    state: Entity<AddVideosState>,
    mode: AddMode,
    on_done: OnPress,
    focus: FocusList,
    lists: [FeedList; 4],
    _subscriptions: Vec<Subscription>,
}

impl AddVideosView {
    pub(crate) fn new(state: Entity<AddVideosState>, mode: AddMode, on_done: OnPress, cx: &mut Context<Self>) -> Self {
        let account = AccountController::global(cx);
        let subscriptions =
            vec![cx.observe(&state, |_, _, cx| cx.notify()), cx.observe(&account, |_, _, cx| cx.notify())];
        Self {
            state,
            mode,
            on_done,
            focus: if mode == AddMode::Dialog { FocusList::modal(None, cx) } else { FocusList::new(None) },
            lists: std::array::from_fn(|_| FeedList::new(mode, cx)),
            _subscriptions: subscriptions,
        }
    }

    /// Tablets: Add videos as a dialog over the editor; `on_done` runs once it closed.
    pub(crate) fn open_dialog(state: Entity<AddVideosState>, on_done: OnPress, window: &mut Window, cx: &mut App) {
        let done = on_done.clone();
        let close: OnPress = Rc::new(move |window, cx| {
            window.close_dialog(cx);
            done(window, cx);
        });
        let view = cx.new(|cx| Self::new(state, AddMode::Dialog, close, cx));
        window.open_dialog(cx, move |dialog, window, _| {
            let done = on_done.clone();
            chrome(dialog, ADD_DIALOG_WIDTH, window).on_close(move |_, window, cx| done(window, cx)).child(view.clone())
        });
    }

    fn tabs(&self, selected: AddTab, tones: Tones, cx: &mut Context<Self>) -> Stateful<Div> {
        let gap = 4.;
        let tabs = AddTab::ALL.iter().enumerate().map(|(index, &tab)| {
            let chosen = tab == selected;
            let segment = div()
                .id(("ymix-add-tab", index))
                .role(Role::Tab)
                .aria_label(t(tab.label()))
                .aria_selected(chosen)
                .flex_1()
                .min_w_0()
                .h(px(TAB_HEIGHT))
                .rounded(px(TAB_CORNER - gap + 1.))
                .when(chosen, |segment| segment.bg(tones.tab_selected))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .truncate()
                        .text_size(px(14.))
                        .when(chosen, |text| text.font_semibold())
                        .when(!chosen, |text| text.font_medium())
                        .text_color(if chosen { tones.ink_strong } else { tones.ink_muted })
                        .child(t(tab.label())),
                );
            let on_press = on_view(cx, move |view: &mut Self, _, cx| {
                view.state.update(cx, |state, cx| state.set_tab(tab, cx));
            });
            div().flex_1().min_w_0().flex().child(pressable(
                self.focus.item(STOP_TABS + index, segment, cx),
                true,
                on_press,
            ))
        });
        h_flex()
            .id("ymix-add-tabs")
            .role(Role::TabList)
            .w_full()
            .rounded(px(TAB_CORNER))
            .bg(tones.field_pill)
            .p(px(gap))
            .gap(px(gap))
            .children(tabs)
    }

    /// `pages`' rows, the next page asked for near the end; `idle` before anything was asked (the JVM `FeedList`).
    #[allow(clippy::too_many_arguments)]
    fn feed_list(
        &self,
        list: usize,
        pages: &Entity<FeedPages>,
        empty: Str,
        idle: Option<Str>,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let feed = pages.read(cx);
        let (started, items, failure, loading_more) =
            (feed.started, feed.items.clone(), feed.failure.clone(), feed.loading_more);
        let retry = |id: &'static str, cx: &mut Context<Self>| {
            let pages = pages.downgrade();
            let button = retry_text_button(id, tones).on_click(move |_, _, cx| {
                pages.update(cx, |pages, cx| pages.retry(cx)).ok();
            });
            self.focus.button(STOP_RETRY, button, cx)
        };
        let lazy = &self.lists[list];
        let items = match (started, items, failure.as_ref()) {
            (false, _, _) => {
                lazy.forget();
                return match idle {
                    Some(idle) => hint("ymix-add-idle", t(idle).to_owned(), tones).into_any_element(),
                    None => div().into_any_element(),
                };
            }
            (true, None, Some(failure)) => {
                lazy.forget();
                return list_message("ymix-add-failure", failure.clone(), Some(retry("ymix-add-retry", cx)), tones)
                    .into_any_element();
            }
            (true, None, None) => {
                lazy.forget();
                return div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(list_spinner(tones))
                    .into_any_element();
            }
            (true, Some(items), _) if items.is_empty() => {
                lazy.forget();
                return hint("ymix-add-empty", t(empty).to_owned(), tones).into_any_element();
            }
            (true, Some(items), _) => items,
        };
        let more = usize::from(failure.is_some()) + usize::from(loading_more);
        let count = items.len() + more;
        if let Some(visible) = lazy.rows.visible_rows(window) {
            let last = visible.end.saturating_sub(1);
            if lazy.last_visible.replace(Some(last)) != Some(last) && last + LOAD_AHEAD >= count {
                let pages = pages.downgrade();
                window.defer(cx, move |_, cx| {
                    pages.update(cx, |pages, cx| pages.load_more(cx)).ok();
                });
            }
        }
        let stops = lazy.focus.list_stops(0..items.len(), window, cx);
        let kept: Vec<usize> = stops.kept();
        let state = self.state.read(cx);
        let added: HashSet<String> =
            state.editor.read(cx).videos().iter().map(|video| video.video_id().to_owned()).collect();
        let looking = state.looking.clone();
        let rows = lazy.rows.render(count, 0., kept, window, |index| match items.get(index) {
            Some(item) if item.kind == KIND_PLAYLIST => {
                self.playlist_row(&lazy.focus, index, item, tones, cx).into_any_element()
            }
            Some(item) => {
                let (added, looking) = (added.contains(&item.id), looking.contains(&item.id));
                self.add_row(&lazy.focus, index, item, added, looking, tones, cx).into_any_element()
            }
            None if index == items.len() && failure.is_some() => {
                let failure = failure.clone().unwrap_or_default();
                list_message("ymix-add-more-failure", failure, Some(retry("ymix-add-more-retry", cx)), tones)
                    .h_auto()
                    .into_any_element()
            }
            None => h_flex().w_full().p_4().justify_center().child(list_spinner(tones)).into_any_element(),
        });
        div()
            .id(("ymix-add-scroll", list))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&lazy.scroll)
            .child(stops.wrap(div().id(("ymix-add-list", list)).role(Role::List).w_full(), None, cx).py_2().child(rows))
            .into_any_element()
    }

    /// A video: its thumbnail (LIVE marked), title and "channel · 4:03", and the round add / added button (the JVM
    /// `AddRow`).
    #[allow(clippy::too_many_arguments)]
    fn add_row(
        &self,
        focus: &FocusList,
        index: usize,
        item: &YtFeedItem,
        added: bool,
        looking: bool,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let live = item.live;
        let line = if live {
            t(Str::YmixLiveCantGoIn).to_owned()
        } else {
            [item.duration.clone(), item.channel_title.clone().filter(|channel| !channel.is_empty())]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ")
        };
        let description =
            if live { t(Str::YmixCdCantAddLive).to_owned() } else { tf(Str::YmixCdAddVideo, &[&item.title]) };
        let thumb = div()
            .relative()
            .flex_shrink_0()
            .child(div().when(live, |thumb| thumb.opacity(DISABLED_ALPHA)).child(wide_video_thumb(
                Some(&item.id),
                ADD_THUMB_WIDTH,
                SMALL_THUMB_CORNER,
                tones,
            )))
            .when(live, |thumb| {
                thumb.child(
                    div()
                        .absolute()
                        .bottom(px(4.))
                        .left(px(4.))
                        .rounded(px(2.))
                        .bg(rgb(LIVE_BADGE_RED))
                        .px_1()
                        .text_size(px(10.))
                        .font_extrabold()
                        .text_color(white())
                        .child(t(Str::BadgeLive)),
                )
            });
        let round = div()
            .flex_shrink_0()
            .size(px(ROUND_BUTTON))
            .rounded_full()
            .bg(if added { tones.accent } else { tones.field_pill })
            .when(live, |round| round.opacity(DISABLED_ALPHA))
            .flex()
            .items_center()
            .justify_center()
            .map(|round| {
                if looking {
                    round.child(div().text_color(tones.accent).child(Spinner::new().small()))
                } else if added {
                    round.child(Icon::new(MaterialIcon::Check).size(px(ROUND_ICON + 2.)).text_color(tones.on_accent))
                } else {
                    round.child(Icon::new(MaterialIcon::Add).size(px(ROUND_ICON + 2.)).text_color(tones.ink_strong))
                }
            });
        let row = crate::a11y::list_item(h_flex().id(("ymix-add-row", index)), index)
            .role(Role::CheckBox)
            .aria_label(format!("{}, {line}, {description}", item.title))
            .aria_toggled(if added { Toggled::True } else { Toggled::False })
            .w_full()
            .px_4()
            .py(px(6.))
            .gap_3()
            .items_center()
            .child(thumb)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .line_clamp(2)
                            .text_size(px(14.))
                            .font_semibold()
                            .text_color(if live { tones.ink_faint } else { tones.ink_strong })
                            .child(item.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(tones.ink_soft)
                            .font_features(tabular())
                            .child(line),
                    ),
            )
            .child(round);
        let item = item.clone();
        let on_press = on_view(cx, move |view: &mut Self, window, cx| {
            view.state.update(cx, |state, cx| state.toggle(&item, window, cx));
        });
        pressable(focus.item(index, row, cx), !live, on_press)
    }

    /// One of the account's playlists: its picture, title and count; a tap lists its videos (the JVM
    /// `PlaylistItemRow`).
    fn playlist_row(
        &self,
        focus: &FocusList,
        index: usize,
        item: &YtFeedItem,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let line = item.subtitle_line1.clone().or_else(|| item.item_count.clone());
        let picture = div()
            .flex_shrink_0()
            .w(px(ADD_THUMB_WIDTH))
            .h(px(ADD_THUMB_WIDTH * 9. / 16.))
            .rounded(px(SMALL_THUMB_CORNER))
            .overflow_hidden()
            .bg(tones.placeholder)
            .when_some(item.thumbs.last(), |picture, thumb| {
                picture.child(
                    async_image_of(Some(art_request_sources(&thumb.url)))
                        .size_full()
                        .rounded(px(SMALL_THUMB_CORNER))
                        .object_fit(ObjectFit::Cover),
                )
            });
        let spoken = [Some(item.title.clone()), line.clone()].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let row = crate::a11y::list_item(h_flex().id(("ymix-add-playlist", index)), index)
            .role(Role::Button)
            .aria_label(spoken)
            .w_full()
            .px_4()
            .py(px(6.))
            .gap_3()
            .items_center()
            .child(picture)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .line_clamp(2)
                            .text_size(px(14.))
                            .font_semibold()
                            .text_color(tones.ink_strong)
                            .child(item.title.clone()),
                    )
                    .children(
                        line.map(|line| div().truncate().text_size(px(12.)).text_color(tones.ink_soft).child(line)),
                    ),
            )
            .child(
                Icon::new(auto_mirrored(MaterialIcon::KeyboardArrowRight))
                    .size(px(LINE_ICON + 4.))
                    .text_color(tones.ink_muted),
            );
        let item = item.clone();
        let on_press = on_view(cx, move |view: &mut Self, _, cx| {
            view.state.update(cx, |state, cx| state.open(item.clone(), cx));
        });
        pressable(focus.item(index, row, cx), true, on_press)
    }

    fn search_tab(&self, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let state = self.state.read(cx);
        let (input, search) = (state.query_input.clone(), state.search.clone());
        let field = creator_search_field(&input, MaterialIcon::Search, (&self.focus, STOP_FIELD), tones, cx);
        v_flex().size_full().child(div().w_full().px_4().child(field)).child(div().flex_1().min_h_0().w_full().child(
            self.feed_list(0, &search, Str::YmixNothingFound, Some(Str::YmixAddVideosSearchEmpty), tones, window, cx),
        ))
    }

    fn playlists_tab(&self, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !AccountController::global(cx).read(cx).signed_in {
            return hint("ymix-add-signed-out", t(Str::YmixPlaylistsSignedOut).to_owned(), tones).into_any_element();
        }
        let state = self.state.read(cx);
        let Some(open) = state.open_playlist.clone() else {
            let playlists = state.playlists.clone();
            if !playlists.read(cx).started {
                let state = self.state.downgrade();
                window.defer(cx, move |_, cx| {
                    state.update(cx, |state, cx| state.show_playlists(cx)).ok();
                });
            }
            return self.feed_list(1, &playlists, Str::YmixPlaylistsEmpty, None, tones, window, cx);
        };
        let playlist = state.playlist.clone();
        let pages = playlist.read(cx);
        let addable = pages.loading_all
            || pages.more()
            || pages.items.iter().flatten().any(|item| !item.live && !state.added(&item.id, cx));
        let back = action_icon("ymix-add-playlist-back", auto_mirrored(MaterialIcon::ArrowBack), t(Str::CdBack))
            .on_click(cx.listener(|view, _, _, cx| {
                view.state.update(cx, |state, cx| state.close_playlist(cx));
            }));
        let add_all = addable.then(|| self.add_all_pill(&playlist, tones, cx));
        let head = h_flex()
            .w_full()
            .pl_2()
            .pr_4()
            .gap_2()
            .items_center()
            .child(self.focus.button(STOP_BACK, back, cx))
            .child(
                crate::a11y::heading("ymix-add-playlist-title", 3, open.title.clone())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(16.))
                    .font_bold()
                    .text_color(tones.ink_strong),
            )
            .children(add_all);
        v_flex()
            .size_full()
            .child(head)
            .child(div().flex_1().min_h_0().w_full().child(self.feed_list(
                2,
                &playlist,
                Str::YmixNothingFound,
                None,
                tones,
                window,
                cx,
            )))
            .into_any_element()
    }

    /// Add all; while the rest of `pages` is read it spins and counts the rows read so far.
    fn add_all_pill(&self, pages: &Entity<FeedPages>, tones: Tones, cx: &mut Context<Self>) -> AnyElement {
        let read = pages.read(cx);
        let busy = read.loading_all;
        let text = if busy {
            format_count(read.items.as_ref().map_or(0, Vec::len) as i32)
        } else {
            t(Str::YmixAddAll).to_owned()
        };
        let pill = outlined_pill("ymix-add-all", &text, Some(MaterialIcon::Add), true, busy, tones);
        let pages = pages.clone();
        let on_press = on_view(cx, move |view: &mut Self, window, cx| {
            view.state.update(cx, |state, cx| state.add_all(&pages, window, cx));
        });
        pressable(self.focus.item(STOP_ADD_ALL, pill, cx), !busy, on_press).into_any_element()
    }

    fn link_tab(&self, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let state = self.state.read(cx);
        let (input, linked) = (state.link_input.clone(), state.linked.clone());
        let (resolving, failure) = (state.resolving, state.link_failure.clone());
        let field = creator_search_field(&input, MaterialIcon::LinkOutlined, (&self.focus, STOP_FIELD), tones, cx);
        let column = v_flex().size_full().child(div().w_full().px_4().child(field));
        if resolving {
            return column.child(h_flex().w_full().p_6().justify_center().child(list_spinner(tones)));
        }
        if let Some(failure) = failure {
            return column.child(hint("ymix-add-link-failure", failure, tones));
        }
        let pages = linked.read(cx);
        let addable = pages.items.as_ref().is_some_and(|items| {
            pages.loading_all
                || pages.more()
                || items.iter().filter(|item| !item.live && !state.added(&item.id, cx)).count() > 1
        });
        let add_all =
            addable.then(|| h_flex().w_full().px_4().pt_2().justify_end().child(self.add_all_pill(&linked, tones, cx)));
        column.children(add_all).child(div().flex_1().min_h_0().w_full().child(self.feed_list(
            3,
            &linked,
            Str::YmixNothingFound,
            None,
            tones,
            window,
            cx,
        )))
    }

    /// "16 videos" over "1 h 04 min · new ones go to the end", then Done (the JVM `AddSummary`).
    fn summary(&self, tones: Tones, cx: &mut Context<Self>) -> Div {
        let editor = self.state.read(cx).editor.read(cx);
        let count = editor.videos().len() as i64;
        let total = editor.total_ms();
        let done = accent_pill("ymix-add-done", t(Str::DialogOkDone), None, true, false, COMPACT_PRIMARY_HEIGHT, tones);
        h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .pl_2()
                    .gap(px(2.))
                    .child(
                        crate::a11y::announced("ymix-add-count", plural(Plural::YmixVideoCount, count, &[&count]))
                            .text_size(px(14.))
                            .font_bold()
                            .text_color(tones.ink_strong),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(tones.ink_soft)
                            .font_features(tabular())
                            .child(tf(Str::YmixNewGoToEnd, &[&length_label(total)])),
                    ),
            )
            .child(div().py_1().child(pressable(self.focus.item(STOP_DONE, done, cx), true, self.on_done.clone())))
    }
}

impl Render for AddVideosView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let tab = self.state.read(cx).tab;
        let content: AnyElement = match tab {
            AddTab::Search => self.search_tab(tones, window, cx).into_any_element(),
            AddTab::Playlists => self.playlists_tab(tones, window, cx),
            AddTab::Link => self.link_tab(tones, window, cx).into_any_element(),
        };
        let body = v_flex()
            .w_full()
            .child(div().w_full().px_4().pt_2().pb_3().child(self.tabs(tab, tones, cx)))
            .child(div().flex_1().min_h_0().w_full().child(content));
        let escape = cx.listener(|view, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "escape" && view.state.update(cx, |state, cx| state.close_playlist(cx)) {
                cx.stop_propagation();
            }
        });
        let column = match self.mode {
            AddMode::Page => {
                let footer = v_flex()
                    .w_full()
                    .bg(tones.surface_dim)
                    .child(div().h(px(1.)).w_full().bg(tones.divider))
                    .child(div().w_full().px_4().pt_3().pb_3().child(self.summary(tones, cx)));
                v_flex().size_full().child(body.flex_1().min_h_0()).child(footer)
            }
            AddMode::Dialog => {
                let done = self.on_done.clone();
                let close = action_icon("ymix-add-close", MaterialIcon::Close, t(Str::CdClose))
                    .on_click(move |_, window, cx| done(window, cx));
                v_flex()
                    .w_full()
                    .child(title_bar_with(t(Str::YmixAddVideos), Some(self.focus.button(STOP_CLOSE, close, cx)), cx))
                    .child(body.h(px(ADD_DIALOG_HEIGHT)))
                    .child(button_bar(self.summary(tones, cx), cx))
            }
        };
        column.line_height(relative(NATURAL_LINE)).on_key_down(escape)
    }
}
