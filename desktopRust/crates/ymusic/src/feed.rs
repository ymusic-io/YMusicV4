//! A feed surface: one engine source (a Discover tab, search results, a playlist / channel / music
//! page), paged by continuation, rendered as titled sections of display items.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Selectable, Sizable, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_common::log::Logger;
use ym_engine::yt::{YtChip, YtCustomFeedForm, YtFeedItem, YtFeedPage, YtFilterGroup, YtPageHeader, YtSectionHeader};
use ym_engine::{DynamicEngine, EngineError, ErrorKind};
use ym_i18n::{Str, t, tf};
use ym_image_loader::async_image::async_image_of;

use crate::a11y::{
    DragRow, FocusList, LoadMoreFocus, Settled, alert, announced, announced_as, heading, label, list_item,
};
use crate::action_icon::{HIT, ICON, action_icon, auto_mirrored, sized_action_icon};
use crate::assets::MaterialIcon;
use crate::download_dialog::DownloadTarget;
use crate::elevated_dialog::ConfirmDialog;
use crate::graph::{AppGraph, on_core};
use crate::item_menu::{ItemMenu, on_right_click};
use crate::lazy_rows::LazyRows;
use crate::local_playlist::LocalPlaylistFromDownloads;
use crate::offline::{OfflineMarks, offline_mark};
use crate::playlist_download::{OpenPlaylistDownload, PlaylistDownload};
use crate::quick_download::saved_preset;
use crate::settings_view::{HOVER_ALPHA, StackTones};
use crate::spinner::{BusyButton, LoadingLine, Spinner};
use crate::tab_row::tab_row;
use crate::ymix_station_create::{PageFetch, StationCreator};
use crate::youtube_thumbnails::thumb_request_sources;

#[derive(Debug, Clone, PartialEq)]
pub enum FeedSource {
    Home,
    Trending,
    Recommended,
    MusicHome,
    MusicExplore,
    MusicNewReleases,
    MusicCharts,
    /// The signed-in account's YT Music library.
    MusicLibrary,
    /// The most-watched YouTube videos from play history.
    TopTracks,
    /// The signed-in account's library.
    Account,
    Playlist(String),
    Channel(String),
    MusicBrowse(String),
    /// A query and the filter params picked for it.
    Search(String, Option<String>),
    MusicSearch(String, Option<String>),
}

impl FeedSource {
    /// The JVM app's per-surface empty text, for a page that brings none of its own.
    fn empty_message(&self) -> &'static str {
        t(match self {
            Self::Home => Str::DiscoverNoAnonymousHome,
            Self::Trending => Str::DiscoverNoTrending,
            Self::Recommended => Str::DiscoverNoRecommendations,
            Self::TopTracks => Str::DiscoverNoTopTracks,
            Self::Account => Str::AccountLibraryEmpty,
            Self::MusicHome | Self::MusicNewReleases | Self::MusicCharts => Str::YtmusicHomeEmpty,
            Self::MusicExplore => Str::YtmusicExploreEmpty,
            Self::MusicLibrary => Str::YtmusicLibraryEmpty,
            Self::Search(..) | Self::MusicSearch(..) => Str::SearchNoResults,
            Self::Playlist(_) | Self::Channel(_) | Self::MusicBrowse(_) => Str::FeedEmpty,
        })
    }

    /// Routes an engine-composed app link by its path prefix only; the whole link goes back to the
    /// engine verbatim. `None` = a scheme this build can't open (a newer bundle's), left inert.
    pub fn from_link(link: &str) -> Option<Self> {
        if link.starts_with("/ytmusic/browse") {
            Some(Self::MusicBrowse(link.to_owned()))
        } else if link.starts_with("/playlist?") {
            Some(Self::Playlist(link.to_owned()))
        } else if link.len() > "/channel/".len() && link.starts_with("/channel/")
            || link.len() > "/feed/".len() && link.starts_with("/feed/")
        {
            Some(Self::Channel(link.to_owned()))
        } else {
            None
        }
    }

    /// Makes and deletes custom feeds: Discover Home only (the JVM `Pager.supportsCustomFeeds`).
    pub fn supports_custom_feeds(&self) -> bool {
        matches!(self, Self::Home)
    }

    pub(crate) async fn load(
        self,
        engine: Arc<DynamicEngine>,
        history: Arc<ym_history::PlayHistory>,
        continuation: Option<String>,
        log: Logger,
    ) -> Result<YtFeedPage, EngineError> {
        self.fetch(engine, history, continuation, false, log).await
    }

    /// A user's reload: Home and YT Music Home bypass the engine's held session, as in the JVM app.
    pub(crate) async fn reload(
        self,
        engine: Arc<DynamicEngine>,
        history: Arc<ym_history::PlayHistory>,
        log: Logger,
    ) -> Result<YtFeedPage, EngineError> {
        self.fetch(engine, history, None, true, log).await
    }

    async fn fetch(
        self,
        engine: Arc<DynamicEngine>,
        history: Arc<ym_history::PlayHistory>,
        continuation: Option<String>,
        refresh: bool,
        log: Logger,
    ) -> Result<YtFeedPage, EngineError> {
        let continuation = continuation.as_deref();
        match &self {
            Self::TopTracks => top_tracks(history).await,
            Self::Account => engine.account_library(continuation, &log).await,
            Self::Home => engine.home_feed(continuation, refresh, &log).await.map(music_first),
            Self::Trending => engine.trending_music_feed(refresh, &log).await,
            Self::Recommended => engine.recommended_feed(&log).await,
            Self::MusicHome => engine.music_home(continuation, refresh, &log).await,
            Self::MusicExplore => engine.music_explore(continuation, &log).await,
            Self::MusicNewReleases => engine.music_new_releases(continuation, &log).await,
            Self::MusicCharts => engine.music_charts(continuation, &log).await,
            Self::MusicLibrary => engine.music_library(continuation, &log).await,
            Self::Playlist(url) => engine.playlist_detail(url, continuation, &log).await,
            Self::Channel(url) => engine.channel_detail(url, continuation, &log).await,
            Self::MusicBrowse(url) => engine.music_browse(url, continuation, &log).await,
            Self::Search(query, params) => {
                let (query, params) = first_page(continuation, query, params);
                engine.search(query, params, continuation, &log).await
            }
            Self::MusicSearch(query, params) => {
                let (query, params) = first_page(continuation, query, params);
                engine.music_search(query, params, continuation, &log).await
            }
        }
    }
}

/// Home is a music app's front door: music first, per section (across sections would tear headers
/// off their items).
fn music_first(mut page: YtFeedPage) -> YtFeedPage {
    for section in &mut page.sections {
        section.items = rank_music_first(std::mem::take(&mut section.items));
    }
    page
}

/// A continuation carries the query and filter on; only the first page sends them.
fn first_page<'a>(
    continuation: Option<&str>,
    query: &'a str,
    params: &'a Option<String>,
) -> (Option<&'a str>, Option<&'a str>) {
    if continuation.is_some() { (None, None) } else { (Some(query), params.as_deref()) }
}

/// Play history's most-watched videos as one section that plays in order.
async fn top_tracks(history: Arc<ym_history::PlayHistory>) -> Result<YtFeedPage, EngineError> {
    let videos = tokio::task::spawn_blocking(move || history.youtube_top(ym_history::RETAIN))
        .await
        .map_err(|error| EngineError::site("R90020", format!("top tracks: {error}")))?
        .map_err(|error| EngineError::site("R90020", format!("top tracks: {error}")))?;
    let items = videos
        .into_iter()
        .map(|video| YtFeedItem {
            kind: "video".into(),
            thumbs: vec![ym_engine::yt::YtThumb {
                url: video
                    .thumbnail_url
                    .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", video.video_id)),
                w: Some(320),
                h: Some(180),
            }],
            id: video.video_id,
            title: video.title,
            subtitle_line1: video.artist.clone(),
            channel_title: video.artist,
            duration: video.duration,
            duration_ms: video.duration_ms,
            ..YtFeedItem::default()
        })
        .collect::<Vec<_>>();
    let sections = if items.is_empty() {
        Vec::new()
    } else {
        vec![ym_engine::yt::YtSection {
            layout: "grid".into(),
            items,
            play_mode: Some("queue".into()),
            ..Default::default()
        }]
    };
    Ok(YtFeedPage { sections, ..YtFeedPage::default() })
}

/// A request to play a video; `queue` is set when its section plays in order.
pub struct Play {
    pub item: YtFeedItem,
    pub queue: Option<Vec<YtFeedItem>>,
    pub shuffle: bool,
    /// The playlist page whose list the queue continues past the loaded videos (the JVM
    /// `queueSource` of a playlist page).
    pub playlist: Option<String>,
    /// That playlist's length, loaded or not, when its page says.
    pub playlist_total: Option<i32>,
}

/// Something to do with a video besides opening it.
pub struct ItemAction {
    pub item: YtFeedItem,
    pub action: FeedAction,
}

#[derive(Clone, Copy)]
pub enum FeedAction {
    QueueNext,
    QueueLast,
    Radio,
    Download,
}

/// A request to open a new surface on the current section's stack.
pub struct Navigate {
    pub source: FeedSource,
    pub title: Option<SharedString>,
}

/// The empty Home's Search videos: open the search field.
pub struct RequestSearch;

/// A menu option that re-serves the page in place, by its position.
#[derive(Clone, Copy, PartialEq)]
enum Refilter {
    Chip(usize),
    Sort(usize),
}

enum Phase {
    Loading,
    Ready,
    Failed(EngineError),
}

/// An entry of another kind among a feed's items, after a video's first row or card (the JVM `FeedInsert`): `row` in
/// a list (16:9 unless its thumbnails are square), `card` in a grid, where it takes a cell (and the card inset). Each
/// fills the entry's focus stop, a list item of the section's list.
#[derive(Clone)]
pub(crate) struct FeedInsert {
    pub key: String,
    pub row: InsertRender<bool>,
    pub card: InsertRender<f32>,
}

/// Fills an insert's focus stop: a row given whether its thumbnails are square, a card given its inset.
pub(crate) type InsertRender<Arg> = std::rc::Rc<dyn Fn(Stateful<Div>, Arg, &App) -> AnyElement>;

/// A section's row or card: its item, or a [`FeedInsert`] after one (the JVM `FeedEntry`).
enum FeedEntry<'a> {
    Item(&'a YtFeedItem),
    Inserted(&'a FeedInsert),
}

/// Why a custom feed submit made no feed: `code` as every failure carries it, `user_message`
/// YouTube's own words when it turned the prompt down.
struct CustomFeedFailure {
    code: String,
    user_message: Option<String>,
}

pub struct FeedView {
    source: FeedSource,
    title: Option<SharedString>,
    page: YtFeedPage,
    phase: Phase,
    loading_more: bool,
    more_failed: Option<EngineError>,
    more_focus: LoadMoreFocus,
    /// The chip or sort option whose page is loading; the current page stays up until it lands.
    refiltering: Option<Refilter>,
    /// An F5 reload is in flight; the page stays up under the loading line until it lands.
    refreshing: bool,
    /// A loaded page's `partial_error_code`, shown once as a notification on the next render.
    error_code: Option<String>,
    generation: u64,
    scroll: ScrollHandle,
    /// Collapsible sections the user expanded, by index.
    expanded: std::collections::HashSet<usize>,
    /// A header action (save, subscribe) is running.
    header_busy: bool,
    /// Every item's focus stop, by its index across all sections.
    focus: FocusList,
    /// Section header and Show more buttons, three per section.
    controls: FocusList,
    /// The filter chips, then the page's Show more.
    chips: FocusList,
    tabs: FocusList,
    actions: FocusList,
    /// The failed page's message and Retry.
    failure: FocusList,
    /// Drawn above the page, scrolling with it, in place of the page's own header (the Account
    /// tab's card, which already shows who the page belongs to).
    top: Option<AnyView>,
    /// Lives as long as the feed: the search's ask for the stations about to play its results.
    attached: Option<AnyEntity>,
    /// Loads from the top started (the JVM `Pager.loads`): a query, a filter, a chip, a reload.
    loads: u64,
    /// The load the page on screen came from, and its sections as it landed, before Show more added to them.
    load: u64,
    first_page: Vec<ym_engine::yt::YtSection>,
    /// Entries after videos, by video id, for the page of their load only.
    inserts: (u64, std::collections::HashMap<String, FeedInsert>),
    /// Where the inserts stood as last laid out: the item each follows and its key.
    placed: Vec<(usize, String)>,
    chips_drag: DragRow,
    tabs_drag: DragRow,
    carousel_drags: std::cell::RefCell<std::collections::HashMap<usize, DragRow>>,
    /// Each list or grid section's lazily built rows, by section.
    section_rows: std::cell::RefCell<std::collections::HashMap<usize, LazyRows>>,
    carousel_rows: std::cell::RefCell<std::collections::HashMap<usize, LazyRows>>,
    offline: Entity<OfflineMarks>,
    /// False for a signed-in-only feed until its owner confirms a sign-in: it fetches nothing before
    /// (the JVM Account and YT Music Library tabs build their session only once signed in).
    gate_open: bool,
    /// The custom feed form's prompt as typed, at most [`CUSTOM_FEED_PROMPT_MAX`] UTF-16 units.
    custom_feed_prompt: String,
    /// The submitted prompt is building its feed.
    custom_feed_submitting: bool,
    /// Why the last submit made no feed; cleared by the next one.
    custom_feed_failure: Option<CustomFeedFailure>,
    /// A saved custom feed's delete is in flight.
    custom_feed_deleting: bool,
    /// The prompt's field, made on the form's first render (it needs the window).
    custom_feed_input: Option<CustomFeedInput>,
    /// The form's field, example prompts and Create.
    custom_feed_stops: FocusList,
    _offline: Subscription,
    _accounts: Subscription,
}

/// The custom feed prompt's field and what it was last given.
struct CustomFeedInput {
    state: Entity<TextareaState>,
    hint: SharedString,
    /// The prompt the field holds; IME marked text in it is not the prompt yet, so only a prompt that
    /// differs from this one is written back.
    shown: String,
    _changes: Subscription,
}

/// Which page header a detail page shows.
#[derive(Clone, Copy, PartialEq)]
enum HeaderKind {
    /// Title, meta, and the actions row ending in the shuffle circle.
    Playlist,
    /// Banner, avatar, name and Subscribe.
    Channel,
    /// A YT Music category page: Play all and Shuffle all pills.
    Category,
    Generic,
}

impl EventEmitter<Navigate> for FeedView {}
impl EventEmitter<RequestSearch> for FeedView {}
impl EventEmitter<Play> for FeedView {}
impl EventEmitter<ItemAction> for FeedView {}
impl EventEmitter<OpenPlaylistDownload> for FeedView {}

impl FeedView {
    pub fn new(source: FeedSource, title: Option<SharedString>, cx: &mut Context<Self>) -> Self {
        let source_needs_sign_in = matches!(source, FeedSource::Account | FeedSource::MusicLibrary);
        let scroll = ScrollHandle::new();
        OfflineMarks::refresh(cx);
        let offline = OfflineMarks::shared(cx);
        let observe_offline = cx.observe(&offline, |_, _, cx| cx.notify());
        let observe_accounts = cx.observe(&crate::account::AccountController::global(cx), |_, _, cx| cx.notify());
        let mut view = Self {
            source,
            title,
            page: YtFeedPage::default(),
            phase: Phase::Loading,
            loading_more: false,
            more_failed: None,
            more_focus: LoadMoreFocus::new(cx),
            refiltering: None,
            refreshing: false,
            error_code: None,
            generation: 0,
            scroll: scroll.clone(),
            expanded: std::collections::HashSet::new(),
            header_busy: false,
            focus: FocusList::new(Some(scroll.clone())),
            controls: FocusList::new(Some(scroll.clone())),
            chips: FocusList::new(Some(scroll.clone())),
            tabs: FocusList::new(None),
            actions: FocusList::new(Some(scroll.clone())),
            failure: FocusList::new(None),
            top: None,
            attached: None,
            loads: 0,
            load: 0,
            first_page: Vec::new(),
            inserts: Default::default(),
            placed: Vec::new(),
            chips_drag: DragRow::default(),
            tabs_drag: DragRow::default(),
            carousel_drags: Default::default(),
            section_rows: Default::default(),
            carousel_rows: Default::default(),
            offline,
            gate_open: !source_needs_sign_in,
            custom_feed_prompt: String::new(),
            custom_feed_submitting: false,
            custom_feed_failure: None,
            custom_feed_deleting: false,
            custom_feed_input: None,
            custom_feed_stops: FocusList::new(Some(scroll.clone())),
            _offline: observe_offline,
            _accounts: observe_accounts,
        };
        if view.gate_open {
            view.reload(cx);
        }
        view
    }

    /// Lets a signed-in-only feed fetch (true) or holds it (false).
    pub fn open_gate(&mut self, open: bool) {
        self.gate_open = open;
    }

    pub fn title(&self) -> Option<SharedString> {
        self.title.clone().or_else(|| self.page.page_header.as_ref()?.title.clone().map(Into::into))
    }

    /// A YouTube Music page (album, artist, playlist), whose search is music search.
    pub fn is_music_page(&self) -> bool {
        matches!(self.source, FeedSource::MusicBrowse(_))
    }

    /// Playlists title their bar "Playlist", not with the playlist's name.
    pub fn is_playlist_page(&self) -> bool {
        self.header_kind() == HeaderKind::Playlist
    }

    fn header_kind(&self) -> HeaderKind {
        let header = self.page.page_header.as_ref();
        let channel_like = header.is_some_and(|header| {
            header.channel_id.is_some() || header.subscribed.is_some() || !header.banner.is_empty()
        });
        let playlist_like =
            header.is_some_and(|header| header.save_playlist_id.is_some() || header.item_count.is_some());
        match &self.source {
            FeedSource::Playlist(_) => HeaderKind::Playlist,
            FeedSource::Channel(_) if header.is_some() => HeaderKind::Channel,
            FeedSource::MusicBrowse(_) if channel_like => HeaderKind::Channel,
            FeedSource::MusicBrowse(_) if playlist_like => HeaderKind::Playlist,
            FeedSource::MusicBrowse(_) => HeaderKind::Category,
            _ => HeaderKind::Generic,
        }
    }

    fn videos(&self) -> Vec<YtFeedItem> {
        self.page
            .sections
            .iter()
            .flat_map(|section| section.items.iter())
            .filter(|item| item.kind == "video")
            .cloned()
            .collect()
    }

    fn play_all(&mut self, shuffle: bool, cx: &mut Context<Self>) {
        let videos = self.videos();
        if videos.is_empty() {
            return;
        }
        let start = if shuffle { rand::Rng::random_range(&mut rand::rng(), 0..videos.len()) } else { 0 };
        let (playlist, playlist_total) = (self.playlist_url(), self.playlist_total());
        cx.emit(Play { item: videos[start].clone(), queue: Some(videos), shuffle, playlist, playlist_total });
    }

    /// A playlist page's link, which its queue continues from.
    fn playlist_total(&self) -> Option<i32> {
        self.page.page_header.as_ref().and_then(|header| header.item_count)
    }

    fn playlist_url(&self) -> Option<String> {
        if self.header_kind() != HeaderKind::Playlist {
            return None;
        }
        match &self.source {
            FeedSource::Playlist(url) | FeedSource::MusicBrowse(url) => Some(url.clone()),
            _ => None,
        }
    }

    fn share_page(&self) -> Option<String> {
        match &self.source {
            FeedSource::Playlist(url) | FeedSource::Channel(url) if url.starts_with('/') => {
                Some(format!("https://www.youtube.com{url}"))
            }
            _ => {
                let header = self.page.page_header.as_ref()?;
                header
                    .save_playlist_id
                    .as_ref()
                    .map(|id| format!("https://www.youtube.com/playlist?list={id}"))
                    .or_else(|| header.channel_id.as_ref().map(|id| format!("https://www.youtube.com/channel/{id}")))
            }
        }
    }

    /// Saves the playlist to (or removes it from) the account library.
    fn toggle_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(header) = &self.page.page_header else { return };
        let (Some(playlist_id), Some(saved)) = (header.save_playlist_id.clone(), header.saved) else { return };
        let graph = cx.global::<AppGraph>();
        let (engine, log) = (graph.engine(), graph.log.fork("save-playlist"));
        let request = on_core(cx, async move { engine.save_playlist(&playlist_id, !saved, &log).await });
        self.run_header_action(request, window, cx, move |header| {
            header.saved = Some(!saved);
            Some(t(if saved { Str::PlaylistRemoved } else { Str::PlaylistSaved }))
        });
    }

    fn toggle_subscribed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(header) = &self.page.page_header else { return };
        let (Some(channel_id), Some(subscribed)) = (header.channel_id.clone(), header.subscribed) else { return };
        let graph = cx.global::<AppGraph>();
        let (engine, log) = (graph.engine(), graph.log.fork("subscribe"));
        let request = on_core(cx, async move { engine.subscribe_channel(&channel_id, !subscribed, &log).await });
        self.run_header_action(request, window, cx, move |header| {
            header.subscribed = Some(!subscribed);
            None
        });
    }

    /// Runs a header request: busy until it lands, then applies `done` (showing the message it
    /// returns), or shows the error.
    fn run_header_action(
        &mut self,
        request: impl Future<Output = Option<Result<(), EngineError>>> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut YtPageHeader) -> Option<&'static str> + 'static,
    ) {
        if self.header_busy {
            return;
        }
        self.header_busy = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = request.await;
            this.update_in(cx, |view, window, cx| {
                view.header_busy = false;
                match result {
                    Some(Ok(())) => {
                        if let Some(message) = view.page.page_header.as_mut().and_then(done) {
                            window.push_notification(message, cx);
                        }
                    }
                    Some(Err(error)) => window.push_notification(error_text(&error), cx),
                    None => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The playlist download page (or, `local`, the local playlist from downloads); false while
    /// the page has no videos yet.
    pub fn open_playlist_dialog(&mut self, local: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.videos().is_empty() {
            return false;
        }
        let title = self.page.page_header.as_ref().and_then(|header| header.title.clone());
        let title = title.or_else(|| self.title.as_ref().map(|title| title.to_string())).unwrap_or_default();
        if local {
            LocalPlaylistFromDownloads::open(self.source.clone(), title, &self.page, window, cx);
        } else {
            let (source, page) = (self.source.clone(), &self.page);
            let view = cx.new(|cx| PlaylistDownload::new(Some(source), title, page, cx));
            cx.emit(OpenPlaylistDownload(view));
        }
        true
    }

    /// Create station from this playlist page (the JVM `onCreateStation`): the videos it shows, then every page after.
    fn create_station(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(creator) = StationCreator::current(cx) else { return };
        let videos = self.videos();
        if videos.is_empty() {
            return;
        }
        let title = self.page.page_header.as_ref().and_then(|header| header.title.clone());
        let title = title.or_else(|| self.title.as_ref().map(|title| title.to_string())).unwrap_or_default();
        let graph = cx.global::<AppGraph>();
        let (source, engines, history) = (self.source.clone(), graph.engines.clone(), graph.history.clone());
        let log = graph.log.fork("playlist-station");
        let fetch: PageFetch = Arc::new(move |next| {
            let load = source.clone().load(engines.current(), history.clone(), Some(next), log.clone());
            Box::pin(load)
        });
        let continuation = self.page.continuation.clone();
        creator.update(cx, |creator, cx| creator.from_youtube(title, videos, continuation, fetch, window, cx));
    }

    /// The server's search filters; empty until a page is up, and on surfaces without them.
    pub fn filter_groups(&self) -> &[YtFilterGroup] {
        match self.phase {
            Phase::Ready => &self.page.filter_groups,
            _ => &[],
        }
    }

    /// Re-runs the search with a filter option's params.
    pub fn apply_filter(&mut self, params: String, cx: &mut Context<Self>) {
        match &mut self.source {
            FeedSource::Search(_, current) | FeedSource::MusicSearch(_, current) => *current = Some(params),
            _ => return,
        }
        self.reload(cx);
    }

    pub fn set_top(&mut self, top: Option<AnyView>) {
        self.top = top;
    }

    pub fn attach(&mut self, companion: AnyEntity) {
        self.attached = Some(companion);
    }

    /// How many loads from the top have started.
    pub(crate) fn loads(&self) -> u64 {
        self.loads
    }

    /// The page on screen, a keep-content reload's old one included: the load it came from and that load's
    /// sections as they landed.
    pub(crate) fn ready(&self) -> Option<(u64, &[ym_engine::yt::YtSection])> {
        matches!(self.phase, Phase::Ready).then_some((self.load, self.first_page.as_slice()))
    }

    /// `inserts` after the videos of `load`'s page, by video id; a page of another load shows none of them.
    pub(crate) fn set_inserts(
        &mut self,
        load: u64,
        inserts: std::collections::HashMap<String, FeedInsert>,
        cx: &mut Context<Self>,
    ) {
        self.inserts = (load, inserts);
        cx.notify();
    }

    fn start_load(&mut self, cx: &mut Context<Self>) {
        self.loads += 1;
        cx.notify();
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::Loading;
        if !self.gate_open {
            return;
        }
        self.start_load(cx);
        self.fetch(None, false, cx);
    }

    /// F5 / Ctrl+R (the JVM app's `pager.reload()`): the page again from the top, without a chip
    /// filter, the current list staying up under the loading line until the new one lands; a
    /// failure keeps it and says why.
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.gate_open {
            return;
        }
        if !matches!(self.phase, Phase::Ready) {
            return self.reload(cx);
        }
        self.generation += 1;
        self.refreshing = true;
        self.custom_feed_submitting = false;
        self.start_load(cx);
        let (generation, from_top) = (self.generation, self.loads);
        let (log, load) = self.load_reloaded(cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = load.await;
            this.update_in(cx, |view, window, cx| {
                if view.generation != generation {
                    return;
                }
                view.refreshing = false;
                view.refiltering = None;
                view.loading_more = false;
                match result {
                    Some(Ok(page)) => {
                        view.replace(page, false, from_top);
                        view.scroll.set_offset(point(px(0.), px(0.)));
                    }
                    Some(Err(error)) => {
                        capture_unless_environmental(&log, &error, "feed reload failed");
                        window.push_notification(error_text(&error), cx);
                    }
                    None => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(continuation) = self.page.continuation.clone() else { return };
        if self.loading_more || self.more_failed.is_some() || self.refreshing {
            return;
        }
        self.loading_more = true;
        let loaded = self.page.sections.iter().map(|section| section.items.len()).sum();
        self.more_focus.start(loaded, window, cx);
        self.fetch(Some(continuation), true, cx);
    }

    /// Where focus goes once a page the user asked for settles: see [`LoadMoreFocus`].
    fn settle_more_focus(
        &mut self,
        bands: Bands,
        placed: &[(usize, FeedInsert)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let total = self.page.sections.iter().map(|section| section.items.len()).sum();
        let Some(settled) = self.more_focus.settle(self.loading_more, total, window) else { return };
        self.resume_focus(settled, bands, placed, window, cx);
    }

    /// Focuses the first there is of: the item `settled` resumes at, the load-more control, the last item.
    fn resume_focus(
        &self,
        settled: Settled,
        bands: Bands,
        placed: &[(usize, FeedInsert)],
        window: &mut Window,
        cx: &mut App,
    ) {
        let control = if self.loading_more {
            None
        } else if self.more_failed.is_some() {
            Some(self.actions.handle(ACTION_RETRY_MORE, cx))
        } else if self.page.continuation.is_some() {
            Some(self.chips.handle(CHIPS_SHOW_MORE, cx))
        } else {
            None
        };
        let item = |index| self.item_shown(index, bands).then(|| self.focus.handle(stop_of(index, placed), cx));
        if let Some(target) = settled.target(item, control, None) {
            window.focus(&target, cx);
        }
    }

    /// Whether the item at `index` across all sections is on the page, not in a collapsed section's
    /// hidden part.
    fn item_shown(&self, index: usize, bands: Bands) -> bool {
        let mut first = 0;
        for (section_index, section) in self.page.sections.iter().enumerate() {
            if index < first + section.items.len() {
                return index - first < self.shown_count(section, section_index, bands);
            }
            first += section.items.len();
        }
        false
    }

    fn shown_count(&self, section: &ym_engine::yt::YtSection, section_index: usize, bands: Bands) -> usize {
        if section.layout != "carousel" && section.collapsible && !self.expanded.contains(&section_index) {
            collapsed_count(section, bands).min(section.items.len())
        } else {
            section.items.len()
        }
    }

    /// The inserts of the page on screen as its list and grid sections place them (the JVM `feedEntries`): each
    /// after its video's first showing, in page order, with the page index of the item it follows.
    fn placed_inserts(&self, bands: Bands) -> Vec<(usize, FeedInsert)> {
        let (load, inserts) = &self.inserts;
        if inserts.is_empty() || *load != self.load {
            return Vec::new();
        }
        let mut pending = inserts.clone();
        let mut placed = Vec::new();
        let mut first_item = 0;
        for (section_index, section) in self.page.sections.iter().enumerate() {
            if !matches!(section.layout.as_str(), "tags" | "carousel") {
                let shown = self.shown_count(section, section_index, bands);
                for (offset, item) in section.items[..shown].iter().enumerate() {
                    if item.kind == "video"
                        && let Some(insert) = pending.remove(&item.id)
                    {
                        placed.push((first_item + offset, insert));
                    }
                }
            }
            first_item += section.items.len();
        }
        placed
    }

    /// Focus stays on its item, or its insert, when the inserts before it change, as a keyed list's does.
    fn follow_inserts(&mut self, placed: &[(usize, FeedInsert)], window: &mut Window, cx: &mut Context<Self>) {
        let now: Vec<(usize, String)> = placed.iter().map(|(after, insert)| (*after, insert.key.clone())).collect();
        if now == self.placed {
            return;
        }
        let before = std::mem::replace(&mut self.placed, now);
        let old_stop = |item: usize| item + before.iter().take_while(|(after, _)| *after < item).count();
        let items: usize = self.page.sections.iter().map(|section| section.items.len()).sum();
        let mut sources = Vec::with_capacity(items + placed.len());
        let mut inserted = placed.iter().peekable();
        for item in 0..items {
            sources.push(Some(old_stop(item)));
            while let Some((_, insert)) = inserted.next_if(|(after, _)| *after == item) {
                let was = before.iter().position(|(_, key)| *key == insert.key);
                sources.push(was.map(|ordinal| before[ordinal].0 + ordinal + 1));
            }
        }
        self.focus.follow_reorder(&sources, window, cx);
    }

    /// A chip or sort option re-serves the page in place: the current page stays up, the option
    /// spins, and the new page replaces it when it lands; a failure leaves the page and says why.
    fn refilter(&mut self, target: Refilter, token: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.refiltering == Some(target) {
            return;
        }
        self.refiltering = Some(target);
        self.refreshing = false;
        self.custom_feed_submitting = false;
        self.generation += 1;
        self.start_load(cx);
        let (generation, from_top) = (self.generation, self.loads);
        let (log, load) = self.load(Some(token), cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = load.await;
            this.update_in(cx, |view, window, cx| {
                if view.generation != generation {
                    return;
                }
                view.refiltering = None;
                view.loading_more = false;
                match result {
                    Some(Ok(page)) => {
                        let (carried_chips, carried_sort) = (page.chips.is_empty(), page.sort.is_empty());
                        view.replace(page, true, from_top);
                        let marked = match target {
                            Refilter::Chip(index) if carried_chips => Some((&mut view.page.chips, index)),
                            Refilter::Sort(index) if carried_sort => Some((&mut view.page.sort, index)),
                            _ => None,
                        };
                        if let Some((options, index)) = marked {
                            for (position, option) in options.iter_mut().enumerate() {
                                option.selected = position == index;
                            }
                        }
                    }
                    Some(Err(error)) => {
                        capture_unless_environmental(&log, &error, "feed reload failed");
                        window.push_notification(error_text(&error), cx);
                    }
                    None => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The page load and the trail it runs on, which its failure is captured with.
    fn load(
        &self,
        continuation: Option<String>,
        cx: &mut Context<Self>,
    ) -> (Logger, impl Future<Output = Option<Result<YtFeedPage, EngineError>>> + 'static) {
        let graph = cx.global::<AppGraph>();
        let (engine, history, log) = (graph.engine(), graph.history.clone(), graph.log.fork("feed"));
        (log.clone(), on_core(cx, self.source.clone().load(engine, history, continuation, log)))
    }

    fn load_reloaded(
        &self,
        cx: &mut Context<Self>,
    ) -> (Logger, impl Future<Output = Option<Result<YtFeedPage, EngineError>>> + 'static) {
        let graph = cx.global::<AppGraph>();
        let (engine, history, log) = (graph.engine(), graph.history.clone(), graph.log.fork("feed"));
        (log.clone(), on_core(cx, self.source.clone().reload(engine, history, log)))
    }

    fn fetch(&mut self, continuation: Option<String>, append: bool, cx: &mut Context<Self>) {
        self.generation += 1;
        self.refreshing = false;
        self.custom_feed_submitting = false;
        if !append {
            self.refiltering = None;
        }
        let (generation, from_top) = (self.generation, self.loads);
        let (log, load) = self.load(continuation, cx);
        cx.spawn(async move |this, cx| {
            let result = load.await;
            this.update(cx, |view, cx| {
                if view.generation != generation {
                    return;
                }
                view.loading_more = false;
                match result {
                    Some(Ok(page)) if append => view.append(page),
                    Some(Ok(page)) => {
                        view.replace(page, false, from_top);
                    }
                    Some(Err(error)) => {
                        capture_unless_environmental(&log, &error, "feed load failed");
                        if append {
                            view.more_failed = Some(error);
                        } else {
                            view.phase = Phase::Failed(error);
                        }
                    }
                    None => {}
                }
                cx.notify();
            })
        })
        .detach();
    }

    /// `refiltered`: a chip or sort re-serve, which often omits the menus; they carry over. Any
    /// other load is a new surface (a channel tab) and must not inherit them. `load` is the load from
    /// the top `page` lands for.
    fn replace(&mut self, mut page: YtFeedPage, refiltered: bool, load: u64) {
        if refiltered {
            if page.chips.is_empty() {
                page.chips = std::mem::take(&mut self.page.chips);
            }
            if page.sort.is_empty() {
                page.sort = std::mem::take(&mut self.page.sort);
            }
            if page.filter_groups.is_empty() {
                page.filter_groups = std::mem::take(&mut self.page.filter_groups);
            }
            page.chips_wrap |= self.page.chips_wrap;
        }
        if page.page_header.is_none() {
            page.page_header = self.page.page_header.take();
            page.page_tabs = std::mem::take(&mut self.page.page_tabs);
        }
        self.error_code = page.partial_error_code.clone();
        self.load = load;
        self.first_page = page.sections.clone();
        self.page = page;
        self.phase = Phase::Ready;
        self.more_failed = None;
        self.custom_feed_prompt.clear();
        self.custom_feed_submitting = false;
        self.custom_feed_failure = None;
    }

    /// Subscribe / Unsubscribe from a channel item's menu, reported by notification.
    fn subscribe_channel(&mut self, channel_id: String, subscribe: bool, window: &mut Window, cx: &mut Context<Self>) {
        let graph = cx.global::<AppGraph>();
        let (engine, log) = (graph.engine(), graph.log.fork("channel-subscribe"));
        let request = on_core(cx, async move {
            let result = engine.subscribe_channel(&channel_id, subscribe, &log).await;
            if let Err(error) = &result {
                log.warn("subscribe from a channel item failed", Some(error));
            }
            result
        });
        cx.spawn_in(window, async move |_, cx| {
            let message = match request.await {
                Some(Ok(())) => t(if subscribe { Str::Subscribed } else { Str::Unsubscribed }).to_owned(),
                Some(Err(error)) => error_text(&error),
                None => return,
            };
            cx.update(|window, cx| window.push_notification(message, cx)).ok();
        })
        .detach();
    }

    /// Drops the loaded items `gone` picks (a confirmed server-side removal), with a section this leaves empty. Focus
    /// follows its item; from a dropped one it goes to the next left. A page listing removable items takes no
    /// inserts: a stop is an item's index there.
    pub(crate) fn remove_items(
        &mut self,
        gone: impl Fn(&YtFeedItem) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut listed = 0;
        let mut kept = Vec::new();
        self.page.sections.retain_mut(|section| {
            let loaded = section.items.len();
            section.items.retain(|item| {
                let keep = !gone(item);
                if keep {
                    kept.push(Some(listed));
                }
                listed += 1;
                keep
            });
            section.items.len() == loaded || !section.items.is_empty()
        });
        if kept.len() == listed {
            return;
        }
        let focused = self.focus.focused(window);
        if focused.is_some() && !kept.contains(&focused) {
            let from = kept.partition_point(|was| *was < focused);
            let settled = Settled { from, count: kept.len() };
            self.resume_focus(settled, Bands::for_width(feed_width(window)), &[], window, cx);
        } else {
            self.focus.follow_reorder(&kept, window, cx);
        }
        cx.notify();
    }

    fn append(&mut self, page: YtFeedPage) {
        self.page.sections.extend(page.sections);
        self.page.continuation = page.continuation;
    }

    fn open_item(&mut self, item: &YtFeedItem, queue: Option<Vec<YtFeedItem>>, cx: &mut Context<Self>) {
        let title = Some(SharedString::from(item.title.clone()));
        let source = match item.kind.as_str() {
            "video" => {
                // On a playlist page a tap plays the page's list from that video (the JVM playAll with
                // the page's queue source); elsewhere a section's own queue, or a radio.
                let playlist = self.playlist_url();
                let queue = if playlist.is_some() { Some(self.videos()) } else { queue };
                let playlist_total = self.playlist_total();
                cx.emit(Play { item: item.clone(), queue, shuffle: false, playlist, playlist_total });
                return;
            }
            "playlist" => item
                .url
                .as_deref()
                .map(|url| FeedSource::from_link(url).unwrap_or(FeedSource::Playlist(url.to_owned()))),
            "channel" => {
                item.url.as_deref().map(|url| FeedSource::from_link(url).unwrap_or(FeedSource::Channel(url.to_owned())))
            }
            _ => item.url.as_deref().and_then(FeedSource::from_link),
        };
        if let Some(source) = source {
            cx.emit(Navigate { source, title });
        }
    }

    pub fn open_link(&mut self, link: &str, title: Option<SharedString>, cx: &mut Context<Self>) {
        if let Some(source) = FeedSource::from_link(link) {
            cx.emit(Navigate { source, title });
        }
    }

    fn open_tab(&mut self, url: String, cx: &mut Context<Self>) {
        if let Some(source) = FeedSource::from_link(&url) {
            self.source = source;
            self.phase = Phase::Loading;
            self.fetch(None, false, cx);
        }
    }

    /// The Ctrl/Cmd+digit handler of a page with its own tab row (a channel's).
    pub fn select_page_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(url) = self.page.page_tabs.get(index).and_then(|tab| tab.url.clone()) {
            self.open_tab(url, cx);
        }
    }
}

/// The longest custom feed prompt, in UTF-16 units as the JVM app counts.
const CUSTOM_FEED_PROMPT_MAX: usize = 600;
/// Outlasts the engine's own 30 s wait for YouTube to build the feed.
const CUSTOM_FEED_CREATE_TIMEOUT: Duration = Duration::from_secs(40);
/// The JVM `Pager.fetchTimeoutMs`.
const CUSTOM_FEED_DELETE_TIMEOUT: Duration = Duration::from_secs(15);
const CUSTOM_FEED_PROMPT_ROWS: usize = 12;
/// The JVM `DesignSpacing.FormMaxWidth`.
const FORM_MAX_WIDTH: f32 = 560.;
/// The custom feed form's stops: the field, Create, then each example prompt.
const CUSTOM_FEED_FIELD: usize = 0;
const CUSTOM_FEED_CREATE: usize = 1;
const CUSTOM_FEED_SUGGESTION: usize = 2;
/// The JVM `ChipIconPaddingStart`: a chip leading with an icon starts closer to it.
const CHIP_ICON_PADDING_START: f32 = 10.;
const CHIP_ICON: f32 = 16.;
/// The JVM `FeedChip`'s gap after a leading icon.
const CHIP_ICON_GAP: f32 = 5.;
/// A chip's ⋮ is laid out at [`CHIP_ICON`] so the pill keeps its height; its hit overhangs it.
const CHIP_MORE_HIT: f32 = 24.;

/// `text` cut to its first `max` UTF-16 units, at a character boundary.
fn take_utf16(text: &str, max: usize) -> String {
    let mut units = 0;
    text.chars()
        .take_while(|character| {
            units += character.len_utf16();
            units <= max
        })
        .collect()
}

/// The JVM `Pager.TIMEOUT_CODE` watchdog: the engine gave no answer within `waited`.
fn watchdog_error(waited: Duration) -> EngineError {
    EngineError::site("R91302", format!("no answer within {} ms", waited.as_millis()))
}

/// Under the field: YouTube's refusal with its code, else the error's message.
fn custom_feed_failure_text(failure: &CustomFeedFailure) -> String {
    match &failure.user_message {
        Some(said) => format!("{said} ({})", failure.code),
        None => error_text(&EngineError::site(&failure.code, "custom feed create failed")),
    }
}

/// Home's custom feeds (the JVM `Pager.createCustomFeed` / `deleteCustomFeed`).
impl FeedView {
    fn update_custom_feed_prompt(&mut self, prompt: &str) {
        if !matches!(self.phase, Phase::Ready) || self.page.custom_feed_form.is_none() || self.custom_feed_submitting {
            return;
        }
        self.custom_feed_prompt = take_utf16(prompt, CUSTOM_FEED_PROMPT_MAX);
    }

    /// A suggestion adds to the prompt, as on YouTube.
    fn append_custom_feed_suggestion(&mut self, suggestion: &str) {
        let prompt = self.custom_feed_prompt.trim_end();
        let appended = if prompt.is_empty() { suggestion.to_owned() } else { format!("{prompt} {suggestion}") };
        self.update_custom_feed_prompt(&appended);
    }

    /// Makes a custom feed from the form's prompt: on success its chip joins the row where YouTube
    /// puts it, selected, and the feed replaces the form.
    fn create_custom_feed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.source.supports_custom_feeds() || !matches!(self.phase, Phase::Ready) {
            return;
        }
        let Some(form) = self.page.custom_feed_form.clone() else { return };
        let prompt = self.custom_feed_prompt.trim().to_owned();
        if prompt.is_empty() || self.custom_feed_submitting {
            return;
        }
        self.generation += 1;
        self.refiltering = None;
        self.refreshing = false;
        self.custom_feed_submitting = true;
        self.custom_feed_failure = None;
        self.start_load(cx);
        let (generation, from_top) = (self.generation, self.loads);
        let graph = cx.global::<AppGraph>();
        let (engine, log) = (graph.engine(), graph.log.fork("feed"));
        let trail = log.clone();
        let create = on_core(cx, async move {
            let create = engine.create_custom_feed(&form.submit_token, &prompt, &trail);
            tokio::time::timeout(CUSTOM_FEED_CREATE_TIMEOUT, async move { create.await.map(music_first) }).await
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = create.await;
            this.update(cx, |view, cx| {
                if view.generation != generation {
                    return;
                }
                view.custom_feed_submitting = false;
                view.loading_more = false;
                let failure = match result {
                    Some(Ok(Ok(page))) => {
                        view.with_created_feed(page, from_top);
                        None
                    }
                    Some(Ok(Err(error))) => {
                        let user_message = error.details.as_ref().and_then(|details| details.user_message.clone());
                        if user_message.is_some() {
                            log.warn("custom feed create refused", Some(&error));
                        } else {
                            capture_unless_environmental(&log, &error, "custom feed create failed");
                        }
                        Some(CustomFeedFailure { code: error.code, user_message })
                    }
                    Some(Err(_)) => {
                        let error = watchdog_error(CUSTOM_FEED_CREATE_TIMEOUT);
                        log.warn("custom feed create timed out", Some(&error));
                        Some(CustomFeedFailure { code: error.code, user_message: None })
                    }
                    None => {
                        let error = EngineError::site("R91300", "the core runtime stopped before the create answered");
                        log.warn("custom feed create failed", Some(&error));
                        Some(CustomFeedFailure { code: error.code, user_message: None })
                    }
                };
                if failure.is_some() {
                    view.custom_feed_failure = failure;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn with_created_feed(&mut self, page: YtFeedPage, load: u64) {
        let inserted = page.inserted_chip.clone().map(|chip| YtChip { selected: true, ..chip });
        let mut chips: Vec<YtChip> =
            self.page.chips.iter().map(|chip| YtChip { selected: false, ..chip.clone() }).collect();
        if let Some(inserted) = inserted.clone() {
            let index = page.inserted_chip_index.unwrap_or(0).clamp(0, chips.len() as i32) as usize;
            chips.insert(index, inserted);
        }
        let remark = !page.chips.is_empty() && !page.chips.iter().any(|chip| chip.selected);
        self.page.chips = chips;
        self.replace(page, true, load);
        if let Some(token) = inserted.and_then(|chip| chip.token).filter(|_| remark) {
            for chip in &mut self.page.chips {
                chip.selected = chip.token.as_deref() == Some(token.as_str());
            }
        }
    }

    /// Deletes a saved custom feed ([`YtChip::delete_token`]): its chip leaves the row and Home
    /// reloads its default feed; a failure keeps everything and says why.
    fn delete_custom_feed(&mut self, chip: YtChip, window: &mut Window, cx: &mut Context<Self>) {
        if !self.source.supports_custom_feeds() || !matches!(self.phase, Phase::Ready) || self.custom_feed_deleting {
            return;
        }
        let Some(token) = chip.delete_token.clone() else { return };
        self.custom_feed_deleting = true;
        cx.notify();
        let graph = cx.global::<AppGraph>();
        let (engine, log) = (graph.engine(), graph.log.fork("feed"));
        let (trail, request_token) = (log.clone(), token.clone());
        let delete = on_core(cx, async move {
            tokio::time::timeout(CUSTOM_FEED_DELETE_TIMEOUT, engine.delete_custom_feed(&request_token, &trail)).await
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = delete.await;
            this.update_in(cx, |view, window, cx| {
                let error = match result {
                    Some(Ok(Ok(()))) => {
                        view.delete_settled(&token, true);
                        window.push_notification(tf(Str::CustomFeedDeleted, &[&chip.title]), cx);
                        view.refresh(window, cx);
                        return;
                    }
                    Some(Ok(Err(error))) => {
                        capture_unless_environmental(&log, &error, "custom feed delete failed");
                        error
                    }
                    Some(Err(_)) => {
                        let error = watchdog_error(CUSTOM_FEED_DELETE_TIMEOUT);
                        log.warn("custom feed delete timed out", Some(&error));
                        error
                    }
                    None => {
                        let error = EngineError::site("R91301", "the core runtime stopped before the delete answered");
                        log.warn("custom feed delete failed", Some(&error));
                        error
                    }
                };
                view.delete_settled(&token, false);
                window.push_notification(error_text(&error), cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A deleted feed that was showing hands the selection to the row's token-less chip ("All", the
    /// default feed the reload brings back).
    fn delete_settled(&mut self, token: &str, deleted: bool) {
        self.custom_feed_deleting = false;
        if !deleted || !matches!(self.phase, Phase::Ready) {
            return;
        }
        let deletes = |chip: &YtChip| chip.delete_token.as_deref() == Some(token);
        let was_showing = self.page.chips.iter().any(|chip| chip.selected && deletes(chip));
        self.page.chips.retain(|chip| !deletes(chip));
        if was_showing {
            for chip in &mut self.page.chips {
                chip.selected = chip.token.is_none() && !chip.creates_feed;
            }
        }
    }

    /// The prompt's field, kept on what [`Self::custom_feed_prompt`] holds.
    fn custom_feed_field(
        &mut self,
        hint: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        let input = self.custom_feed_input.get_or_insert_with(|| {
            let state = cx.new(|cx| {
                TextareaState::new(window, cx).placeholder(hint.clone()).auto_grow(1, CUSTOM_FEED_PROMPT_ROWS)
            });
            let changes = cx.subscribe_in(&state, window, |view, state, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let typed = state.read(cx).value().to_string();
                view.update_custom_feed_prompt(&typed);
                let kept = view.custom_feed_prompt.clone();
                if kept != typed {
                    state.update(cx, |state, cx| {
                        let mut caret = state.cursor().min(kept.len());
                        while !kept.is_char_boundary(caret) {
                            caret -= 1;
                        }
                        state.set_value(kept.clone(), window, cx);
                        state.set_selected_range(caret..caret, cx);
                    });
                }
                if let Some(input) = &mut view.custom_feed_input {
                    input.shown = kept;
                }
                cx.notify();
            });
            CustomFeedInput { state, hint: hint.clone(), shown: String::new(), _changes: changes }
        });
        let stale_hint = input.hint != *hint;
        let stale_prompt = input.shown != self.custom_feed_prompt;
        if stale_hint || stale_prompt {
            input.hint = hint.clone();
            input.shown = self.custom_feed_prompt.clone();
            let prompt = self.custom_feed_prompt.clone();
            input.state.update(cx, |state, cx| {
                if stale_hint {
                    state.set_placeholder(hint.clone(), window, cx);
                }
                if stale_prompt {
                    let end = prompt.len();
                    state.set_value(prompt, window, cx);
                    state.set_selected_range(end..end, cx);
                }
            });
        }
        input.state.clone()
    }

    /// The "+ Custom feed" chip's page: YouTube's form for describing a feed, its example prompts
    /// (each adds to the prompt) and the submit, which then waits on the feed being built.
    fn render_custom_feed_form(
        &mut self,
        form: &YtCustomFeedForm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let hint =
            SharedString::from(form.placeholder.clone().unwrap_or_else(|| t(Str::CustomFeedPromptHint).to_owned()));
        let input = self.custom_feed_field(&hint, window, cx);
        let submitting = self.custom_feed_submitting;
        let failure = self.custom_feed_failure.as_ref().map(custom_feed_failure_text);
        let field = Textarea::new(&input)
            .aria_label(hint)
            .disabled(submitting)
            .when(failure.is_some(), |field| field.border_color(theme.danger));
        let supporting = match failure {
            Some(text) => alert("custom-feed-failure", text).text_color(theme.danger),
            None => {
                let count = self.custom_feed_prompt.encode_utf16().count();
                label("custom-feed-count", format!("{count}/{CUSTOM_FEED_PROMPT_MAX}"))
                    .text_color(theme.muted_foreground)
            }
        }
        .text_xs();
        let arrow =
            if ym_i18n::is_rtl() { MaterialIcon::SubdirectoryArrowLeft } else { MaterialIcon::SubdirectoryArrowRight };
        let suggestions = form.suggestions.iter().enumerate().map(|(offset, suggestion)| {
            let picked = suggestion.clone();
            let row = div()
                .id(("custom-feed-suggestion", offset))
                .role(Role::Button)
                .aria_label(suggestion.clone())
                .flex()
                .gap_2()
                .py_2()
                .rounded(px(8.))
                .when(!submitting, |row| {
                    row.cursor_pointer().hover(|style| style.bg(theme.primary.opacity(HOVER_ALPHA))).on_click(
                        cx.listener(move |view, _, _, cx| {
                            view.append_custom_feed_suggestion(&picked);
                            cx.notify();
                        }),
                    )
                })
                .child(Icon::new(arrow).size(px(18.)).flex_shrink_0().text_color(theme.muted_foreground))
                .child(
                    div().flex_1().min_w_0().text_size(px(14.)).text_color(theme.foreground).child(suggestion.clone()),
                );
            self.custom_feed_stops.item(CUSTOM_FEED_SUGGESTION + offset, row, cx)
        });
        let suggestions: Vec<_> = suggestions.collect();
        let action =
            if submitting {
                let pending = form.pending_message.clone().unwrap_or_else(|| t(Str::CustomFeedBuilding).to_owned());
                h_flex().gap_2().items_center().child(Spinner::new()).child(
                    announced("custom-feed-pending", pending).text_size(px(14.)).text_color(theme.muted_foreground),
                )
            } else {
                let blank = self.custom_feed_prompt.trim().is_empty();
                let create = Button::new("custom-feed-create")
                    .primary()
                    .h(px(40.))
                    .px_6()
                    .rounded_full()
                    .label(t(Str::CustomFeedCreate))
                    .disabled(blank)
                    .on_click(cx.listener(|view, _, window, cx| view.create_custom_feed(window, cx)));
                h_flex().child(self.custom_feed_stops.button(CUSTOM_FEED_CREATE, create, cx))
            };
        let title = form.title.clone().unwrap_or_else(|| t(Str::CustomFeedTitle).to_owned());
        let field_handle = input.focus_handle(cx);
        div()
            .w_full()
            .flex()
            .justify_center()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(FORM_MAX_WIDTH))
                    .px(px(COMPACT_MARGIN))
                    .py_4()
                    .gap_4()
                    .child(
                        heading("custom-feed-title", 2, title)
                            .text_size(px(18.))
                            .font_semibold()
                            .text_color(theme.foreground),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .child(self.custom_feed_stops.field(CUSTOM_FEED_FIELD, &field_handle, field, cx))
                            .child(supporting),
                    )
                    .when(!suggestions.is_empty(), |pane| pane.child(v_flex().children(suggestions)))
                    .child(action)
                    .when_some(form.disclaimer.clone(), |pane, disclaimer| {
                        pane.child(
                            label("custom-feed-disclaimer", disclaimer).text_xs().text_color(theme.muted_foreground),
                        )
                    }),
            )
            .into_any_element()
    }

    /// The selected saved custom feed's ⋮, whose one item asks to delete it.
    fn chip_more_button(&self, index: usize, chip: YtChip, cx: &mut Context<Self>) -> Div {
        let glyph = Icon::new(MaterialIcon::MoreVert).text_color(cx.theme().primary_foreground);
        let more = sized_action_icon(("chip-more", index), glyph, t(Str::CdMore), CHIP_ICON, CHIP_MORE_HIT)
            .m(px(-(CHIP_MORE_HIT - CHIP_ICON) / 2.));
        let view = cx.entity().downgrade();
        let more =
            self.chips.menu_button(index, more, cx).dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                let (view, chip) = (view.clone(), chip.clone());
                menu.item(PopupMenuItem::new(t(Str::CustomFeedDelete)).on_click(move |_, window, cx| {
                    let (view, chip) = (view.clone(), chip.clone());
                    ConfirmDialog::new(
                        t(Str::CustomFeedDeleteTitle),
                        t(Str::CustomFeedDeleteMessage),
                        t(Str::CustomFeedDelete),
                    )
                    .destructive()
                    .open(window, cx, move |window, cx| {
                        let chip = chip.clone();
                        view.update(cx, |view, cx| view.delete_custom_feed(chip, window, cx)).ok();
                    });
                }))
            });
        // A press on the ⋮ is its own: the chip around it must not reload its feed too.
        div().flex_shrink_0().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(more)
    }
}

/// A network failure is the user's environment, worth a warning; anything else is captured.
pub(crate) fn capture_unless_environmental(log: &Logger, error: &EngineError, message: &str) {
    if error.kind == ErrorKind::Network {
        log.warn(message, Some(error));
    } else {
        log.capture_error(message, error);
    }
}

/// What the user sees for a failure: a localized category, the server's own message, or the
/// generic message with the code to report.
pub fn error_text(error: &EngineError) -> String {
    match error.kind {
        ErrorKind::Network => t(Str::ErrorNetwork).to_owned(),
        _ => match error.details.as_ref().and_then(|details| details.user_message.clone()) {
            Some(message) => format!("{message} ({})", error.code),
            None => tf(Str::ErrorGeneric, &[&error.code]),
        },
    }
}

fn section_title(header: &YtSectionHeader) -> Option<String> {
    let localized = header.title_key.as_deref().and_then(|key| {
        Some(match key {
            "trending_music_videos" => Str::ChartTrendingMusicVideos,
            "top_songs" => Str::ChartTopSongs,
            "top_songs_daily" => Str::ChartTopSongsDaily,
            "top_songs_weekly" => Str::ChartTopSongsWeekly,
            "top_music_videos" => Str::ChartTopMusicVideos,
            "top_music_videos_daily" => Str::ChartTopMusicVideosDaily,
            "top_music_videos_weekly" => Str::ChartTopMusicVideosWeekly,
            "top_songs_on_shorts" => Str::ChartTopSongsOnShorts,
            "top_songs_on_shorts_daily" => Str::ChartTopSongsOnShortsDaily,
            "top_songs_on_shorts_weekly" => Str::ChartTopSongsOnShortsWeekly,
            "subscribed_channels" => Str::SectionSubscribedChannels,
            _ => return None,
        })
    });
    localized.map(|key| t(key).to_owned()).or_else(|| header.title.clone())
}

fn centered(content: impl IntoElement) -> Div {
    div().size_full().flex().items_center().justify_center().child(content)
}

impl FeedView {
    fn render_header(&self, header: &YtPageHeader, cx: &mut Context<Self>) -> AnyElement {
        match self.header_kind() {
            HeaderKind::Playlist => self.render_playlist_header(header, cx),
            HeaderKind::Channel => self.render_channel_header(header, cx),
            HeaderKind::Category => self.render_category_bar(cx),
            HeaderKind::Generic => self.render_generic_header(header, cx),
        }
    }

    /// Title and meta, then save · share ... the shuffle circle, over an inset divider.
    fn render_playlist_header(&self, header: &YtPageHeader, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let meta = [header.subtitle_line1.clone(), header.subtitle_line2.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        let share = self.share_page();
        let has_videos = self.page.sections.iter().any(|section| section.items.iter().any(|item| item.kind == "video"));
        let mut actions = h_flex().px_4().py_2().gap_4().items_center();
        if let Some(saved) = header.saved.filter(|_| header.save_playlist_id.is_some()) {
            let label = t(if saved { Str::CdRemovePlaylistFromLibrary } else { Str::CdSavePlaylist });
            actions = actions.child(if self.header_busy {
                Spinner::new().into_any_element()
            } else {
                let save = action_icon(
                    "playlist-save",
                    auto_mirrored(if saved { MaterialIcon::PlaylistAddCheck } else { MaterialIcon::PlaylistAdd }),
                    label,
                )
                .selected(saved)
                .on_click(cx.listener(|view, _, window, cx| view.toggle_saved(window, cx)));
                self.actions.button(ACTION_SAVE, save, cx).into_any_element()
            });
        }
        let share = action_icon("playlist-share", MaterialIcon::ShareOutlined, t(Str::CdShare))
            .disabled(share.is_none())
            .on_click(move |_, window, cx| {
                if let Some(link) = share.clone() {
                    cx.write_to_clipboard(ClipboardItem::new_string(link));
                    window.push_notification(t(Str::LinkCopied), cx);
                }
            });
        actions = actions.child(self.actions.button(ACTION_SHARE, share, cx));
        let download = action_icon("playlist-download", MaterialIcon::FileDownloadOutlined, t(Str::CdDownload))
            .disabled(!has_videos)
            .on_click(cx.listener(|view, _, window, cx| {
                view.open_playlist_dialog(false, window, cx);
            }));
        actions = actions.child(self.actions.button(ACTION_DOWNLOAD, download, cx));
        let local = action_icon("playlist-local", MaterialIcon::LibraryAddOutlined, t(Str::LocalPlaylistCreate))
            .disabled(!has_videos)
            .on_click(cx.listener(|view, _, window, cx| {
                view.open_playlist_dialog(true, window, cx);
            }));
        actions = actions.child(self.actions.button(ACTION_LOCAL, local, cx));
        if has_videos && StationCreator::current(cx).is_some() {
            let station = action_icon("playlist-station", MaterialIcon::SensorsOutlined, t(Str::YmixCreateStation))
                .on_click(cx.listener(|view, _, window, cx| view.create_station(window, cx)));
            actions = actions.child(self.actions.button(ACTION_STATION, station, cx));
        }
        actions = actions.child(div().flex_1()).child(
            self.actions
                .item(
                    ACTION_SHUFFLE,
                    div().id("playlist-shuffle").role(Role::Button).aria_label(t(Str::ShuffleAll)),
                    cx,
                )
                .size(px(46.))
                .flex_shrink_0()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.primary)
                .text_color(theme.primary_foreground)
                .when(has_videos, |circle| circle.cursor_pointer())
                .when(!has_videos, |circle| circle.opacity(0.5))
                .child(Icon::new(MaterialIcon::Shuffle).size(px(20.)))
                .on_click(cx.listener(|view, _, _, cx| view.play_all(true, cx))),
        );
        v_flex()
            .child(
                v_flex()
                    .px_4()
                    .pt_2()
                    .gap_1()
                    .when_some(header.title.clone(), |column, title| {
                        column.child(div().text_xl().font_semibold().child(title))
                    })
                    .when(!meta.is_empty(), |column| {
                        column.child(div().text_sm().text_color(theme.muted_foreground).child(meta))
                    }),
            )
            .child(actions)
            .child(div().mx_4().mb_2().h(px(1.)).bg(cx.global::<StackTones>().near))
            .into_any_element()
    }

    /// The banner (when there is one), then avatar, name, meta and Subscribe.
    fn render_channel_header(&self, header: &YtPageHeader, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let avatar = thumb_request_sources(&header.thumbs);
        let banner = thumb_request_sources(&header.banner);
        let meta = [header.subtitle_line1.clone(), header.subtitle_line2.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        let subscribe = header.subscribed.filter(|_| header.channel_id.is_some()).map(|subscribed| {
            let label = t(if subscribed { Str::Subscribed } else { Str::Subscribe });
            let pill = Button::new("subscribe").rounded_full().label(label).busy(self.header_busy);
            let pill = if subscribed { pill.outline() } else { pill.primary() };
            let pill = pill.on_click(cx.listener(|view, _, window, cx| view.toggle_subscribed(window, cx)));
            self.actions.button(ACTION_SUBSCRIBE, pill, cx)
        });
        v_flex()
            .when_some(banner, |column, request| {
                column.child(
                    div()
                        .mx_4()
                        .mt_2()
                        .h(px(96.))
                        .rounded(px(12.))
                        .overflow_hidden()
                        .bg(theme.secondary)
                        .child(async_image_of(Some(request)).size_full().rounded(px(12.)).object_fit(ObjectFit::Cover)),
                )
            })
            .child(
                h_flex()
                    .px_4()
                    .py_2()
                    .gap_4()
                    .items_center()
                    .when_some(avatar, |row, request| {
                        row.child(
                            async_image_of(Some(request))
                                .size(px(64.))
                                .rounded_full()
                                .object_fit(ObjectFit::Cover)
                                .flex_shrink_0(),
                        )
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .when_some(header.title.clone(), |column, title| {
                                column.child(div().font_semibold().truncate().child(title))
                            })
                            .when(!meta.is_empty(), |column| {
                                column.child(
                                    div()
                                        .pt(px(2.))
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .truncate()
                                        .child(meta),
                                )
                            }),
                    )
                    .children(subscribe),
            )
            .into_any_element()
    }

    /// Play all (filled) and Shuffle all (outlined) pills.
    fn render_category_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .px_4()
            .py_2()
            .gap_2()
            .child(
                self.actions.button(
                    ACTION_PLAY_ALL,
                    Button::new("play-all")
                        .primary()
                        .rounded_full()
                        .icon(MaterialIcon::PlayArrow)
                        .label(t(Str::PlayAll))
                        .on_click(cx.listener(|view, _, _, cx| view.play_all(false, cx))),
                    cx,
                ),
            )
            .child(
                self.actions.button(
                    ACTION_SHUFFLE_ALL,
                    Button::new("shuffle-all")
                        .outline()
                        .rounded_full()
                        .icon(MaterialIcon::Shuffle)
                        .label(t(Str::ShuffleAll))
                        .on_click(cx.listener(|view, _, _, cx| view.play_all(true, cx))),
                    cx,
                ),
            )
            .into_any_element()
    }

    fn render_generic_header(&self, header: &YtPageHeader, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let avatar = thumb_request_sources(&header.thumbs);
        h_flex()
            .px_4()
            .pt_2()
            .gap_4()
            .pb_2()
            .when_some(avatar, |row, request| {
                row.child(
                    async_image_of(Some(request))
                        .size(px(88.))
                        .rounded_full()
                        .object_fit(ObjectFit::Cover)
                        .flex_shrink_0(),
                )
            })
            .child(
                v_flex()
                    .gap_1()
                    .min_w_0()
                    .when_some(header.title.clone(), |column, title| {
                        column.child(div().text_xl().font_semibold().child(title))
                    })
                    .when_some(header.subtitle_line1.clone(), |column, line| {
                        column.child(div().text_sm().text_color(theme.muted_foreground).child(line))
                    })
                    .when_some(header.subtitle_line2.clone(), |column, line| {
                        column.child(div().text_sm().text_color(theme.muted_foreground).child(line))
                    }),
            )
            .into_any_element()
    }
}

/// Grid and list geometry for a feed this wide (measured as if the rail were expanded).
#[derive(Clone, Copy)]
struct Bands {
    columns: usize,
    margin: f32,
    gutter: f32,
    /// List thumbnails: square below 320 wide, 16:9 below [`GRID_MIN`].
    square: bool,
}

/// The narrowest a grid card may render; the column count is however many of these fit.
const CARD_MIN: f32 = 270.;
const COMPACT_MARGIN: f32 = 16.;
const COMPACT_GUTTER: f32 = 8.;
/// Where the grid starts: two [`CARD_MIN`] cards fit at the compact margin and gutter.
const GRID_MIN: f32 = 2. * CARD_MIN + COMPACT_GUTTER + 2. * COMPACT_MARGIN;
/// The sort menu, after any chip.
const CHIPS_SORT: usize = 63;
/// The page header's buttons, the empty state's and the failed Show more's text and buttons, as
/// focus stops.
const ACTION_SAVE: usize = 0;
const ACTION_SHARE: usize = 1;
const ACTION_DOWNLOAD: usize = 2;
const ACTION_LOCAL: usize = 3;
const ACTION_SHUFFLE: usize = 4;
const ACTION_SUBSCRIBE: usize = 5;
const ACTION_PLAY_ALL: usize = 6;
const ACTION_SHUFFLE_ALL: usize = 7;
const ACTION_RELOAD: usize = 8;
const ACTION_SEARCH: usize = 9;
const ACTION_RETRY_MORE: usize = 10;
const ACTION_STATION: usize = 11;
/// The page's Show more, after any chip.
const CHIPS_SHOW_MORE: usize = 64;
/// A grid card ⋮'s hit circle; its end overhangs into the card inset to bring the glyph to the edge.
const GRID_MENU_HIT: f32 = 32.;
const ROW_GAP: f32 = 16.;
const FEED_ROW_ESTIMATE: f32 = 112.;
const CAROUSEL_CELL: f32 = 80.;

impl Bands {
    fn for_width(width: f32) -> Self {
        let (margin, gutter) = if width >= 840. { (24., 16.) } else { (COMPACT_MARGIN, COMPACT_GUTTER) };
        let columns = if width < GRID_MIN {
            1
        } else {
            (((width - 2. * margin + gutter) / (CARD_MIN + gutter)).floor() as usize).max(2)
        };
        Self { columns, margin, gutter, square: width < 320. }
    }

    fn inset(&self) -> f32 {
        self.gutter / 2.
    }
}

/// The feed's width as the JVM app measures it: the window, less the expanded rail in rail mode.
pub fn feed_width(window: &Window) -> f32 {
    let viewport = window.viewport_size();
    let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
    if width >= 750. && height >= 480. { width - 280. } else { width }
}

/// What a screen reader says for a card or row.
fn item_label(item: &YtFeedItem, downloaded: bool) -> String {
    let kind = match item.kind.as_str() {
        "playlist" if item.album => t(Str::A11yKindAlbum),
        "playlist" => t(Str::A11yKindPlaylist),
        "channel" => t(Str::A11yKindChannel),
        _ if item.live => t(Str::A11yKindLive),
        _ if item.music_video => t(Str::A11yKindMusicVideo),
        _ => t(Str::A11yKindVideo),
    };
    [
        Some(item.title.clone()),
        item.subtitle_line1.clone(),
        item.subtitle_line2.clone(),
        item.duration.clone(),
        Some(kind.to_owned()),
        downloaded.then(|| t(Str::A11yDownloaded).to_owned()),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(", ")
}

fn subtitle(item: &YtFeedItem) -> Option<String> {
    let parts: Vec<String> = [item.subtitle_line1.clone(), item.subtitle_line2.clone()].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn badge(item: &YtFeedItem) -> Option<String> {
    if item.live {
        return Some(t(Str::BadgeLive).to_owned());
    }
    match item.kind.as_str() {
        "playlist" => item.item_count.clone(),
        _ => item.duration.clone(),
    }
}

/// The two card edges peeking up-right behind a `width` × `height` playlist list thumbnail, each
/// shifted by its offset and shrunk on every side (JVM `drawPlaylistStack`).
pub(crate) fn playlist_stack(width: f32, height: f32, tones: StackTones) -> [Div; 2] {
    let layer = |offset: f32, shrink: f32, color: Hsla| {
        div()
            .absolute()
            .left(px(offset + shrink))
            .top(px(shrink - offset))
            .w(px(width - 2. * shrink))
            .h(px(height - 2. * shrink))
            .rounded(px(6.))
            .bg(color)
    };
    [layer(8., 2., tones.far), layer(4., 1., tones.near)]
}

/// The next card's edge over a playlist grid thumbnail, 4 tall in the card's top inset (JVM
/// `FeedGridCard`); its lower half hides under the art.
pub(crate) fn playlist_tab(color: Hsla) -> Div {
    // Compose scales the tab's 6dp top corners down to its 4dp height.
    div().absolute().top(px(-4.)).left(px(6.)).right(px(6.)).h(px(8.)).rounded_t(px(4.)).bg(color)
}

impl FeedView {
    fn downloaded(&self, item: &YtFeedItem, cx: &App) -> bool {
        item.kind == "video" && self.offline.read(cx).contains(&item.id)
    }

    fn more_button(&self, menu: &ItemMenu, key: (&'static str, usize), hit: f32, cx: &mut Context<Self>) -> AnyElement {
        let glyph = Icon::new(MaterialIcon::MoreVert).text_color(cx.theme().muted_foreground);
        let more = sized_action_icon(key, glyph, t(Str::CdMore), ICON, hit);
        menu.dropdown(self.focus.menu_button(key.1, more, cx), Anchor::TopRight).into_any_element()
    }

    fn item_menu(&self, item: &YtFeedItem, cx: &mut Context<Self>) -> ItemMenu {
        let view = cx.entity().downgrade();
        let target = item.clone();
        let top_tracks = matches!(self.source, FeedSource::TopTracks);
        let downloaded = self.downloaded(item, cx);
        let signed_in = crate::account::AccountController::global(cx).read(cx).signed_in;
        let channel_id = (item.kind == "channel" && signed_in)
            .then(|| item.channel_id.clone().unwrap_or_else(|| item.id.clone()))
            .filter(|id| !id.is_empty());
        ItemMenu::new(move |mut menu, _, cx| {
            let video = target.kind == "video";
            let queue_locked = crate::ymix_live::live_following(cx);
            let mut actions: Vec<(Str, MenuAction)> = Vec::new();
            if video {
                actions.push((Str::MenuPlaySingle, MenuAction::PlaySingle));
                actions.push((Str::MenuStartRadio, MenuAction::Feed(FeedAction::Radio)));
                if !queue_locked {
                    actions.push((Str::QueueNext, MenuAction::Feed(FeedAction::QueueNext)));
                    actions.push((Str::QueueLast, MenuAction::Feed(FeedAction::QueueLast)));
                }
                if !target.live {
                    actions.push((Str::DownloadTitle, MenuAction::Feed(FeedAction::Download)));
                }
                actions.push((Str::CdAddToPlaylist, MenuAction::AddToPlaylist));
            }
            if target.remove_token.is_some() {
                actions.push((Str::MenuRemoveFromPlaylist, MenuAction::RemoveFromPlaylist));
            }
            if target.history_remove_token.is_some() {
                actions.push((Str::MenuRemoveFromWatchHistory, MenuAction::RemoveFromWatchHistory));
            }
            if channel_id.is_some() {
                actions.push((Str::Subscribe, MenuAction::Subscribe(true)));
                actions.push((Str::Unsubscribe, MenuAction::Subscribe(false)));
            }
            if share_link(&target).is_some() {
                actions.push((Str::CdShare, MenuAction::Share));
            }
            if video && top_tracks {
                actions.push((Str::MenuRemove, MenuAction::RemoveFromTop));
            }
            for (label, action) in actions {
                let (view, item) = (view.clone(), target.clone());
                menu = menu.item(PopupMenuItem::new(t(label)).on_click(move |_, window, cx| {
                    let item = item.clone();
                    view.update(cx, |view, cx| view.menu_action(item, action, window, cx)).ok();
                }));
            }
            // Kept last: quickest to reach with a screen reader (#340).
            if video && !target.live {
                let item = target.clone();
                let label = tf(Str::QuickDownloadMenu, &[&saved_preset(cx).short_label()]);
                menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    crate::quick_download::launch(DownloadTarget::from_feed(&item), window, cx);
                }));
            }
            if video && downloaded {
                let video_id = target.id.clone();
                menu = menu.separator().label(t(Str::SectionLibrary)).item(
                    PopupMenuItem::new(t(Str::CdAddToPlaylist)).on_click(move |_, window, cx| {
                        crate::library_playlist::AddToLocalPlaylist::open(vec![video_id.clone()], None, window, cx);
                    }),
                );
            }
            menu
        })
    }

    /// Takes the item off the viewer's own playlist, then off this page.
    fn remove_from_playlist(&mut self, item: YtFeedItem, window: &mut Window, cx: &mut Context<Self>) {
        let Some(token) = item.remove_token.clone() else { return };
        let graph = cx.global::<AppGraph>();
        let (engine, log) = (graph.engine(), graph.log.fork("yt-playlist"));
        let request = on_core(cx, async move { engine.remove_from_playlist(&token, &log).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = request.await;
            this.update_in(cx, |view, window, cx| {
                match result {
                    Some(Ok(())) => {
                        view.remove_items(|listed| listed.remove_token == item.remove_token, window, cx);
                        window.push_notification(t(Str::YtPlaylistRemovedVideo), cx);
                    }
                    Some(Err(error)) => window.push_notification(error_text(&error), cx),
                    None => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn menu_action(&mut self, item: YtFeedItem, action: MenuAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            MenuAction::PlaySingle => cx.emit(Play {
                item: item.clone(),
                queue: Some(vec![item]),
                shuffle: false,
                playlist: None,
                playlist_total: None,
            }),
            MenuAction::Feed(action) => cx.emit(ItemAction { item, action }),
            MenuAction::Share => {
                if let Some(link) = share_link(&item) {
                    cx.write_to_clipboard(ClipboardItem::new_string(link));
                    window.push_notification(t(Str::LinkCopied), cx);
                }
            }
            MenuAction::AddToPlaylist => crate::yt_playlist::AddToPlaylist::open(item.id, window, cx),
            MenuAction::RemoveFromPlaylist => self.remove_from_playlist(item, window, cx),
            MenuAction::RemoveFromWatchHistory => {
                crate::watch_history::remove_from_watch_history(item, window, cx);
            }
            MenuAction::Subscribe(subscribe) => {
                let channel_id = item.channel_id.clone().unwrap_or(item.id);
                self.subscribe_channel(channel_id, subscribe, window, cx);
            }
            MenuAction::RemoveFromTop => {
                let history = cx.global::<AppGraph>().history.clone();
                let id = item.id.clone();
                let removed =
                    on_core(cx, async move { tokio::task::spawn_blocking(move || history.delete_youtube(&id)).await });
                cx.spawn(async move |this, cx| {
                    if let Some(Ok(Err(error))) = removed.await {
                        this.update(cx, |_, cx| {
                            cx.global::<AppGraph>().log.warn("top track removal failed", Some(&error))
                        })
                        .ok();
                    }
                    this.update(cx, |view, cx| view.reload(cx)).ok();
                })
                .detach();
            }
        }
    }

    /// The `position`th item of its section's list, `id.1` its index on the page.
    fn clickable(
        &self,
        id: (&'static str, usize),
        position: usize,
        item: &YtFeedItem,
        queue: Option<std::rc::Rc<Vec<YtFeedItem>>>,
        row: Option<ScrollHandle>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let clicked = item.clone();
        let theme = cx.theme();
        let element = list_item(div().id(id), position)
            .aria_label(item_label(item, self.downloaded(item, cx)))
            .cursor_pointer()
            .rounded(px(12.))
            .hover(|style| style.bg(theme.primary.opacity(HOVER_ALPHA)))
            .on_click(cx.listener(move |view, _, _, cx| {
                let queue =
                    queue.as_ref().map(|items| items.iter().filter(|item| item.kind == "video").cloned().collect());
                view.open_item(&clicked, queue, cx)
            }));
        self.focus.item_in(id.1, element, row, cx)
    }

    /// A grid card: 16:9 thumbnail on top, title and subtitle below with the ⋮ menu beside them;
    /// a channel is a centered avatar instead.
    fn render_card(
        &self,
        item: &YtFeedItem,
        index: usize,
        position: usize,
        bands: Bands,
        queue: Option<std::rc::Rc<Vec<YtFeedItem>>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let hit = if item.kind == "channel" { HIT } else { GRID_MENU_HIT };
        let menu = self.item_menu(item, cx);
        let more = self.more_button(&menu, ("card-more", index), hit, cx);
        let card = self
            .clickable(("feed-card", index), position, item, queue, None, cx)
            .flex_1()
            .min_w_0()
            .p(px(bands.inset()));
        if item.kind == "channel" {
            let card = card
                .relative()
                .child(
                    v_flex()
                        .items_center()
                        .gap_1()
                        .child(div().size(px(76.)).rounded_full().overflow_hidden().bg(theme.secondary).when_some(
                            thumb_request_sources(&item.thumbs),
                            |frame, request| {
                                frame.child(
                                    async_image_of(Some(request))
                                        .size_full()
                                        .rounded_full()
                                        .object_fit(ObjectFit::Cover),
                                )
                            },
                        ))
                        .child(div().pt_1().text_sm().font_medium().truncate().child(item.title.clone()))
                        .when_some(subtitle(item), |column, line| {
                            column.child(div().text_xs().text_color(theme.muted_foreground).truncate().child(line))
                        }),
                )
                .child(div().absolute().top_0().right_0().child(more));
            return on_right_click(card, Some(&menu)).into_any_element();
        }
        let stack_tab = (item.kind == "playlist").then(|| cx.global::<StackTones>().tab);
        let thumbnail = div()
            .relative()
            .w_full()
            .aspect_ratio(16. / 9.)
            .rounded(px(5.))
            .overflow_hidden()
            .bg(theme.secondary)
            .when_some(thumb_request_sources(&item.thumbs), |frame, request| {
                frame.child(async_image_of(Some(request)).size_full().rounded(px(5.)).object_fit(ObjectFit::Cover))
            })
            .when(self.downloaded(item, cx), |frame| frame.child(offline_mark(theme.primary, 5.)))
            .when_some(badge(item), |frame, text| {
                frame.child(
                    div()
                        .absolute()
                        .bottom_1()
                        .right_1()
                        .px(px(5.))
                        .py(px(2.))
                        .rounded(px(3.))
                        .bg(black().opacity(0.75))
                        .text_xs()
                        .font_semibold()
                        .text_color(white())
                        .child(text),
                )
            });
        let card = card
            .child(
                div()
                    .relative()
                    .w_full()
                    .when_some(stack_tab, |art, color| art.child(playlist_tab(color)))
                    .child(thumbnail),
            )
            .child(
                h_flex()
                    .pt_2()
                    .items_start()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(div().text_sm().font_medium().line_clamp(2).child(item.title.clone()))
                            .when_some(subtitle(item), |column, line| {
                                column.child(div().text_xs().text_color(theme.muted_foreground).truncate().child(line))
                            }),
                    )
                    .child({
                        let slot = div().mt(px(5.)).child(more);
                        if ym_i18n::is_rtl() { slot.ml(px(-bands.inset())) } else { slot.mr(px(-bands.inset())) }
                    }),
            );
        on_right_click(card, Some(&menu)).into_any_element()
    }

    /// A list row: thumbnail (square, 16:9, or a channel circle), then title and subtitle, ⋮ at the end.
    fn render_row(
        &self,
        item: &YtFeedItem,
        index: usize,
        position: usize,
        bands: Bands,
        queue: Option<std::rc::Rc<Vec<YtFeedItem>>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let menu = self.item_menu(item, cx);
        let more = self.more_button(&menu, ("row-more", index), HIT, cx);
        let (width, height, round) = match item.kind.as_str() {
            "channel" => (74., 74., true),
            _ if bands.square => (92., 92., false),
            _ => (160., 90., false),
        };
        let stack = (item.kind == "playlist").then(|| playlist_stack(width, height, *cx.global::<StackTones>()));
        let thumbnail = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme.secondary)
            .when(round, |frame| frame.rounded_full())
            .when(!round, |frame| frame.rounded(px(6.)))
            .when_some(thumb_request_sources(&item.thumbs), |frame, request| {
                let picture = async_image_of(Some(request)).size_full().object_fit(ObjectFit::Cover);
                frame.child(if round { picture.rounded_full() } else { picture.rounded(px(6.)) })
            })
            .when(self.downloaded(item, cx), |frame| frame.child(offline_mark(theme.primary, 6.)))
            .when_some(badge(item).filter(|_| !round), |frame, text| {
                frame.child(
                    div()
                        .absolute()
                        .bottom_1()
                        .right_1()
                        .px(px(5.))
                        .py(px(2.))
                        .rounded(px(3.))
                        .bg(black().opacity(0.75))
                        .text_xs()
                        .text_color(white())
                        .child(text),
                )
            });
        let row = self.clickable(("feed-row", index), position, item, queue, None, cx).child(
            h_flex()
                .pl_4()
                .pr_1()
                .py(px(10.))
                .gap_4()
                .items_start()
                .child(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .w(px(width))
                        .h(px(height))
                        .children(stack.into_iter().flatten())
                        .child(thumbnail),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_medium()
                                .line_clamp(if bands.square { 2 } else { 3 })
                                .child(item.title.clone()),
                        )
                        .when_some(subtitle(item), |column, line| {
                            column.child(div().text_xs().text_color(theme.muted_foreground).line_clamp(2).child(line))
                        }),
                )
                .child(more),
        );
        on_right_click(row, Some(&menu)).into_any_element()
    }

    /// Accent tick, optional avatar, title, count, then "View all" or the collapse chevron.
    fn render_section_header(
        &self,
        header: Option<&YtSectionHeader>,
        section_index: usize,
        collapsible: bool,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let title = header.and_then(section_title);
        let avatar = header.and_then(|header| thumb_request_sources(&header.icon_thumbs));
        let count = header.and_then(|header| header.count.clone());
        let cta = header.and_then(|header| header.cta_deeplink.clone().zip(header.cta_text.clone()));
        h_flex()
            .px_4()
            .pt_4()
            .pb_2()
            .gap_2()
            .items_center()
            .child(div().w(px(4.)).h(px(16.)).rounded_sm().bg(theme.primary))
            .when_some(avatar, |row, request| {
                row.child(async_image_of(Some(request)).size(px(26.)).rounded_full().object_fit(ObjectFit::Cover))
            })
            .child(
                match title.clone() {
                    Some(title) => heading(("section-title", section_index), 2, title),
                    None => div().id(("section-title", section_index)),
                }
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(16.5))
                .font_bold(),
            )
            .when_some(count, |row, count| row.child(div().text_sm().text_color(theme.muted_foreground).child(count)))
            .when_some(cta.filter(|_| !collapsible), |row, (link, label)| {
                let title = title.clone().map(SharedString::from);
                let button = Button::new(("cta", section_index))
                    .ghost()
                    .small()
                    .label(label)
                    .icon(auto_mirrored(MaterialIcon::KeyboardArrowRight))
                    .on_click(cx.listener(move |view, _, _, cx| view.open_link(&link, title.clone(), cx)));
                row.child(self.controls.button(section_index * 3, button, cx))
            })
            .when(collapsible, |row| {
                let chevron = Icon::new(MaterialIcon::KeyboardArrowDown)
                    .when(expanded, |chevron| chevron.rotate(percentage(0.5)))
                    .text_color(theme.muted_foreground);
                let label = t(if expanded { Str::CdCollapse } else { Str::CdExpand });
                let button = sized_action_icon(("collapse", section_index), chevron, label, 20., HIT)
                    .on_click(cx.listener(move |view, _, _, cx| view.toggle_section(section_index, cx)));
                row.child(self.controls.button(section_index * 3 + 1, button, cx))
            })
            .into_any_element()
    }

    /// An insert's focus stop, the `position`th item of its section's list and the page's `index`th stop, for the
    /// insert to fill.
    fn insert_stop(&self, index: usize, position: usize, cx: &App) -> Stateful<Div> {
        let theme = cx.theme();
        let element = list_item(div().id(("feed-insert", index)), position)
            .cursor_pointer()
            .rounded(px(12.))
            .hover(|style| style.bg(theme.primary.opacity(HOVER_ALPHA)));
        self.focus.item(index, element, cx)
    }

    fn new_rows(&self) -> LazyRows {
        LazyRows::new(self.scroll.clone(), FEED_ROW_ESTIMATE)
    }

    fn toggle_section(&mut self, section_index: usize, cx: &mut Context<Self>) {
        if !self.expanded.remove(&section_index) {
            self.expanded.insert(section_index);
        }
        cx.notify();
    }

    /// A section's Show more (N) / Show less: expanding focuses the first revealed item, collapsing
    /// keeps focus on the toggle and scrolls it back into view.
    fn toggle_more(
        &mut self,
        section_index: usize,
        first_revealed: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let expanding = !self.expanded.contains(&section_index);
        self.toggle_section(section_index, cx);
        if expanding {
            let placed = self.placed_inserts(Bands::for_width(feed_width(window)));
            self.follow_inserts(&placed, window, cx);
            window.focus(&self.focus.handle(stop_of(first_revealed, &placed), cx), cx);
        } else {
            self.controls.reveal(section_index * 3 + 2, cx);
        }
    }

    /// `first_item` is the page index of the section's first item; `placed`, the page's inserts.
    #[allow(clippy::too_many_arguments)]
    fn render_section(
        &self,
        section: &ym_engine::yt::YtSection,
        section_index: usize,
        first_item: usize,
        placed: &[(usize, FeedInsert)],
        bands: Bands,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let first_stop = stop_of(first_item, placed);
        let expanded = self.expanded.contains(&section_index);
        let title = section.header.as_ref().and_then(section_title).map(SharedString::from);
        let mut block = v_flex().w_full();
        if section_index > 0 {
            block = block.child(div().px_4().pt_4().child(div().h(px(1.)).w_full().bg(theme.border)));
        }
        if section.header.is_some() || section.collapsible {
            block = block.child(self.render_section_header(
                section.header.as_ref(),
                section_index,
                section.collapsible,
                expanded,
                cx,
            ));
        }
        let queue = (section.play_mode.as_deref() == Some("queue")).then(|| std::rc::Rc::new(section.items.clone()));
        let collapsed = collapsed_count(section, bands);
        let shown = self.shown_count(section, section_index, bands);
        match section.layout.as_str() {
            "tags" => {
                let stops = self.focus.list_stops(first_stop..first_stop + shown, window, cx);
                let mut pills = h_flex().id(("section-items", section_index)).flex_wrap().gap_2().px_4().py_1();
                for (offset, item) in section.items.iter().take(shown).enumerate() {
                    let link = item.url.clone();
                    let title = SharedString::from(item.title.clone());
                    let tag = Button::new(("tag", first_item + offset))
                        .small()
                        .outline()
                        .rounded_full()
                        .label(item.title.clone())
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if let Some(link) = &link {
                                view.open_link(link, Some(title.clone()), cx);
                            }
                        }));
                    pills = pills.child(self.focus.button(first_stop + offset, tag, cx));
                }
                if section.collapsible && section.items.len() > collapsed {
                    let label = if expanded {
                        t(Str::ShowLess).to_owned()
                    } else {
                        tf(Str::ShowMoreN, &[&(section.items.len() - collapsed)])
                    };
                    let more = Button::new(("tags-more", section_index))
                        .small()
                        .outline()
                        .rounded_full()
                        .label(label)
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.toggle_more(section_index, first_item + collapsed, window, cx)
                        }));
                    pills = pills.child(self.controls.button(section_index * 3 + 2, more, cx));
                }
                return block.child(stops.wrap(pills, title, cx)).into_any_element();
            }
            "carousel" => {
                let drag = self.carousel_drags.borrow_mut().entry(section_index).or_default().clone();
                let row_scroll = drag.scroll().clone();
                let stops = self.focus.list_stops(first_stop..first_stop + section.items.len(), window, cx);
                let cells = self
                    .carousel_rows
                    .borrow_mut()
                    .entry(section_index)
                    .or_insert_with(|| LazyRows::horizontal(row_scroll.clone(), CAROUSEL_CELL))
                    .clone();
                let cells = cells.render(section.items.len(), 4., stops.kept(), window, |offset| {
                    let item = &section.items[offset];
                    self.clickable(("carousel", first_stop + offset), offset, item, None, Some(row_scroll.clone()), cx)
                        .w(px(CAROUSEL_CELL))
                        .flex_shrink_0()
                        .p_1()
                        .child(
                            v_flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div().size(px(64.)).rounded_full().overflow_hidden().bg(theme.secondary).when_some(
                                        thumb_request_sources(&item.thumbs),
                                        |frame, request| {
                                            frame.child(
                                                async_image_of(Some(request))
                                                    .size_full()
                                                    .rounded_full()
                                                    .object_fit(ObjectFit::Cover),
                                            )
                                        },
                                    ),
                                )
                                .child(div().w_full().text_xs().text_center().truncate().child(item.title.clone())),
                        )
                        .into_any_element()
                });
                let row = h_flex()
                    .id(("carousel-scroll", section_index))
                    .track_scroll(&row_scroll)
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .px_3()
                    .child(cells);
                return block.child(drag.wrap(stops.wrap(row, title, cx))).into_any_element();
            }
            _ => {}
        }
        let entries = feed_entries(&section.items[..shown], first_item, placed);
        let stops = self.focus.list_stops(first_stop..first_stop + entries.len(), window, cx);
        let columns = bands.columns;
        let lines = entries.len().div_ceil(columns);
        let kept: Vec<usize> = stops.kept().into_iter().map(|position| position / columns).collect();
        let rows = self.section_rows.borrow_mut().entry(section_index).or_insert_with(|| self.new_rows()).clone();
        let inset = bands.inset();
        let list = rows
            .render(lines, 0., kept, window, |line| {
                if columns == 1 {
                    return match entries[line] {
                        FeedEntry::Item(item) => {
                            self.render_row(item, first_stop + line, line, bands, queue.clone(), cx)
                        }
                        FeedEntry::Inserted(insert) => {
                            (insert.row)(self.insert_stop(first_stop + line, line, cx), bands.square, cx)
                        }
                    };
                }
                let chunk = &entries[line * columns..((line + 1) * columns).min(entries.len())];
                let mut row = h_flex()
                    .w_full()
                    .items_start()
                    .px(px(bands.margin - inset))
                    .pb(px(ROW_GAP - 2. * inset))
                    .gap(px(bands.gutter - 2. * inset));
                for (offset, entry) in chunk.iter().enumerate() {
                    let position = line * columns + offset;
                    row = row.child(match entry {
                        FeedEntry::Item(item) => {
                            self.render_card(item, first_stop + position, position, bands, queue.clone(), cx)
                        }
                        FeedEntry::Inserted(insert) => {
                            let stop = self.insert_stop(first_stop + position, position, cx).flex_1().min_w_0();
                            (insert.card)(stop, inset, cx)
                        }
                    });
                }
                for _ in chunk.len()..columns {
                    row = row.child(div().flex_1().min_w_0());
                }
                row.into_any_element()
            })
            .id(("section-items", section_index));
        block = block.child(stops.wrap(list, title, cx));
        if section.collapsible && section.items.len() > collapsed {
            let label = if expanded {
                t(Str::ShowLess).to_owned()
            } else {
                tf(Str::ShowMoreN, &[&(section.items.len() - collapsed)])
            };
            let more = Button::new(("section-more", section_index))
                .outline()
                .rounded_full()
                .w_full()
                .label(label)
                .icon(
                    Icon::new(MaterialIcon::KeyboardArrowDown)
                        .when(expanded, |chevron| chevron.rotate(percentage(0.5))),
                )
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.toggle_more(section_index, first_item + collapsed, window, cx)
                }));
            block = block.child(
                div().px(px(bands.margin)).child(self.controls.button(section_index * 3 + 2, more, cx).w_full()),
            );
        }
        block.into_any_element()
    }
}

/// The focus stop of the page's `item`th item, past the inserts `placed` before it.
fn stop_of(item: usize, placed: &[(usize, FeedInsert)]) -> usize {
    item + placed.iter().take_while(|(after, _)| *after < item).count()
}

/// `items`, a section's shown ones from the page's `first_item`th, in order, each followed by the insert `placed`
/// after it.
fn feed_entries<'a>(
    items: &'a [YtFeedItem],
    first_item: usize,
    placed: &'a [(usize, FeedInsert)],
) -> Vec<FeedEntry<'a>> {
    let mut entries = Vec::with_capacity(items.len());
    for (offset, item) in items.iter().enumerate() {
        entries.push(FeedEntry::Item(item));
        if let Some((_, insert)) = placed.iter().find(|(after, _)| *after == first_item + offset) {
            entries.push(FeedEntry::Inserted(insert));
        }
    }
    entries
}

/// How many items a collapsible section shows collapsed: ten tags, or columns x rows, rows from the
/// engine's ladder or 4/3/2.
fn collapsed_count(section: &ym_engine::yt::YtSection, bands: Bands) -> usize {
    if section.layout == "tags" {
        return 10;
    }
    let ladder: Vec<usize> = if section.collapsed_rows.is_empty() {
        vec![4, 3, 2]
    } else {
        section.collapsed_rows.iter().map(|rows| (*rows).max(1) as usize).collect()
    };
    let rows = ladder.get(bands.columns - 1).or(ladder.last()).copied().unwrap_or(2);
    bands.columns * rows
}

impl FeedView {
    /// The JVM app's `EmptyState`: centred in the rest of the page, a picture, the source's own
    /// title, its message or this surface's, then Reload (Home leads with Search videos instead).
    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let (muted, ink) = (cx.theme().muted_foreground, cx.theme().foreground);
        let message = self.page.empty_message.clone().unwrap_or_else(|| self.source.empty_message().to_owned());
        // Material's filled / outlined button: a 40 px pill.
        let pill = |button: Button| button.h(px(40.)).px_6().rounded_full();
        let reload = pill(Button::new("empty-reload"))
            .label(t(Str::Reload))
            .on_click(cx.listener(|view, _, _, cx| view.reload(cx)));
        let actions = if self.source == FeedSource::Home {
            let search = pill(Button::new("empty-search"))
                .primary()
                .label(t(Str::SearchVideos))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(RequestSearch)));
            h_flex()
                .gap_2()
                .child(self.actions.button(ACTION_RELOAD, reload.outline().icon(MaterialIcon::Refresh), cx))
                .child(self.actions.button(ACTION_SEARCH, search, cx))
        } else {
            h_flex().child(self.actions.button(ACTION_RELOAD, reload.primary(), cx))
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .child(
                v_flex()
                    .items_center()
                    .gap_2()
                    .child(div().pb_1().child(Icon::new(MaterialIcon::InboxOutlined).size(px(52.)).text_color(muted)))
                    .when_some(self.page.empty_title.clone(), |empty, title| {
                        empty.child(
                            heading("empty-title", 2, title).text_base().font_semibold().text_color(ink).text_center(),
                        )
                    })
                    .child(
                        match &self.page.empty_title {
                            Some(title) => {
                                announced_as("empty-message", message.clone(), format!("{title}. {message}"))
                            }
                            None => announced("empty-message", message),
                        }
                        .text_center()
                        .text_color(muted),
                    )
                    .child(actions.pt_2()),
            )
            .into_any_element()
    }

    /// The server sort menu: the current order on the trigger, the options in a dropdown; picking
    /// one re-serves the feed through its token, keeping the page up like a chip.
    fn render_sort_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let options = self.page.sort.clone();
        let current = options.iter().find(|option| option.selected).or(options.first())?.title.clone();
        let busy = matches!(self.refiltering, Some(Refilter::Sort(_)));
        let view = cx.entity().downgrade();
        let trigger = Button::new("feed-sort")
            .outline()
            .small()
            .rounded_full()
            .when(!busy, |button| button.icon(auto_mirrored(MaterialIcon::Sort)))
            .label(current.clone())
            .busy(busy)
            .accessibility_label(format!("{}, {current}", t(Str::CdSort)))
            .track_focus(&self.chips.handle(CHIPS_SORT, cx))
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                let mut menu = crate::settings_view::sort_menu(menu);
                for (index, option) in options.iter().enumerate() {
                    let (view, token, selected) = (view.clone(), option.token.clone(), option.selected);
                    menu = menu.item(PopupMenuItem::new(option.title.clone()).checked(selected).on_click(
                        move |_, window, cx| {
                            if let Some(token) = token.clone().filter(|_| !selected) {
                                view.update(cx, |view, cx| view.refilter(Refilter::Sort(index), token, window, cx))
                                    .ok();
                            }
                        },
                    ));
                }
                menu
            });
        Some(self.chips.wrap(CHIPS_SORT, trigger, cx).into_any_element())
    }
}

#[derive(Clone, Copy)]
enum MenuAction {
    PlaySingle,
    Feed(FeedAction),
    Share,
    RemoveFromTop,
    AddToPlaylist,
    RemoveFromPlaylist,
    RemoveFromWatchHistory,
    Subscribe(bool),
}

fn share_link(item: &YtFeedItem) -> Option<String> {
    youtube_share_link(&item.kind, &item.id)
}

/// The JVM `rankMusicFirst`: YouTube Mixes (RD radios), then music videos, then videos from an
/// official artist channel, then verified channels, then the rest; every other item keeps its slot
/// while the ranked ones reorder through the remaining slots, stable within each band.
fn rank_music_first(items: Vec<YtFeedItem>) -> Vec<YtFeedItem> {
    fn band(item: &YtFeedItem) -> Option<u8> {
        if item.kind == "playlist" && item.id.starts_with("RD") {
            return Some(0);
        }
        if item.kind != "video" {
            return None;
        }
        Some(match item.owner_badge.as_deref() {
            _ if item.music_video => 1,
            Some("artist") => 2,
            Some("verified") => 3,
            _ => 4,
        })
    }
    let mut movable: Vec<YtFeedItem> = items.iter().filter(|item| band(item).is_some()).cloned().collect();
    movable.sort_by_key(band);
    let mut ranked = movable.into_iter();
    items.into_iter().map(|item| if band(&item).is_some() { ranked.next().unwrap_or(item) } else { item }).collect()
}

/// The JVM `youtubeShareLink`: the YouTube web link of a video, playlist or channel on the app's own
/// domain; a YouTube Music browse id (an album's MPREb…) has no www page and keeps its music url.
pub fn youtube_share_link(kind: &str, id: &str) -> Option<String> {
    if kind == "playlist" && (id.starts_with("MPRE") || id.starts_with("FE")) {
        return Some(format!("https://music.youtube.com/browse/{id}"));
    }
    let path = match kind {
        "video" => format!("watch?v={id}"),
        "playlist" => format!("playlist?list={}", id.strip_prefix("VL").unwrap_or(id)),
        "channel" if id.starts_with("UC") => format!("channel/{id}"),
        _ => return None,
    };
    Some(format!("https://www.ymusicapp.com/{path}"))
}

impl Render for FeedView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::shell::track_scroll(&self.scroll, cx);
        if let Some(code) = self.error_code.take() {
            let message = error_text(&EngineError::site(&code, "partial page failure"));
            window.defer(cx, move |window, cx| window.push_notification(message, cx));
        }
        match &self.phase {
            Phase::Loading => return centered(Spinner::new().large()).into_any_element(),
            Phase::Failed(error) => {
                let message = error_text(error);
                return centered(
                    v_flex()
                        .gap_3()
                        .items_center()
                        .max_w(px(420.))
                        .p_6()
                        .child(alert("feed-error", message).text_center())
                        .child(
                            self.failure.button(
                                1,
                                Button::new("retry")
                                    .label(t(Str::Retry))
                                    .on_click(cx.listener(|view, _, _, cx| view.reload(cx))),
                                cx,
                            ),
                        ),
                )
                .into_any_element();
            }
            Phase::Ready => {}
        }
        let bands = Bands::for_width(feed_width(window));
        let placed = self.placed_inserts(bands);
        self.follow_inserts(&placed, window, cx);
        self.settle_more_focus(bands, &placed, window, cx);
        let theme = cx.theme().clone();
        let mut column = v_flex().w_full().pb_4().children(self.top.clone());
        let tabs = self.page.page_tabs.clone();
        let selected_tab = tabs.iter().position(|tab| tab.selected).unwrap_or(0);
        let on_home_tab = tabs.get(selected_tab).is_none_or(|tab| tab.home);
        let category = self.header_kind() == HeaderKind::Category;
        if on_home_tab
            && self.top.is_none()
            && let Some(header) = self.page.page_header.clone()
        {
            column = column.child(self.render_header(&header, cx));
        } else if category {
            column = column.child(self.render_category_bar(cx));
        }
        let tab_row = (!tabs.is_empty()).then(|| {
            let urls: Vec<Option<String>> = tabs.iter().map(|tab| tab.url.clone()).collect();
            let entity = cx.entity().downgrade();
            div().px_3().border_b_1().border_color(theme.border).child(tab_row(
                "page-tabs",
                tabs.iter().map(|tab| SharedString::from(tab.title.clone())).collect(),
                selected_tab,
                &self.tabs,
                &self.tabs_drag,
                move |index, _, cx| {
                    if let Some(Some(url)) = urls.get(index).cloned() {
                        entity.update(cx, |view, cx| view.open_tab(url, cx)).ok();
                    }
                },
                cx,
            ))
        });
        if !self.page.chips.is_empty() || !self.page.sort.is_empty() {
            let wrap = self.page.chips_wrap;
            let mut chips =
                h_flex().id("chips").gap_2().px_4().py_2().when(wrap, |row| row.flex_wrap()).when(!wrap, |row| {
                    row.track_scroll(self.chips_drag.scroll()).overflow_x_scroll().restrict_scroll_to_axis()
                });
            let supports_custom_feeds = self.source.supports_custom_feeds();
            for (index, chip) in self.page.chips.clone().into_iter().enumerate() {
                let token = chip.token.clone();
                let deletable = chip.selected && chip.delete_token.is_some() && supports_custom_feeds;
                let loading =
                    self.refiltering == Some(Refilter::Chip(index)) || (deletable && self.custom_feed_deleting);
                let mut button = crate::action_icon::chip(Button::new(("chip", index)));
                button = if chip.creates_feed {
                    button.pl(px(CHIP_ICON_PADDING_START)).accessibility_label(chip.title.clone()).child(
                        h_flex()
                            .gap(px(CHIP_ICON_GAP))
                            .items_center()
                            .child(Icon::new(MaterialIcon::Add).size(px(CHIP_ICON)))
                            .child(chip.title.clone())
                            .when(loading, |row| row.child(Spinner::new().small())),
                    )
                } else {
                    button.label(chip.title.clone()).when(loading, |button| button.child(Spinner::new().small()))
                };
                button = if chip.selected { button.primary() } else { button.outline() };
                if deletable && !self.custom_feed_deleting {
                    button = button.child(self.chip_more_button(index, chip.clone(), cx));
                }
                let button =
                    button.selected(chip.selected).on_click(cx.listener(
                        move |view, _, window, cx| match token.clone() {
                            Some(token) => view.refilter(Refilter::Chip(index), token, window, cx),
                            // The default chip ("All") has no token: the top of the feed, the JVM `pager.reload(null)`.
                            None if view.refiltering.is_none() && !view.refreshing => view.refresh(window, cx),
                            None => {}
                        },
                    ));
                let row = (!wrap).then(|| self.chips_drag.scroll().clone());
                chips = chips.child(self.chips.button_in(index, button, row, cx));
            }
            if let Some(sort) = self.render_sort_menu(cx) {
                chips = chips.child(sort);
            }
            column = column.child(if wrap { div().child(chips) } else { self.chips_drag.wrap(chips) });
        } else if self.page.page_header.is_none() && !category {
            column = column.child(div().h(px(6.)));
        }

        if let Some(form) = self.page.custom_feed_form.clone() {
            column = column.child(self.render_custom_feed_form(&form, window, cx));
            return self.render_scroll(column, tab_row);
        }
        let item_total: usize = self.page.sections.iter().map(|section| section.items.len()).sum();
        if item_total == 0 {
            column = column.min_h_full().child(self.render_empty(cx));
        }
        let mut first_item = 0;
        for (section_index, section) in self.page.sections.clone().iter().enumerate() {
            column = column.child(self.render_section(section, section_index, first_item, &placed, bands, window, cx));
            first_item += section.items.len();
        }
        if self.loading_more {
            column = column.child(h_flex().justify_center().p_3().child(self.more_focus.indicator(
                "more-loading",
                t(Str::A11yLoading),
                Spinner::new(),
                cx,
            )));
        } else if let Some(error) = &self.more_failed {
            column = column.child(
                v_flex().items_center().gap_2().py_4().child(alert("more-error", error_text(error)).text_sm()).child(
                    self.actions.button(
                        ACTION_RETRY_MORE,
                        Button::new("retry-more").small().label(t(Str::Retry)).on_click(cx.listener(
                            |view, _, window, cx| {
                                view.more_failed = None;
                                view.load_more(window, cx);
                            },
                        )),
                        cx,
                    ),
                ),
            );
        } else if self.page.continuation.is_some() {
            column = column.child(
                div().px(px(bands.margin)).pt_2().child(
                    self.chips
                        .button(
                            CHIPS_SHOW_MORE,
                            Button::new("show-more")
                                .outline()
                                .rounded_full()
                                .w_full()
                                .label(t(Str::ShowMore))
                                .on_click(cx.listener(|view, _, window, cx| view.load_more(window, cx))),
                            cx,
                        )
                        .w_full(),
                ),
            );
        }
        self.render_scroll(column, tab_row)
    }
}

impl FeedView {
    /// The page's tab row over its scrolling `column`, under the reload's loading line.
    fn render_scroll(&self, column: Div, tab_row: Option<Div>) -> AnyElement {
        v_flex()
            .size_full()
            .relative()
            .children(tab_row)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        div()
                            .id("feed-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(column),
                    )
                    .when(self.refreshing, |content| {
                        content.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .child(LoadingLine::new("feed-refreshing", t(Str::A11yRefreshing))),
                        )
                    }),
            )
            .into_any_element()
    }
}
