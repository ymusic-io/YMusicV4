//! Now Playing, laid out like the JVM desktop app. Landscape (W > H and W >= 640): the video on the left
//! with overlay controls, the queue pane on the right (`clamp(0.3W, 320, 480)`) under its top bar, or
//! with the queue hidden the video alone. Narrow: top bar, video full width, title, then the queue.
//! Full screen (a full-screen window) keeps the landscape layout; a portrait one is the video alone,
//! without the queue toggle. The window full screen by itself (F11) keeps the layout above.
//! The video box is painted by `video_layer`: a native view behind the window on macOS, CPU pictures elsewhere.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::component::slider::Slider;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_i18n::{Str, t, tf};
use ym_image_loader::async_image::async_image_of;

use crate::a11y::{FocusList, LoadMoreFocus, SliderStop, alert, announced, heading, list_item};
use crate::action_icon::{HIT, auto_mirrored, sized_action_icon};
use crate::assets::MaterialIcon;
use crate::audio_only::AudioOnlyArt;
use crate::download_dialog::DownloadTarget;
use crate::graph::{AppGraph, on_core};
use crate::item_menu::{ItemMenu, on_right_click};
use crate::keep_screen_on::KeepScreenOn;
use crate::lazy_rows::LazyRows;
use crate::mini_player::{PlayClock, clock, locked_alpha};
use crate::playback::{
    AUTO_TRANSLATE_KIND, CaptionTrack, Playback, PlaybackState, QUALITY_AUDIO_ONLY, QUALITY_AUTO, QueueItem, Source,
};
use crate::player_transport::PlayerTransport;
use crate::queue_nav::LoopMode;
use crate::recent_captions::{in_recent_languages, recent_caption_languages, record_caption_language};
use crate::reorder::{Reorder, ReorderEvent};
use crate::routed_player::RoutedPlayer;
use crate::settings_view::accent_choice_menu;
use crate::spinner::Spinner;
use crate::sponsor_block::SponsorBlock;
#[cfg(not(target_os = "windows"))]
use crate::video_layer::VideoLayer;
#[cfg(target_os = "windows")]
use crate::win_video_layer::VideoLayer;
use crate::ymix_live::LiveStation;
use crate::ymix_services::YmixServicesHandle;
use crate::ymix_station_create::StationCreator;
use crate::ymix_view::LiveRoomView;
use crate::ymusic_account_dialog::follow;
use crate::youtube_thumbnails::art_request_sources;

const CONTROLS_HIDE_AFTER: Duration = Duration::from_secs(3);
const SKIP_MS: i64 = 10_000;
const QUEUE_ROW_ESTIMATE: f32 = 64.;
/// One arrow press on the seek bar (the JVM `SEEK_KEY_STEP_MS`).
const SEEK_KEY_STEP_MS: i64 = 5_000;

const STOP_CLOSE: usize = 0;
const STOP_DOWNLOAD: usize = 1;
const STOP_SPONSOR_BLOCK: usize = 2;
const STOP_SLEEP: usize = 3;
const STOP_QUALITY: usize = 4;
const STOP_MORE: usize = 5;
const STOP_REPEAT: usize = 6;
const STOP_SHUFFLE: usize = 7;
const STOP_CHANNEL: usize = 8;
const STOP_CHANNEL_OVERLAY: usize = 9;
const STOP_QUEUE_MORE: usize = 10;
const STOP_LOCATE: usize = 11;
const STOP_SYNC: usize = 12;
const STOP_STATION: usize = 13;
/// The video controls, as arrow stops of their own list, in their rows' order: transport, the time row,
/// the seek bar, video-only full screen's actions row, the failure's actions.
const OVERLAY_REWIND: usize = 0;
const OVERLAY_PREVIOUS: usize = 1;
const OVERLAY_PLAY: usize = 2;
const OVERLAY_NEXT: usize = 3;
const OVERLAY_FORWARD: usize = 4;
const OVERLAY_LIVE: usize = 5;
const OVERLAY_QUALITY: usize = 6;
const OVERLAY_CAPTIONS: usize = 7;
const OVERLAY_QUEUE: usize = 8;
const OVERLAY_FILL: usize = 9;
const OVERLAY_FULLSCREEN: usize = 10;
const OVERLAY_SEEK: usize = 11;
const OVERLAY_DETAILS: usize = 12;
const OVERLAY_SPEED: usize = 13;
const OVERLAY_EQUALIZER: usize = 14;
const OVERLAY_SPONSOR_BLOCK: usize = 15;
const OVERLAY_DOWNLOAD: usize = 16;
const OVERLAY_SLEEP: usize = 17;
const OVERLAY_SHARE: usize = 18;
const OVERLAY_SIGN_IN: usize = 19;
const OVERLAY_RETRY: usize = 20;
const OVERLAY_CLOSE: usize = 21;
const MENU_CAPTIONS: u8 = 1;
const MENU_QUALITY: u8 = 2;
const MENU_MORE: u8 = 4;
/// The overlay's light ink for its time, chip and labels, and the artist line's.
const OVERLAY_INK: u32 = 0xEEEEEE;
const OVERLAY_ARTIST: u32 = 0xDADADA;
/// `ActionIcon`'s glyph and hit target.
const ICON: f32 = 24.;
const PLAY_BUTTON: f32 = 58.;
const PLAY_ICON: f32 = 26.;
const QUEUE_HANDLE_ICON: f32 = 18.;
/// Fixed: the top bar is a cached view, laid out without measuring its content.
const TOP_BAR: f32 = 40.;

pub enum NowPlayingEvent {
    Close,
    Download(DownloadTarget),
    OpenSpeedPitch,
    OpenEqualizer,
    /// A playback failure wants a signed-in viewer.
    SignIn,
    /// Open the video's details and comments.
    Details(String),
    /// Open a channel page (an app link).
    OpenChannel {
        url: String,
        title: String,
    },
    /// Open the Library's artist (or album) `name`; its tab when the file names none.
    LibraryGroup {
        album: bool,
        name: Option<String>,
    },
    /// Open the screen of the followed station with this id.
    OpenStation(String),
}

pub struct NowPlaying {
    playback: Entity<Playback>,
    player: Entity<RoutedPlayer>,
    /// Queue items' Library rows by media id, as the JVM Up next menu looks them up: `None` while
    /// the lookup runs, `Some(false)` when the row is gone.
    live_rows: std::cell::RefCell<std::collections::HashMap<i64, Option<bool>>>,
    sponsor_block: Entity<SponsorBlock>,
    queue_scroll: ScrollHandle,
    queue_focus: FocusList,
    queue_more_focus: LoadMoreFocus,
    /// The top bar's and queue header's buttons, for the arrow keys.
    bar_focus: FocusList,
    reorder: Reorder,
    queue_rows: LazyRows,
    /// The queue header drew its scroll-to-playing button: the playing row was off screen.
    locate_shown: Rc<Cell<bool>>,
    /// The queue is scrolled under its header, as last painted.
    queue_scrolled: Rc<Cell<bool>>,
    video_layer: Option<Rc<VideoLayer>>,
    /// The video box as last painted, to report viewport changes to the player.
    video_box: Rc<Cell<(i32, i32)>>,
    audio_only_art: Entity<AudioOnlyArt>,
    /// The top bar and the queue, made at the first render (which can observe this view).
    parts: [Option<Entity<CachedPart>>; 2],
    /// Audio only as last drawn: it holds between items until the next one's tracks are known.
    audio_only: Cell<bool>,
    caption_strip: std::cell::RefCell<CaptionStrip>,
    reported_box: (i32, i32),
    seek: Entity<SliderState>,
    dragging_seek: bool,
    /// Where a seek-bar drag points; the clock shows it while dragging (the JVM scrubMs).
    scrub_ms: Option<i64>,
    /// The video controls are up: a click on the picture toggles them, a key, the seek bar or a
    /// pause shows them, and they hide `CONTROLS_HIDE_AFTER` past `shown_at` while playing.
    controls_shown: bool,
    /// [`Playback::is_playing`] at the last playback change, to catch the step into paused.
    was_playing: bool,
    shown_at: Rc<Cell<Instant>>,
    /// The overlay's open menus, a bit each: hiding the controls would close them.
    held_menus: Rc<Cell<u8>>,
    /// A press on the bare picture, toggling the controls on its release.
    picture_pressed: bool,
    caption_focus: FocusHandle,
    /// Auto-translate languages last picked, most recent first: language codes.
    play_focus: FocusHandle,
    overlay_focus: FocusList,
    /// A video control held keyboard focus at the last render: the controls stay up meanwhile.
    keyboard_in_controls: Cell<bool>,
    /// Now Playing's full screen, in a full-screen window; the window alone (F11) leaves this off.
    fullscreen: bool,
    /// The JVM `nowPlayingQueueShown`: landscape shows the queue beside the video, in full screen too.
    queue_shown: bool,
    /// The window was landscape at the last render: wider than tall, and at least 640 wide.
    landscape: bool,
    /// The window has been seen full screen since Now Playing's full screen began: every OS confirms
    /// it a frame or more after the request, and only a window that left it ends this mode.
    fullscreen_confirmed: bool,
    /// The JVM `videoFillScreen`: the video alone takes its whole box as the picture; never saved, off
    /// whenever another layout shows.
    video_fill: bool,
    /// The shell shows Now Playing.
    shown: bool,
    /// Any part of the window is on screen; Windows tells only a minimized or hidden one from it.
    window_visible: bool,
    keep_screen_on: KeepScreenOn,
    /// The window is in sight: the followed room's chart is viewed only then ([`LiveRoomView::set_started`]).
    ymix_started: bool,
    /// The followed room while shown and the player follows one (the JVM `rememberLiveRoomView`).
    live_room: Option<LiveRoomView>,
    _subscriptions: Vec<Subscription>,
    _controls_timer: Task<()>,
}

impl EventEmitter<NowPlayingEvent> for NowPlaying {}

#[derive(Clone, Copy, PartialEq)]
enum PanePart {
    TopBar,
    /// The queue header and list.
    Queue {
        large: bool,
    },
}

/// A part of Now Playing as a cached view: it redraws when Now Playing changes, not with every
/// frame of the audio-only bars.
struct CachedPart {
    now_playing: WeakEntity<NowPlaying>,
    part: PanePart,
    _observe: Subscription,
}

impl Render for CachedPart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let part = self.part;
        self.now_playing
            .update(cx, |view, cx| match part {
                PanePart::TopBar => match view.player.read(cx).view(cx).current().cloned() {
                    Some(current) => view.render_top_bar(&current, cx),
                    None => div().into_any_element(),
                },
                PanePart::Queue { large } => v_flex()
                    .size_full()
                    .child(view.render_queue_header(window, cx))
                    .child(view.render_queue(large, window, cx))
                    .into_any_element(),
            })
            .unwrap_or_else(|_| div().into_any_element())
    }
}

/// A caption text row.
const CAPTION_LINE: f32 = 24.;
/// A one-row cue: its row, the box's padding and the gap under it.
const CAPTION_ROW: f32 = CAPTION_LINE + 4. + CAPTION_GAP;
const CAPTION_GAP: f32 = 4.;
/// A cue joining the window scrolls in over this long, as in the JVM overlay.
const CAPTION_SCROLL: Duration = Duration::from_millis(280);
/// Average advance of the 16 px caption font, for estimating where rows wrap.
const CAPTION_CHAR_WIDTH: f32 = 8.5;

/// A cue's height at `width`: its hard rows, each wrapped.
fn cue_height(text: &str, width: f32) -> f32 {
    let per_row = (width / CAPTION_CHAR_WIDTH).max(1.);
    let rows: f32 = text.split('\n').map(|row| (row.chars().count() as f32 / per_row).ceil().max(1.)).sum();
    rows * CAPTION_LINE + 4. + CAPTION_GAP
}

/// The cues to draw: the bundle's window plus a cue that just left it, kept long enough to scroll
/// out above the box. `tail_count` cues joined in the last change.
struct CaptionStrip {
    held: std::collections::HashMap<i64, String>,
    last_ids: Vec<i64>,
    entry_ids: Vec<i64>,
    tail_count: usize,
    changed_at: std::time::Instant,
}

impl CaptionStrip {
    fn new() -> Self {
        Self {
            held: Default::default(),
            last_ids: Vec::new(),
            entry_ids: Vec::new(),
            tail_count: 0,
            changed_at: std::time::Instant::now(),
        }
    }

    /// Same input, same output: only a change of the window's cue ids moves the strip.
    fn advance(&mut self, lines: &[(i64, String)]) -> Vec<(i64, String)> {
        let ids: Vec<i64> = lines.iter().map(|(id, _)| *id).collect();
        if ids != self.last_ids {
            let sequential = !self.last_ids.is_empty() && ids.iter().any(|id| self.last_ids.contains(id));
            if sequential {
                let tail: Vec<i64> = ids.iter().copied().filter(|id| !self.entry_ids.contains(id)).collect();
                let mut entries: Vec<i64> = self.entry_ids.iter().copied().filter(|id| !tail.contains(id)).collect();
                entries.extend(&tail);
                let keep = ids.len() + 1;
                self.entry_ids = entries.split_off(entries.len().saturating_sub(keep));
                self.tail_count = tail.len();
            } else {
                self.entry_ids = ids.clone();
                self.tail_count = 0;
            }
            self.last_ids = ids;
            self.changed_at = std::time::Instant::now();
        }
        let entries: Vec<(i64, String)> = self
            .entry_ids
            .iter()
            .filter_map(|id| {
                lines
                    .iter()
                    .find(|(line, _)| line == id)
                    .map(|(_, text)| text.clone())
                    .or_else(|| self.held.get(id).cloned())
                    .map(|text| (*id, text))
            })
            .collect();
        self.held = entries.iter().cloned().collect();
        entries
    }
}
/// The video controls' bottom strip at 1× overlay scale; captions and errors stay above it while it shows.
const CONTROLS_STRIP: f32 = 72.;
/// Full screen's strip: the time row, the seek bar and its actions row.
const FULLSCREEN_CONTROLS_STRIP: f32 = CONTROLS_STRIP + HIT;
/// Two caption rows: 24 line height plus the box's 2 + 2 padding, each.
const CAPTION_TWO_ROWS: f32 = 56.;
/// The picture's shape until the stream reports its own.
const VIDEO_RATIO: f32 = 16. / 9.;

/// A control drawn over the video: white whatever the theme, since the picture is behind it. A
/// press on it never reaches the picture under it, which toggles the controls.
fn on_video(button: Button, cx: &App) -> Button {
    on_video_menu(button, cx).block_mouse_except_scroll()
}

/// [`on_video`] for a dropdown's trigger, which must not block the mouse: the menu opens from a
/// press handler behind the trigger, and that handler already stops the press from reaching the
/// picture.
fn on_video_menu(button: Button, cx: &App) -> Button {
    button.custom(
        ButtonCustomVariant::new(cx)
            .color(transparent_black())
            .foreground(white())
            .hover(white().opacity(0.15))
            .active(white().opacity(0.25)),
    )
}

/// The ⋮ menu's fixed width (the JVM `MoreMenuWidth`), so labels wrap instead of widening it.
const MORE_MENU_WIDTH: f32 = 280.;

/// [`on_video`] when `over_video`, else the button as it is.
fn video_chrome(button: Button, over_video: bool, cx: &App) -> Button {
    if over_video { on_video(button, cx) } else { button }
}

/// The current item's download, None unless it is a YouTube video that is not live.
fn download_target(current: &QueueItem) -> Option<DownloadTarget> {
    current.downloadable().map(|video_id| DownloadTarget {
        video_id: video_id.to_owned(),
        title: current.title.clone(),
        thumbnail_url: current.thumb(640).map(|url| url.to_string()),
    })
}

/// The link Share copies: for any item with a YouTube id, a downloaded file's too.
fn share_link(current: &QueueItem) -> Option<String> {
    let video_id = current.video_id().map(str::to_owned).or_else(|| current.youtube_vid.clone())?;
    crate::feed::youtube_share_link("video", &video_id)
}

fn copy_share_link(link: &str, window: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(link.to_owned()));
    window.push_notification(t(Str::LinkCopied), cx);
}

/// The quality chip's text, its menu's choices (token, label) and the preferred token.
struct QualityChoices {
    label: String,
    options: Vec<(String, String)>,
    selected: String,
}

/// How much the video overlay's chrome grows with the video box: 1× up to a 400 px short side, then
/// up to 1.3×.
fn overlay_scale((width, height): (i32, i32)) -> f32 {
    (width.min(height) as f32 / 400.).clamp(1., 1.3)
}

/// Rounds to an even pixel count, so centered boxes split their difference exactly.
fn even(size: f32) -> f32 {
    (size / 2.).round() * 2.
}

impl NowPlaying {
    pub fn new(
        playback: Entity<Playback>,
        player: Entity<RoutedPlayer>,
        sponsor_block: Entity<SponsorBlock>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let was_playing = player.read(cx).view(cx).is_playing();
        let seek = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001));
        let subscriptions = vec![
            cx.observe(&sponsor_block, |_, _, cx| cx.notify()),
            cx.observe_in(&player, window, |view, player, window, cx| {
                let shown = player.read(cx).view(cx);
                let (playing, position, duration) = (shown.is_playing(), shown.position_ms(), shown.duration_ms());
                if view.was_playing && !playing {
                    view.show_controls(cx);
                }
                view.was_playing = playing;
                view.sync_keep_screen_on(cx);
                if !view.dragging_seek {
                    let fraction = crate::ymix_live::live_fraction(position, duration, cx);
                    view.seek.update(cx, |slider, cx| slider.set_value(fraction, window, cx));
                }
                cx.notify();
            }),
            cx.subscribe(&seek, |view, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    view.dragging_seek = true;
                    let duration = view.player.read(cx).view(cx).duration_ms();
                    view.scrub_ms = Some(crate::ymix_live::live_seek_position(value.end(), duration, cx));
                    view.show_controls(cx);
                }
                SliderEvent::Release(value) => {
                    view.dragging_seek = false;
                    view.scrub_ms = None;
                    let duration = view.player.read(cx).view(cx).duration_ms();
                    let target = crate::ymix_live::live_seek_position(value.end(), duration, cx);
                    PlayerTransport::of(&view.player).seek_to(target, cx);
                }
            }),
        ];
        let executor = cx.background_executor().clone();
        let controls_timer = cx.spawn(async move |this, cx| {
            loop {
                executor.timer(Duration::from_millis(500)).await;
                if this.update(cx, |view, cx| view.auto_hide(cx)).is_err() {
                    return;
                }
            }
        });
        Self::dev_hook(window, cx);
        let mut subscriptions = subscriptions;
        subscriptions.push(crate::ymix_live::observe_live(cx, |view: &mut Self, cx| {
            view.sync_live_room(cx);
            cx.notify();
        }));
        Self::follow_ymix_room(cx);
        subscriptions.push(cx.observe_global::<YmixServicesHandle>(|_, cx| Self::follow_ymix_room(cx)));
        let queue_scroll = ScrollHandle::new();
        let video_box = Rc::new(Cell::new((0, 0)));
        subscriptions.extend(crate::remote_play_mode::observe(cx));
        subscriptions.push(cx.observe_window_visibility(window, |view, visibility, _, cx| {
            view.window_visible = visibility.is_visible();
            view.sync_keep_screen_on(cx);
        }));
        let audio_only_art = cx.new(|_| AudioOnlyArt::new(playback.clone(), video_box.clone()));
        Self {
            playback,
            player,
            sponsor_block,
            queue_scroll: queue_scroll.clone(),
            queue_focus: FocusList::new(Some(queue_scroll.clone())),
            queue_more_focus: LoadMoreFocus::new(cx),
            bar_focus: FocusList::new(None),
            reorder: Reorder::new(queue_scroll.clone()),
            queue_rows: LazyRows::new(queue_scroll, QUEUE_ROW_ESTIMATE),
            locate_shown: Rc::default(),
            queue_scrolled: Rc::default(),
            video_layer: None,
            video_box,
            audio_only_art,
            parts: [None, None],
            audio_only: Cell::new(false),
            caption_strip: std::cell::RefCell::new(CaptionStrip::new()),
            reported_box: (0, 0),
            seek,
            dragging_seek: false,
            scrub_ms: None,
            controls_shown: true,
            was_playing,
            shown_at: Rc::new(Cell::new(Instant::now())),
            held_menus: Rc::default(),
            picture_pressed: false,
            caption_focus: cx.focus_handle(),
            play_focus: cx.focus_handle(),
            overlay_focus: FocusList::new(None),
            keyboard_in_controls: Cell::new(false),
            fullscreen: false,
            queue_shown: true,
            landscape: false,
            fullscreen_confirmed: false,
            video_fill: false,
            live_rows: Default::default(),
            shown: false,
            window_visible: window.is_visible(),
            keep_screen_on: KeepScreenOn::new(cx.global::<AppGraph>().log.fork("keep-screen-on")),
            ymix_started: true,
            live_room: None,
            _subscriptions: subscriptions,
            _controls_timer: controls_timer,
        }
    }

    /// Debug: `YMUSIC_DEV_NOWPLAYING=captions[:key,key*n,…]` opens the caption picker once the video's
    /// tracks are known, `fullscreen[:…]` enters full screen once it plays; then those keys are
    /// pressed (`*n`: n times) through the window's key dispatch.
    fn dev_hook(window: &mut Window, cx: &mut Context<Self>) {
        let Some(spec) = std::env::var("YMUSIC_DEV_NOWPLAYING").ok().filter(|_| cfg!(debug_assertions)) else {
            return;
        };
        let (surface, keys) = spec.split_once(':').unwrap_or((spec.as_str(), ""));
        let captions = match surface {
            "captions" => true,
            "fullscreen" => false,
            _ => return,
        };
        let mut presses: Vec<&'static str> = if captions { vec!["enter"] } else { Vec::new() };
        for key in keys.split(',').filter(|key| !key.is_empty()) {
            let (key, times) = key.split_once('*').unwrap_or((key, "1"));
            let key: &'static str = Box::leak(key.trim().to_owned().into_boxed_str());
            presses.extend(std::iter::repeat_n(key, times.parse().unwrap_or(1)));
        }
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                executor.timer(Duration::from_millis(500)).await;
                let ready = this.update(cx, |view, cx| {
                    view.show_controls(cx);
                    let playback = view.playback.read(cx);
                    if captions { !playback.caption_tracks.is_empty() } else { playback.is_playing() }
                });
                match ready {
                    Ok(true) => break,
                    Ok(false) => {}
                    Err(_) => return,
                }
            }
            if !captions && this.update_in(cx, |view, window, cx| view.toggle_fullscreen(window, cx)).is_err() {
                return;
            }
            executor.timer(Duration::from_millis(500)).await;
            let focused = this.update_in(cx, |view, window, cx| {
                window.focus(if captions { &view.caption_focus } else { &view.play_focus }, cx)
            });
            if focused.is_err() {
                return;
            }
            for key in presses {
                executor.timer(Duration::from_millis(400)).await;
                let pressed = cx.update(|window, cx| match Keystroke::parse(key) {
                    Ok(keystroke) => {
                        window.dispatch_keystroke(keystroke.clone(), cx);
                        window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
                    }
                    Err(error) => eprintln!("YMUSIC_DEV_NOWPLAYING: {key}: {error}"),
                });
                if pressed.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// The shell shows or hides Now Playing.
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.shown = shown;
        self.sync_live_room(cx);
        self.sync_keep_screen_on(cx);
    }

    /// Holds the display awake while the video plays on screen here, not on the device played on.
    fn sync_keep_screen_on(&mut self, cx: &App) {
        let state = &self.playback.read(cx).state;
        let enabled = self.shown
            && self.window_visible
            && self.player.read(cx).remote().is_none()
            && state.is_playing()
            && !state.is_ended()
            && !self.shows_audio_only(cx);
        self.keep_screen_on.set(enabled);
    }

    /// The shell's window came into sight or went out of it.
    pub fn set_ymix_started(&mut self, started: bool, cx: &mut Context<Self>) {
        self.ymix_started = started;
        if let Some(live_room) = &mut self.live_room {
            live_room.set_started(started, cx);
        }
    }

    /// Holds the followed room's view while shown and following in sync (out of sync the player's own queue shows);
    /// dropping it stops viewing the chart.
    fn sync_live_room(&mut self, cx: &mut Context<Self>) {
        let wanted = self.shown && crate::ymix_live::live_following(cx) && crate::ymix_live::live_sync(cx).is_none();
        let room = crate::ymix_services::current(cx).map(|ymix| ymix.room.clone()).filter(|_| wanted);
        let held = self.live_room.as_ref().map(LiveRoomView::room);
        if room.as_ref().map(Arc::as_ptr) == held.map(Arc::as_ptr) {
            return;
        }
        self.live_room = room.map(|room| LiveRoomView::new(room, self.ymix_started, cx));
    }

    /// The followed voting room, whose ranking Now Playing lists for the queue (the JVM `ranking`); a station's
    /// playlist is the player's own queue.
    fn ranking(&self) -> Option<&LiveRoomView> {
        self.live_room.as_ref().filter(|live| !live.is_station())
    }

    /// Landscape's queue pane lifts its top bar and queue header off the queue scrolled under them.
    fn queue_lifted(&self) -> bool {
        self.landscape && self.ranking().is_none() && self.queue_scrolled.get()
    }

    /// Redraws the followed room's view with its room's state, for the room of ymix's current service.
    fn follow_ymix_room(cx: &mut Context<Self>) {
        let Some(ymix) = crate::ymix_services::current(cx) else { return };
        follow(ymix.room.subscribe(), cx, |view: &mut Self, _, cx| {
            if let Some(live_room) = &mut view.live_room {
                live_room.tell_view();
                cx.notify();
            }
        });
    }

    pub fn hide_video(&self) {
        if let Some(layer) = &self.video_layer {
            layer.hide();
        }
    }

    fn ensure_video_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.video_layer.is_some() {
            return;
        }
        let Some(layer) = VideoLayer::attach(window) else { return };
        let layer = Rc::new(layer);
        #[cfg(target_os = "macos")]
        {
            let pointer = layer.as_ptr();
            // SAFETY: the layer lives in this view for the app's lifetime, past Playback's use of it.
            self.playback.update(cx, |playback, _| unsafe { playback.attach_video_layer(pointer) });
        }
        #[cfg(not(target_os = "macos"))]
        {
            use futures::StreamExt;
            let (sender, mut pictures) = futures::channel::mpsc::unbounded::<()>();
            if let Some(presenter) = layer.presenter(move || {
                let _ = sender.unbounded_send(());
            }) {
                cx.spawn(async move |view, cx| {
                    while pictures.next().await.is_some() {
                        if view.update(cx, |_, cx| cx.notify()).is_err() {
                            break;
                        }
                    }
                })
                .detach();
                self.playback.update(cx, |playback, _| playback.attach_presenter(presenter));
            }
        }
        self.video_layer = Some(layer);
    }

    /// Shows the video controls and restarts their hide delay.
    fn show_controls(&mut self, cx: &mut Context<Self>) {
        self.controls_shown = true;
        self.shown_at.set(Instant::now());
        cx.notify();
    }

    /// Shows the controls and puts keyboard focus on Play, as Now Playing opens.
    pub fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_controls(cx);
        window.focus(&self.play_focus, cx);
    }

    /// A click on the bare picture: hides the controls when they show, else shows them.
    fn toggle_controls(&mut self, cx: &mut Context<Self>) {
        if self.controls_shown {
            self.controls_shown = false;
            cx.notify();
        } else {
            self.show_controls(cx);
        }
    }

    /// Hides the controls once they have shown for `CONTROLS_HIDE_AFTER` while playing, unless the
    /// seek bar is held or a menu of theirs is open.
    fn auto_hide(&mut self, cx: &mut Context<Self>) {
        if self.controls_shown
            && self.player.read(cx).view(cx).is_playing()
            && !self.dragging_seek
            && self.held_menus.get() == 0
            && !self.keyboard_in_controls.get()
            && self.shown_at.get().elapsed() >= CONTROLS_HIDE_AFTER
        {
            self.controls_shown = false;
            cx.notify();
        }
    }

    /// Any key brings hidden controls back, so Tab can reach them again.
    fn key_shows_controls(&mut self, _: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.show_controls(cx);
    }

    /// Keeps the controls up while the menu `bit` is open, and for the usual delay after it closes.
    fn hold_while_open(&self, bit: u8) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        let (held, shown_at) = (self.held_menus.clone(), self.shown_at.clone());
        move |open, _, _| {
            held.set(if *open { held.get() | bit } else { held.get() & !bit });
            shown_at.set(Instant::now());
        }
    }

    /// Enters full screen, or leaves it together with the window's.
    fn toggle_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fullscreen {
            self.end_fullscreen();
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            }
        } else {
            self.fullscreen = true;
            if !window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            self.fullscreen_confirmed = window.is_fullscreen();
        }
        self.show_controls(cx);
    }

    fn end_fullscreen(&mut self) {
        self.fullscreen = false;
        self.fullscreen_confirmed = false;
    }

    fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_shown = !self.queue_shown;
        self.show_controls(cx);
    }

    /// The video alone, with its own controls layout: landscape with the queue hidden, or a portrait
    /// full screen.
    fn video_only(&self) -> bool {
        if self.landscape { !self.queue_shown } else { self.fullscreen }
    }

    fn render_play_button(
        &self,
        playing: bool,
        buffering: bool,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let label = t(if playing { Str::CdPause } else { Str::CdPlay });
        let button = div().id("np-play").role(Role::Button).aria_label(label);
        self.overlay_focus
            .item_for(OVERLAY_PLAY, &self.play_focus, button, cx)
            .block_mouse_except_scroll()
            .size(px(even(PLAY_BUTTON * scale)))
            .flex_shrink_0()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(black().opacity(0.42))
            .text_color(white())
            .opacity(if buffering { 0.6 } else { 1. })
            .child(
                Icon::new(if playing { MaterialIcon::Pause } else { MaterialIcon::PlayArrow })
                    .with_size(px(even(PLAY_ICON * scale))),
            )
            .on_click(cx.listener(|view, _, _, cx| view.player.update(cx, |player, cx| player.toggle(cx))))
    }

    /// Audio only by the user's pick or because the item has no picture.
    fn shows_audio_only(&self, cx: &App) -> bool {
        let playback = self.playback.read(cx);
        let track = playback.has_video_track();
        let shown = !playback.video || track == Some(false) || (track.is_none() && self.audio_only.get());
        self.audio_only.set(shown);
        shown
    }

    fn render_video(&mut self, current: &QueueItem, fill: bool, cx: &mut Context<Self>) -> AnyElement {
        let audio_only = self.shows_audio_only(cx);
        let player = self.player.read(cx).view(cx);
        let playing = player.is_playing();
        let buffering = player.is_buffering_or_loading();
        let (shown_position, shown_duration) =
            crate::ymix_live::live_shown(self.scrub_ms.unwrap_or(player.position_ms()), player.duration_ms(), cx);
        let play_clock = PlayClock::new(shown_position, shown_duration, player.live());
        let (duration, seekable) = (player.duration_ms(), player.seekable());
        let layer = self.video_layer.clone();
        let video_box = self.video_box.clone();
        let playing_on = crate::remote_play_ui::playing_on(cx);
        let show_video = !audio_only && layer.is_some() && playing_on.is_none();
        let controls = self.controls_shown;
        let overlay =
            controls.then(|| self.render_overlay(current, playing, buffering, (&play_clock, duration, seekable), cx));

        div()
            .id("video-area")
            .relative()
            .overflow_hidden()
            .map(|frame| if fill { frame.size_full() } else { frame.w_full().aspect_ratio(16. / 9.) })
            .when_some(layer.clone().filter(|_| show_video), |frame, layer| layer.underlay(frame))
            .map(|frame| match &playing_on {
                Some(playing_on) => frame.bg(black()).child(crate::remote_play_ui::remote_play_cover(
                    playing_on,
                    current.display_thumbnail_url().as_deref(),
                    true,
                    cx,
                )),
                None if !show_video => frame.bg(black()).child(self.audio_only_art.clone()),
                None => frame,
            })
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, _, _| {
                        if let Some(layer) = &layer {
                            layer.place(bounds, show_video);
                        }
                        let width = f32::from(bounds.size.width) as i32;
                        let height = f32::from(bounds.size.height) as i32;
                        video_box.set((width, height));
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .when_some(self.caption_overlay(controls, audio_only, cx), |frame, captions| frame.child(captions))
            .when(show_video, |frame| frame.children(crate::fps_badge::badge(&self.playback, cx)))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .on_mouse_down(MouseButton::Left, cx.listener(|view, _, _, _| view.picture_pressed = true))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|view, _, _, _| view.picture_pressed = false))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|view, _, _, cx| {
                            if std::mem::take(&mut view.picture_pressed) {
                                view.toggle_controls(cx);
                            }
                        }),
                    ),
            )
            .children(overlay)
            .children(
                self.live_room
                    .as_ref()
                    .and_then(|live| live.listeners_badge(cx))
                    .map(|badge| div().absolute().top(px(8.)).right(px(8.)).child(badge)),
            )
            .when_some(self.failure_panel(controls, cx), |frame, panel| frame.child(panel))
            .into_any_element()
    }

    /// `VideoOverlayControls`: a scrim, the title top left, the transport centered, and along the bottom
    /// the time row and the seek bar, with video-only full screen's actions row under them, all growing
    /// with the video box.
    fn render_overlay(
        &self,
        current: &QueueItem,
        playing: bool,
        buffering: bool,
        (play_clock, duration, seekable): (&PlayClock, i64, bool),
        cx: &mut Context<Self>,
    ) -> Div {
        let fullscreen = self.fullscreen;
        let scale = overlay_scale(self.video_box.get());
        let (glyph, hit) = (ICON * scale, HIT * scale);
        let live_locked = crate::ymix_live::live_locked(cx);
        let transport_icon = |id: &'static str, icon: MaterialIcon, label: &'static str, cx: &App| {
            on_video(sized_action_icon(id, icon, label, even(glyph), even(hit)), cx)
        };
        let locked_icon = |id: &'static str, icon: MaterialIcon, label: &'static str, cx: &App| {
            transport_icon(id, icon, label, cx).disabled(live_locked)
        };
        let transport = h_flex()
            .w_full()
            .layout_direction(LayoutDirection::Ltr)
            .max_w(px(480. * scale))
            .px(px(20.))
            .py(px(14.))
            .justify_evenly()
            .items_center()
            .child(
                self.overlay_focus.button(
                    OVERLAY_REWIND,
                    locked_icon("np-rewind", MaterialIcon::FastRewind, t(Str::CdRewind10), cx).on_click(
                        cx.listener(|view, _, _, cx| PlayerTransport::of(&view.player).seek_by(-SKIP_MS, cx)),
                    ),
                    cx,
                ),
            )
            .child(
                self.overlay_focus.button(
                    OVERLAY_PREVIOUS,
                    locked_icon("np-previous", MaterialIcon::SkipPrevious, t(Str::CdPrevious), cx)
                        .on_click(cx.listener(|view, _, _, cx| PlayerTransport::of(&view.player).skip_prev(cx))),
                    cx,
                ),
            )
            .child(self.render_play_button(playing, buffering, scale, cx))
            .child(
                self.overlay_focus.button(
                    OVERLAY_NEXT,
                    locked_icon("np-next", MaterialIcon::SkipNext, t(Str::CdNext), cx)
                        .on_click(cx.listener(|view, _, _, cx| PlayerTransport::of(&view.player).skip_next(cx))),
                    cx,
                ),
            )
            .child(
                self.overlay_focus.button(
                    OVERLAY_FORWARD,
                    locked_icon("np-forward", MaterialIcon::FastForward, t(Str::CdForward10), cx)
                        .on_click(cx.listener(|view, _, _, cx| PlayerTransport::of(&view.player).seek_by(SKIP_MS, cx))),
                    cx,
                ),
            );

        let time_size = px(10. * scale);
        let elapsed = play_clock.elapsed.as_ref().map(|elapsed| format!("{elapsed} / "));
        let total_color = play_clock.total_color(cx.theme().primary, rgb(OVERLAY_INK).into());
        let total = match play_clock.live_button("np-live", seekable, &self.player) {
            _ if crate::ymix_live::live_tag_shown(Some(current), cx) => crate::mini_player::live_duration_tag(
                10. * scale,
                white().opacity(0.15),
                (&self.overlay_focus, OVERLAY_LIVE),
                cx,
            )
            .into_any_element(),
            Some(button) => self
                .overlay_focus
                .button(
                    OVERLAY_LIVE,
                    button
                        .h_auto()
                        .mx(px(-8.))
                        .my(px(-4.))
                        .px_2()
                        .py_1()
                        .rounded_full()
                        .text_size(time_size)
                        .font_bold()
                        .text_color(total_color),
                    cx,
                )
                .into_any_element(),
            None => div().text_color(total_color).child(play_clock.total.clone()).into_any_element(),
        };
        let time = h_flex()
            .items_center()
            .layout_direction(LayoutDirection::Ltr)
            .text_size(time_size)
            .font_bold()
            .text_color(rgb(OVERLAY_INK))
            .when_some(elapsed, |row, elapsed| row.child(elapsed))
            .child(total);
        let video_only = self.video_only();
        let quality = video_only
            .then(|| self.quality_chip(Some(self.overlay_focus.handle(OVERLAY_QUALITY, cx)), Some(scale), cx))
            .flatten()
            .map(|chip| self.overlay_focus.wrap(OVERLAY_QUALITY, chip, cx));
        let time_row = h_flex()
            .gap(px(4.))
            .items_center()
            .child(time)
            .child(div().flex_1())
            .children(quality)
            .when_some(self.caption_button(glyph, hit, cx), |row, button| {
                row.child(self.overlay_focus.wrap_for(OVERLAY_CAPTIONS, &self.caption_focus, button, cx))
            })
            .when(self.landscape, |row| {
                let queue = self.queue_shown;
                let toggle = sized_action_icon(
                    "np-queue-toggle",
                    auto_mirrored(MaterialIcon::QueueMusicOutlined),
                    t(if queue { Str::CdHideQueue } else { Str::CdShowQueue }),
                    glyph,
                    hit,
                );
                row.child(
                    self.overlay_focus.button(
                        OVERLAY_QUEUE,
                        on_video(toggle, cx)
                            .when(queue, |button| button.text_color(cx.theme().primary))
                            .on_click(cx.listener(|view, _, _, cx| view.toggle_queue(cx))),
                        cx,
                    ),
                )
            })
            .when(video_only && !self.shows_audio_only(cx), |row| {
                let fill = self.video_fill;
                let toggle = sized_action_icon(
                    "np-fill",
                    if fill { MaterialIcon::FitScreen } else { MaterialIcon::CropFree },
                    t(if fill { Str::CdFitVideo } else { Str::CdFillVideo }),
                    glyph,
                    hit,
                );
                row.child(self.overlay_focus.button(
                    OVERLAY_FILL,
                    on_video(toggle, cx).on_click(cx.listener(|view, _, _, cx| {
                        view.video_fill = !view.video_fill;
                        cx.notify();
                    })),
                    cx,
                ))
            })
            .when(fullscreen || crate::remote_play_ui::playing_on(cx).is_none(), |row| {
                row.child(
                    self.overlay_focus.button(
                        OVERLAY_FULLSCREEN,
                        on_video(
                            sized_action_icon(
                                "np-fullscreen",
                                if fullscreen { MaterialIcon::FullscreenExit } else { MaterialIcon::Fullscreen },
                                t(if fullscreen { Str::CdExitFullscreen } else { Str::CdFullscreen }),
                                glyph,
                                hit,
                            ),
                            cx,
                        )
                        .on_click(cx.listener(|view, _, window, cx| view.toggle_fullscreen(window, cx))),
                        cx,
                    ),
                )
            });
        let actions_row = video_only
            .then(|| h_flex().gap(px(4.)).items_center().children(self.overlay_player_actions(current, scale, cx)));
        let player = self.player.clone();
        let seek_stop = SliderStop {
            value_text: Some(play_clock.spoken.clone().into()),
            on_step: Some(Rc::new(move |delta, _, cx| {
                PlayerTransport::of(&player).seek_by(delta as i64 * SEEK_KEY_STEP_MS, cx)
            })),
            ..SliderStop::new("np-seek", t(Str::A11yPlaybackPosition))
        };
        let (live_fraction, buffered) = {
            let player = self.player.read(cx).view(cx);
            (
                crate::ymix_live::live_fraction(player.position_ms(), player.duration_ms(), cx),
                crate::ymix_live::live_fraction(player.buffered_ms(), player.duration_ms(), cx),
            )
        };
        let seek = self
            .overlay_focus
            .slider(
                OVERLAY_SEEK,
                &self.seek,
                seek_stop,
                if live_locked {
                    crate::ymix_view::live_progress(live_fraction, white().opacity(0.32), cx)
                } else {
                    div()
                        .relative()
                        .child(crate::playback::buffered_band(buffered, cx.theme().primary))
                        .child(
                            Slider::new(&self.seek)
                                .h(px(20.))
                                .accessibility_label(t(Str::A11yPlaybackPosition))
                                .disabled(!seekable || duration <= 0),
                        )
                        .child(crate::sponsor_block::skip_marks(
                            if crate::ymix_live::live_trimmed(cx) {
                                &[]
                            } else {
                                self.player.read(cx).view(cx).skip_segments()
                            },
                            duration,
                            self.seek.read(cx).percentage().end,
                        ))
                },
                cx,
            )
            .block_mouse_except_scroll();

        let artist = self.artist_line(STOP_CHANNEL_OVERLAY, current, cx);
        let closes = video_only && !fullscreen;
        let close = closes.then(|| {
            self.overlay_focus.button(
                OVERLAY_CLOSE,
                on_video(
                    sized_action_icon(
                        "np-overlay-close",
                        MaterialIcon::KeyboardArrowDown,
                        t(Str::CdMinimize),
                        glyph,
                        hit,
                    ),
                    cx,
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(NowPlayingEvent::Close))),
                cx,
            )
        });
        let title = h_flex()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .items_center()
            .pl(px(if closes { 4. } else { 16. } * scale))
            .pr(px(16. * scale))
            .pt(px(11. * scale))
            .children(close)
            .child(
                v_flex()
                    .min_w_0()
                    .items_start()
                    .child(
                        div()
                            .max_w_full()
                            .text_size(px(13.5 * scale))
                            .font_bold()
                            .truncate()
                            .child(current.title.clone()),
                    )
                    .when_some(artist, |column, artist| {
                        column.child(
                            div()
                                .max_w_full()
                                .pt(px(3. * scale))
                                .text_size(px(11. * scale))
                                .text_color(rgb(OVERLAY_ARTIST))
                                .child(artist),
                        )
                    }),
            );

        div()
            .absolute()
            .inset_0()
            .bg(black().opacity(0.24))
            .text_color(white())
            .child(title)
            .child(div().absolute().inset_0().flex().items_center().justify_center().child(transport))
            .child(
                v_flex()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .px(px(11. * scale))
                    .pb(px(8. * scale))
                    .child(time_row)
                    .child(seek)
                    .children(actions_row),
            )
    }

    /// The CC control, absent when the video has no caption tracks: Off, each track, and YouTube's
    /// auto-translations in a submenu; a pick turns captions on.
    fn caption_button(&self, glyph: f32, hit: f32, cx: &App) -> Option<AnyElement> {
        let player = self.player.read(cx).view(cx);
        if player.caption_tracks().is_empty() {
            return None;
        }
        let (visible, selected) = (player.captions(), player.caption_selected().map(str::to_owned));
        let is_on = move |track: &CaptionTrack| {
            visible && selected.as_deref().is_some_and(|id| id == track.vss_id || id == track.language_code)
        };
        let (translations, tracks): (Vec<CaptionTrack>, Vec<CaptionTrack>) =
            player.caption_tracks().iter().cloned().partition(|track| track.kind == AUTO_TRANSLATE_KIND);
        let on_track =
            tracks.iter().chain(&translations).find(|track| is_on(track)).map(|track| track.display_name.clone());
        let state = on_track.unwrap_or_else(|| t(Str::CaptionsOff).to_owned());
        let label = format!("{}, {state}", t(Str::CdCaptions));
        let caption_glyph = if visible { MaterialIcon::ClosedCaption } else { MaterialIcon::ClosedCaptionOffOutlined };
        let target = self.player.clone();
        Some(
            on_video_menu(sized_action_icon("np-captions", caption_glyph, label, glyph, hit), cx)
                .track_focus(&self.caption_focus)
                .when(visible, |button| button.text_color(cx.theme().primary))
                .dropdown_menu_with_anchor(Anchor::BottomRight, move |mut menu, window, cx| {
                    let off = target.clone();
                    menu = menu.item(
                        PopupMenuItem::new(t(Str::CaptionsOff))
                            .checked(!visible)
                            .on_click(move |_, _, cx| off.update(cx, |player, cx| player.set_captions(false, cx))),
                    );
                    let pick = |track: &CaptionTrack| {
                        let (player, id) = (target.clone(), track.vss_id.clone());
                        let code = track.language_code.clone();
                        PopupMenuItem::new(track.display_name.clone()).checked(is_on(track)).on_click(
                            move |_, _, cx| {
                                player.update(cx, |player, cx| player.select_caption(id.clone(), cx));
                                record_caption_language(code.clone(), cx);
                            },
                        )
                    };
                    for track in &tracks {
                        menu = menu.item(pick(track));
                    }
                    if !translations.is_empty() {
                        let current =
                            translations.iter().find(|track| is_on(track)).map(|track| track.display_name.clone());
                        let title = match current {
                            Some(name) => format!("{} · {name}", t(Str::CaptionsAutoTranslate)),
                            None => t(Str::CaptionsAutoTranslate).to_owned(),
                        };
                        let mut items = Vec::new();
                        let recent: Vec<&CaptionTrack> =
                            in_recent_languages(&translations, &recent_caption_languages(cx), |track| {
                                &track.language_code
                            })
                            .into_iter()
                            .map(|index| &translations[index])
                            .collect();
                        if !recent.is_empty() {
                            items.extend(recent.into_iter().map(&pick));
                            items.push(PopupMenuItem::separator());
                        }
                        items.extend(translations.iter().map(&pick));
                        let items = std::rc::Rc::new(std::cell::RefCell::new(Some(items)));
                        menu = menu.submenu(title, window, cx, move |mut submenu, _, _| {
                            for item in items.borrow_mut().take().into_iter().flatten() {
                                submenu = submenu.item(item);
                            }
                            submenu.min_w(px(240.)).max_w(px(240.)).max_h(px(360.)).scrollable(true)
                        });
                    }
                    menu.scrollable(true)
                })
                .on_open_change(self.hold_while_open(MENU_CAPTIONS))
                .into_any_element(),
        )
    }

    /// The failure on a dark panel at the picture's bottom, above the controls strip while it shows:
    /// the message, then Sign in and Retry when they apply. A followed station's live song that can't play
    /// here says so across the picture instead (the JVM `PlaybackFailure`).
    fn failure_panel(&self, controls: bool, cx: &mut Context<Self>) -> Option<Div> {
        let PlaybackState::Error(failure) = self.player.read(cx).view(cx).state() else { return None };
        if let Some(cant_play) =
            crate::ymix_live::live_cant_play(cx).filter(|_| crate::ymix_live::live_sync(cx).is_none())
        {
            return Some(crate::ymix_station_view::cant_play_overlay(&cant_play, 0.));
        }
        let failure = failure.clone();
        let accent = cx.theme().primary;
        let action = |id: &'static str, label: &'static str| {
            Button::new(id).ghost().small().label(label).text_color(accent).font_semibold().block_mouse_except_scroll()
        };
        let strip = self.controls_strip();
        let mut actions = h_flex().gap_1().items_center();
        if failure.needs_sign_in() {
            actions = actions.child(
                self.overlay_focus.button(
                    OVERLAY_SIGN_IN,
                    action("np-error-signin", t(Str::SigninButton))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(NowPlayingEvent::SignIn))),
                    cx,
                ),
            );
        }
        if failure.retry {
            actions = actions.child(
                self.overlay_focus.button(
                    OVERLAY_RETRY,
                    action("np-error-retry", t(Str::Retry))
                        .on_click(cx.listener(|view, _, _, cx| view.player.update(cx, |player, cx| player.retry(cx)))),
                    cx,
                ),
            );
        }
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(if controls { strip } else { 44. }))
                .flex()
                .justify_center()
                .px_4()
                .child(
                    v_flex()
                        .items_center()
                        .max_w(px(560.))
                        .px(px(14.))
                        .py_2()
                        .rounded(px(8.))
                        .bg(black().opacity(0.8))
                        .child(
                            alert("np-error", failure.text())
                                .text_color(white())
                                .text_size(px(13.))
                                .text_center()
                                .line_clamp(2),
                        )
                        .child(actions),
                ),
        )
    }

    /// The cues on the picture's bottom, left-aligned at YouTube's inset, newest at the bottom;
    /// above the controls strip while it shows.
    fn caption_overlay(&self, controls: bool, audio_only: bool, cx: &App) -> Option<Div> {
        let player = self.player.read(cx).view(cx);
        if !player.captions() || player.caption_lines().is_empty() {
            return None;
        }
        let look = crate::caption_style::CaptionLook::load(cx.global::<AppGraph>().settings.as_ref());
        let row = CAPTION_ROW * look.scale;
        let (width, height) = self.video_box.get();
        let (width, height) = (width as f32, height as f32);
        let inset = if width.min(height) < 600. {
            if height > width { 0.03 } else { 0.05 }
        } else {
            0.1 + 0.1 * ((width - 600.) / (1920. - 600.)).clamp(0., 1.)
        };
        // The picture is contain-fit (the whole box when it fills): captions go in the bar under it when
        // two rows fit there clear of the controls, else over its bottom.
        let (picture_width, picture_height) = if audio_only || self.video_fill {
            (width, height)
        } else if width / height.max(1.) <= VIDEO_RATIO {
            (width, width / VIDEO_RATIO)
        } else {
            (height * VIDEO_RATIO, height)
        };
        let bar = (height - picture_height) / 2.;
        let controls_strip = self.controls_strip();
        let under_picture = bar >= CAPTION_TWO_ROWS * look.scale + controls_strip + 8.;
        let side = (width - picture_width) / 2. + picture_width * inset;
        let cue_width = (width - side * 2.).max(1.);
        let mut strip = self.caption_strip.borrow_mut();
        let entries = strip.advance(player.caption_lines());
        // Cue heights are estimated from the text (gpui lays text out later), with a box per cue.
        let heights: Vec<f32> =
            entries.iter().map(|(_, text)| cue_height(text, cue_width / look.scale) * look.scale).collect();
        let total: f32 = heights.iter().sum();
        let newest = heights.last().copied().unwrap_or(0.);
        let box_height = total.min((row * 2.).max(newest));
        let tail: f32 = heights.iter().rev().take(strip.tail_count).sum();
        // A single row joining the window scrolls in; anything taller swaps.
        let roll_up = if tail < row * 1.5 { tail } else { 0. };
        let progress = (strip.changed_at.elapsed().as_secs_f32() / CAPTION_SCROLL.as_secs_f32()).min(1.);
        let eased = 1. - (1. - progress).powi(3);
        let offset = (1. - eased) * roll_up;
        let animating = roll_up > 0. && progress < 1.;
        let mut column = v_flex().items_start().absolute().left_0().right_0().bottom(px(-offset));
        for (_, text) in &entries {
            column = column.child(div().pb(px(CAPTION_GAP)).child(crate::caption_style::cue(text.clone(), look)));
        }
        let frames = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                if animating {
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .size_0();
        let window_box = div().relative().h(px(box_height)).overflow_hidden().child(column).child(frames);
        let placed = div().absolute().left_0().right_0().px(px(side));
        Some(if under_picture {
            placed.top(px(bar + picture_height + 8.)).child(window_box)
        } else {
            let bottom = (bar + 12.).max(if controls { controls_strip } else { 12. });
            placed.bottom(px(bottom)).child(window_box)
        })
    }

    /// The artist line; a YouTube video's opens its channel once the player names it.
    fn artist_line(&self, stop: usize, current: &QueueItem, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let details = self.player.read(cx).view(cx).current_details().cloned();
        let text =
            current.artist.clone().or_else(|| details.as_ref().and_then(|details| details.channel_title.clone()))?;
        let line = div().id(("np-channel", stop)).truncate().child(text.clone());
        let Some(url) = details.and_then(|details| details.channel_url) else { return Some(line) };
        Some(
            self.bar_focus
                .item(stop, line.role(Role::Link).aria_label(text.clone()), cx)
                .mx(px(-8.))
                .my(px(-4.))
                .px_2()
                .py_1()
                .rounded(px(6.))
                .cursor_pointer()
                .block_mouse_except_scroll()
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(NowPlayingEvent::OpenChannel { url: url.clone(), title: text.clone() })
                })),
        )
    }

    /// The JVM `qualityChoices`: None while the item offers no choice.
    fn quality_choices(&self, cx: &App) -> Option<QualityChoices> {
        let quality = self.player.read(cx).view(cx).video_quality();
        if quality.options.is_empty() {
            return None;
        }
        let label = |token: &str, fallback: &str| match token {
            QUALITY_AUTO => t(Str::VideoQualityAuto).to_owned(),
            QUALITY_AUDIO_ONLY => t(Str::AudioOnly).to_owned(),
            _ => fallback.to_owned(),
        };
        let choices: Vec<(String, String)> =
            quality.options.iter().map(|(token, text)| (token.clone(), label(token, text))).collect();
        let current = choices
            .iter()
            .find(|(token, _)| *token == quality.actual)
            .map(|(_, text)| text.clone())
            .unwrap_or_else(|| label(&quality.actual, &quality.actual));
        Some(QualityChoices { label: current, options: choices, selected: quality.preferred })
    }

    /// The quality chip and its menu, None while there is no choice; over the video (`Some(scale)`) it is
    /// drawn in the overlay's ink at the overlay's scale.
    fn quality_chip(&self, focus: Option<FocusHandle>, over_video: Option<f32>, cx: &App) -> Option<AnyElement> {
        let QualityChoices { label: current, options: choices, selected } = self.quality_choices(cx)?;
        let player = self.player.clone();
        let ink: Hsla = rgb(OVERLAY_INK).into();
        let chip = Button::new(if over_video.is_some() { "np-quality-overlay" } else { "np-quality" })
            .when_some(focus, |chip, focus| chip.track_focus(&focus))
            .outline()
            .xsmall()
            .rounded(px(6.))
            .h_auto()
            .px(px(8.))
            .py(px(2.))
            .when(over_video.is_some(), |chip| on_video_menu(chip, cx).border_color(ink.opacity(0.6)).text_color(ink))
            .child(div().text_size(px(11. * over_video.unwrap_or(1.))).font_bold().child(current.clone()))
            .accessibility_label(format!("{}, {current}", t(Str::DownloadQuality)))
            .dropdown_menu_with_anchor(
                if over_video.is_some() { Anchor::BottomRight } else { Anchor::TopRight },
                move |menu, _, cx| {
                    let mut menu = accent_choice_menu(menu, cx);
                    for (quality, text) in &choices {
                        let (player, pick) = (player.clone(), quality.clone());
                        menu = menu.item(PopupMenuItem::new(text.clone()).checked(*quality == selected).on_click(
                            move |_, _, cx| player.update(cx, |player, cx| player.set_quality(pick.clone(), cx)),
                        ));
                    }
                    menu
                },
            )
            .on_open_change(self.hold_while_open(MENU_QUALITY));
        Some(chip.into_any_element())
    }

    /// The bottom strip the video controls take while they show, at the overlay's scale.
    fn controls_strip(&self) -> f32 {
        let strip = if self.video_only() { FULLSCREEN_CONTROLS_STRIP } else { CONTROLS_STRIP };
        strip * overlay_scale(self.video_box.get())
    }

    /// Full screen without the queue has no top bar, so its actions come onto the controls' bottom row:
    /// details, speed, equalizer, SponsorBlock, download, sleep timer and share, opening what the top bar
    /// and ⋮ do.
    fn overlay_player_actions(&self, current: &QueueItem, scale: f32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (glyph, hit) = (ICON * scale, HIT * scale);
        let mut actions: Vec<AnyElement> = Vec::new();
        if let Some(video_id) = current.video_id().map(str::to_owned) {
            let details = on_video(
                sized_action_icon("np-details", MaterialIcon::InfoOutlined, t(Str::MenuDetailsComments), glyph, hit),
                cx,
            )
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(NowPlayingEvent::Details(video_id.clone()))));
            actions.push(self.overlay_focus.button(OVERLAY_DETAILS, details, cx).into_any_element());
        }
        if !crate::ymix_live::live_following(cx) {
            let speed = self.player.read(cx).view(cx).effects().speed;
            let speed_value = (speed != 1.).then(|| format!("{}×", (speed * 100.).round() / 100.));
            let label = match &speed_value {
                Some(value) => format!("{}, {value}", t(Str::MenuSpeedPitch)),
                None => t(Str::MenuSpeedPitch).to_owned(),
            };
            let speed = on_video(sized_action_icon("np-speed", MaterialIcon::SpeedOutlined, label, glyph, hit), cx)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(NowPlayingEvent::OpenSpeedPitch)));
            actions.push(self.overlay_focus.button(OVERLAY_SPEED, speed, cx).into_any_element());
            if let Some(value) = speed_value {
                actions.push(
                    div()
                        .text_size(px(10. * scale))
                        .font_bold()
                        .text_color(rgb(OVERLAY_INK))
                        .child(value)
                        .into_any_element(),
                );
            }
        }
        let sound = crate::remote_play_ui::takes_sound(cx);
        if sound {
            let equalizer = on_video(
                sized_action_icon("np-equalizer", MaterialIcon::EqualizerOutlined, t(Str::SoundEq), glyph, hit),
                cx,
            )
            .on_click(cx.listener(|_, _, _, cx| cx.emit(NowPlayingEvent::OpenEqualizer)));
            actions.push(self.overlay_focus.button(OVERLAY_EQUALIZER, equalizer, cx).into_any_element());
        }
        if let Some(sponsor_block) =
            self.sponsor_block_button("np-sponsorblock-overlay", glyph, hit, rgb(OVERLAY_INK).into(), true, cx)
        {
            actions.push(self.overlay_focus.button(OVERLAY_SPONSOR_BLOCK, sponsor_block, cx).into_any_element());
        }
        if let Some(target) = download_target(current) {
            let download = self.download_button("np-download-overlay", target, glyph, hit, true, cx);
            actions.push(self.overlay_focus.button(OVERLAY_DOWNLOAD, download, cx).into_any_element());
        }
        if sound {
            let sleep = self.sleep_button("np-sleep-overlay", glyph, hit, true, cx);
            actions.push(self.overlay_focus.button(OVERLAY_SLEEP, sleep, cx).into_any_element());
        }
        if let Some(link) = share_link(current) {
            let share =
                on_video(sized_action_icon("np-share", MaterialIcon::ShareOutlined, t(Str::CdShare), glyph, hit), cx)
                    .on_click(move |_, window, cx| copy_share_link(&link, window, cx));
            actions.push(self.overlay_focus.button(OVERLAY_SHARE, share, cx).into_any_element());
        }
        actions
    }

    /// The download action for `target`.
    fn download_button(
        &self,
        id: &'static str,
        target: DownloadTarget,
        glyph: f32,
        hit: f32,
        over_video: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        video_chrome(
            sized_action_icon(id, MaterialIcon::FileDownloadOutlined, t(Str::CdDownload), glyph, hit),
            over_video,
            cx,
        )
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(NowPlayingEvent::Download(target.clone()))))
    }

    /// SponsorBlock's toggle for the current video, None while SponsorBlock has nothing for it or the
    /// track is a room's play, which the room trims: the mark in the accent while its segments are
    /// skipped, in `excluded_ink` while it is whitelisted.
    fn sponsor_block_button(
        &self,
        id: &'static str,
        glyph: f32,
        hit: f32,
        excluded_ink: Hsla,
        over_video: bool,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        if crate::ymix_live::room_trims(cx) || crate::remote_play_ui::playing_on(cx).is_some() {
            return None;
        }
        let whitelisted = self.sponsor_block.read(cx).current.as_ref().map(|(_, whitelisted)| *whitelisted)?;
        let state = t(if whitelisted { Str::SponsorBlockExcluded } else { Str::SponsorBlockIncluded });
        let mark = Icon::empty().path(crate::assets::SPONSOR_BLOCK_ICON).text_color(if whitelisted {
            excluded_ink
        } else {
            cx.theme().primary
        });
        Some(
            video_chrome(sized_action_icon(id, mark, t(Str::SettingsSponsorBlock), glyph, hit), over_video, cx)
                .tooltip(state)
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.sponsor_block.update(cx, |sponsor, cx| sponsor.set_whitelisted(!whitelisted, cx))
                })),
        )
    }

    /// The sleep timer's action, toggled and in the accent while a timer is armed, opening its dialog.
    fn sleep_button(&self, id: &'static str, glyph: f32, hit: f32, over_video: bool, cx: &mut Context<Self>) -> Button {
        let player = self.player.read(cx).view(cx);
        let sleep_remaining = player.sleep_remaining();
        let sleep_after_current = player.sleep_after_current();
        let sleep_armed = sleep_remaining.is_some() || sleep_after_current;
        let sleep_tooltip = match sleep_remaining {
            Some(left) => tf(Str::SleepPausingIn, &[&clock(left.as_millis() as i64)]),
            None if sleep_after_current => t(Str::SleepPausingAfterTrack).to_owned(),
            None => t(Str::CdSleepTimer).to_owned(),
        };
        let accent = cx.theme().primary;
        video_chrome(sized_action_icon(id, MaterialIcon::SleepTimer, t(Str::CdSleepTimer), glyph, hit), over_video, cx)
            .toggled(sleep_armed)
            .when(sleep_armed, |button| button.text_color(accent))
            .tooltip(sleep_tooltip)
            .on_click(cx.listener(|view, _, window, cx| {
                crate::sleep_timer::SleepTimerDialog::open(view.player.clone(), window, cx)
            }))
    }

    /// Close, then download · SponsorBlock · sleep · quality · ⋮ on the right.
    fn render_top_bar(&self, current: &QueueItem, cx: &mut Context<Self>) -> AnyElement {
        let target = download_target(current);
        // SponsorBlock and a reload are this computer's own player's; the sleep timer and the equalizer are the
        // device played on's where it takes them.
        let local = crate::remote_play_ui::playing_on(cx).is_none();
        let sound = crate::remote_play_ui::takes_sound(cx);
        let sleep =
            sound.then(|| self.bar_focus.button(STOP_SLEEP, self.sleep_button("np-sleep", ICON, HIT, false, cx), cx));

        let quality = self
            .quality_chip(Some(self.bar_focus.handle(STOP_QUALITY, cx)), None, cx)
            .map(|chip| self.bar_focus.wrap(STOP_QUALITY, chip, cx));

        let view = cx.entity().downgrade();
        let more_video_id = current.video_id().map(str::to_owned);
        // Lyrics for any item, the local artist in the query (the JVM ⋮ menu; a YouTube item's artist is
        // its uploader).
        let share = share_link(current);
        let lyrics_query = match &current.source {
            crate::playback::Source::Local(_) => {
                [current.artist.clone(), Some(current.title.clone())].into_iter().flatten().collect::<Vec<_>>()
            }
            crate::playback::Source::YouTube(_) => vec![current.title.clone()],
        }
        .join(" ")
            + " lyrics";
        let queue_player = self.player.clone();
        let more = sized_action_icon("np-more", MaterialIcon::MoreVert, t(Str::CdMore), ICON, HIT)
            .track_focus(&self.bar_focus.handle(STOP_MORE, cx))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
                let icon = |name: MaterialIcon| Icon::new(name);
                let mut menu = menu.min_w(px(MORE_MENU_WIDTH)).max_w(px(MORE_MENU_WIDTH));
                if let Some(more_video_id) = &more_video_id {
                    let (details, video_id) = (view.clone(), more_video_id.clone());
                    menu = menu.item(
                        PopupMenuItem::new(t(Str::MenuDetailsComments))
                            .icon(icon(MaterialIcon::InfoOutlined))
                            .on_click(move |_, _, cx| {
                                details.update(cx, |_, cx| cx.emit(NowPlayingEvent::Details(video_id.clone()))).ok();
                            }),
                    );
                    let video_id = more_video_id.clone();
                    menu = menu.item(
                        PopupMenuItem::new(t(Str::CdAddToPlaylist))
                            .icon(auto_mirrored(MaterialIcon::PlaylistAddOutlined))
                            .on_click(move |_, window, cx| {
                                crate::yt_playlist::AddToPlaylist::open(video_id.clone(), window, cx)
                            }),
                    );
                }
                if let Some(link) = share.clone() {
                    menu = menu.item(
                        PopupMenuItem::new(t(Str::CdShare))
                            .icon(icon(MaterialIcon::ShareOutlined))
                            .on_click(move |_, window, cx| copy_share_link(&link, window, cx)),
                    );
                }
                let queue = queue_player.clone();
                menu = menu.item(
                    PopupMenuItem::new(t(Str::QueueSaveAsYtPlaylist))
                        .icon(auto_mirrored(MaterialIcon::QueueMusicOutlined))
                        .on_click(move |_, window, cx| {
                            let video_ids: Vec<String> = queue
                                .read(cx)
                                .view(cx)
                                .queue()
                                .iter()
                                .filter_map(|item| item.video_id().map(str::to_owned))
                                .collect();
                            if video_ids.is_empty() {
                                window.push_notification(t(Str::YtPlaylistQueueEmpty), cx);
                            } else {
                                crate::yt_playlist::CreatePlaylist::open(video_ids, true, window, cx);
                            }
                        }),
                );
                if let Some(creator) = StationCreator::current(cx) {
                    let queue = queue_player.clone();
                    menu = menu.item(
                        PopupMenuItem::new(t(Str::YmixCreateStationFromQueue))
                            .icon(icon(MaterialIcon::SensorsOutlined))
                            .on_click(move |_, window, cx| {
                                let queue = queue.read(cx).view(cx).queue().to_vec();
                                if queue.iter().all(|item| item.video_id().or(item.youtube_vid.as_deref()).is_none()) {
                                    window.push_notification(t(Str::YtPlaylistQueueEmpty), cx);
                                } else {
                                    creator.update(cx, |creator, cx| creator.from_queue(queue, window, cx));
                                }
                            }),
                    );
                }
                let query = lyrics_query.clone();
                menu = menu.item(
                    PopupMenuItem::new(t(Str::MenuSearchLyrics)).icon(icon(MaterialIcon::LyricsOutlined)).on_click(
                        move |_, _, cx| {
                            let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
                            cx.open_url(&format!("https://www.google.com/search?q={encoded}"));
                        },
                    ),
                );
                menu = menu.separator();
                let (effects, in_app) = {
                    let player = queue_player.read(cx).view(cx);
                    (player.effects(), player.in_app_audio_fx())
                };
                if !crate::ymix_live::live_following(cx) {
                    let speed = format!("{}×", crate::speed_pitch::trimmed(effects.speed));
                    let speed_pitch = view.clone();
                    menu = menu.item(
                        PopupMenuItem::new(t(Str::MenuSpeedPitch))
                            .detail(speed)
                            .icon(icon(MaterialIcon::SpeedOutlined))
                            .on_click(move |_, _, cx| {
                                speed_pitch.update(cx, |_, cx| cx.emit(NowPlayingEvent::OpenSpeedPitch)).ok();
                            }),
                    );
                }
                if sound {
                    let preset = in_app.then(|| crate::audio_effects::preset_name(&effects.tone.eq_db).to_owned());
                    let equalizer = view.clone();
                    menu = menu.item(
                        PopupMenuItem::new(t(Str::SoundEq))
                            .when_some(preset, |item, preset| item.detail(preset))
                            .icon(icon(MaterialIcon::EqualizerOutlined))
                            .on_click(move |_, _, cx| {
                                equalizer.update(cx, |_, cx| cx.emit(NowPlayingEvent::OpenEqualizer)).ok();
                            }),
                    );
                }
                let audio = queue_player.read(cx).view(cx).audio_tracks();
                if audio.tracks.len() > 1 {
                    let current = audio
                        .tracks
                        .iter()
                        .find(|track| audio.selected.as_ref() == Some(&track.id))
                        .map(|track| track.display_name.clone());
                    let (tracks, selected, target) = (audio.tracks, audio.selected, queue_player.clone());
                    let submenu = PopupMenu::build(window, cx, move |submenu, _, cx| {
                        let mut submenu =
                            accent_choice_menu(submenu, cx).min_w(px(MORE_MENU_WIDTH)).max_w(px(MORE_MENU_WIDTH));
                        for track in &tracks {
                            let (player, id) = (target.clone(), track.id.clone());
                            submenu = submenu.item(
                                PopupMenuItem::new(track.display_name.clone())
                                    .checked(selected.as_ref() == Some(&track.id))
                                    .on_click(move |_, _, cx| {
                                        player.update(cx, |player, cx| player.select_audio_track(id.clone(), cx))
                                    }),
                            );
                        }
                        submenu
                    });
                    menu = menu.item(
                        PopupMenuItem::submenu(t(Str::DownloadAudioTrack), submenu)
                            .icon(icon(MaterialIcon::GraphicEqOutlined))
                            .when_some(current, |item, name| item.detail(name)),
                    );
                }
                if !local {
                    return menu;
                }
                let reload = queue_player.clone();
                menu.separator().item(
                    PopupMenuItem::new(t(Str::MenuReloadPlayer))
                        .icon(icon(MaterialIcon::RefreshOutlined))
                        .on_click(move |_, _, cx| reload.update(cx, |player, cx| player.reload(cx))),
                )
            })
            .on_open_change(self.hold_while_open(MENU_MORE));

        h_flex()
            .w_full()
            .h(px(TOP_BAR))
            .px_2()
            .gap(px(5.))
            .items_center()
            .child(
                self.bar_focus.button(
                    STOP_CLOSE,
                    sized_action_icon("np-close", MaterialIcon::KeyboardArrowDown, t(Str::CdMinimize), ICON, HIT)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(NowPlayingEvent::Close))),
                    cx,
                ),
            )
            .child(div().flex_1())
            .when_some(target, |bar, target| {
                bar.child(self.bar_focus.button(
                    STOP_DOWNLOAD,
                    self.download_button("np-download", target, ICON, HIT, false, cx),
                    cx,
                ))
            })
            .when_some(
                self.sponsor_block_button("np-sponsorblock", ICON, HIT, cx.theme().muted_foreground, false, cx),
                |bar, sponsor_block| bar.child(self.bar_focus.button(STOP_SPONSOR_BLOCK, sponsor_block, cx)),
            )
            .children(sleep)
            .children(quality)
            .child(self.bar_focus.wrap(STOP_MORE, more, cx))
            .into_any_element()
    }

    /// "Up next", n of total, scroll to the playing song while it is off screen, or the followed room or station;
    /// then repeat and shuffle, or "ymix sync".
    fn render_queue_header(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let player = self.player.read(cx).view(cx);
        let (index, loaded) = (player.index(), player.queue().len());
        let locate = playing_row_off_screen(&self.queue_rows, index, loaded, window);
        self.locate_shown.set(locate);
        let (loop_mode, shuffle) = (player.loop_mode(), player.shuffle());
        // The JVM displayTotal: the playlist's length while its queue is still loading.
        let total =
            player.more().and_then(|more| more.total_count).map_or(loaded, |total| (total.max(0) as usize).max(loaded));
        let position = tf(Str::A11yXOfY, &[&(index + 1), &total]);
        let live_title = self.ranking().map(|live| live.title(cx));
        let station_title = crate::ymix_live::live_station(cx).map(|station| self.station_queue_title(station, cx));
        let station_shown = station_title.is_some();
        let following = crate::ymix_live::live_following(cx);
        let sync = crate::ymix_live::live_sync(cx);
        let lifted = self.queue_lifted();
        let surface_elevated = crate::ymix_view::Tones::of(cx).surface_elevated;
        let theme = cx.theme();
        let (accent, repeating) = (theme.primary, loop_mode != LoopMode::None);
        // The action buttons' height, kept while the sync chip stands in for them: the list under it stays put.
        let header = h_flex()
            .min_h(px(HIT))
            .gap_2()
            .items_center()
            .map(|header| match (station_title, live_title) {
                (Some(station_title), _) => header.child(station_title),
                (None, Some(title)) => header.child(title).child(div().flex_1()),
                (None, None) => header
                    .child(heading("np-up-next", 2, t(Str::UpNext)).font_semibold())
                    .child(div().text_sm().text_color(theme.muted_foreground).child(position))
                    .when(locate, |header| {
                        header.child(
                            self.bar_focus.button(
                                STOP_LOCATE,
                                sized_action_icon(
                                    "np-locate",
                                    MaterialIcon::GpsFixed,
                                    t(Str::CdScrollToNowPlaying),
                                    ICON,
                                    HIT,
                                )
                                .on_click(cx.listener(|view, _, window, cx| view.locate_current(window, cx))),
                                cx,
                            ),
                        )
                    })
                    .child(div().flex_1()),
            })
            .map(|header| match &sync {
                Some(live) => header.child(crate::ymix_view::sync_chip(live, 13., (&self.bar_focus, STOP_SYNC), cx)),
                None if station_shown => header,
                None => header
                    .child(
                        self.bar_focus.button(
                            STOP_REPEAT,
                            sized_action_icon(
                                "np-repeat",
                                if loop_mode == LoopMode::One { MaterialIcon::RepeatOne } else { MaterialIcon::Repeat },
                                t(match loop_mode {
                                    LoopMode::None => Str::CdRepeatOff,
                                    LoopMode::All => Str::CdRepeatAll,
                                    LoopMode::One => Str::CdRepeatOne,
                                }),
                                ICON,
                                HIT,
                            )
                            .toggled(repeating)
                            .when(repeating, |button| button.text_color(locked_alpha(accent, following)))
                            .disabled(following)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.player.update(cx, |player, cx| player.set_loop_mode(loop_mode.cycled(), cx))
                            })),
                            cx,
                        ),
                    )
                    .child(
                        self.bar_focus.button(
                            STOP_SHUFFLE,
                            sized_action_icon("np-shuffle", MaterialIcon::Shuffle, t(Str::CdShuffle), ICON, HIT)
                                .toggled(shuffle)
                                .when(shuffle, |button| button.text_color(locked_alpha(accent, following)))
                                .disabled(following)
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.player.update(cx, |player, cx| player.set_shuffle(!shuffle, cx))
                                })),
                            cx,
                        ),
                    ),
            });
        // A station's title starts where the headings of its list do.
        div()
            .pl(px(if station_shown { 16. } else { 20. }))
            .pr(px(20.))
            .py(px(6.))
            .border_b_1()
            .border_color(theme.border)
            .when(lifted, |header| header.bg(surface_elevated))
            .child(header)
            .into_any_element()
    }

    /// The followed `station` as the queue's header: its title over the mark and its creator; a click opens its
    /// screen where ymix is shown (the JVM `StationQueueTitle`).
    fn station_queue_title(&self, station: LiveStation, cx: &mut Context<Self>) -> AnyElement {
        let tones = crate::ymix_view::Tones::of(cx);
        let opens = crate::shell::Shell::show_ymix(cx);
        let by = tf(Str::YmixStationBy, &[&station.creator]);
        let label = format!("{}, {by}", station.title);
        let by = format!("· {by}");
        let title = h_flex()
            .min_w_0()
            .items_center()
            .child(div().min_w_0().truncate().text_size(px(15.)).font_bold().text_color(tones.ink).child(station.title))
            .when(opens, |row| {
                row.child(
                    Icon::new(auto_mirrored(MaterialIcon::KeyboardArrowRight))
                        .with_size(px(18.))
                        .flex_shrink_0()
                        .text_color(tones.ink_soft),
                )
            });
        let creator = h_flex()
            .min_w_0()
            .gap_1()
            .items_center()
            .text_size(px(12.))
            .text_color(tones.ink_soft)
            .child(crate::ymix_brand::ymix_mark_beside(
                11.,
                tones.ink_strong,
                crate::ymix_brand::ymix_brand_green(cx),
                by.clone(),
            ))
            .child(div().min_w_0().truncate().child(by));
        let column = v_flex().id("np-station-title").min_w_0().child(title).child(creator);
        let column = if opens {
            let station_id = station.id;
            let hover = cx.theme().primary.opacity(crate::settings_view::HOVER_ALPHA);
            self.bar_focus
                .item(STOP_STATION, column.role(Role::Button).aria_label(label), cx)
                .mx(px(-8.))
                .my(px(-4.))
                .px_2()
                .py_1()
                .rounded(px(6.))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(NowPlayingEvent::OpenStation(station_id.clone()))))
        } else {
            column.role(Role::Heading).aria_level(2).aria_label(label)
        };
        div().flex_1().min_w_0().child(column).into_any_element()
    }

    /// Scrolls the queue so the playing row lands mid-viewport, as the JVM `rememberLocateCurrent`.
    fn locate_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.player.read(cx).view(cx).index();
        let Some(visible) = self.queue_rows.visible_rows(window) else { return };
        self.queue_rows.scroll_to_row(index.saturating_sub(visible.len() / 2), window);
        cx.notify();
    }

    /// A queue row's ⋮ menu: radio, play next, the video's or the local file's actions, remove.
    fn queue_item_menu(&self, position: usize, active: bool, item: &QueueItem, cx: &mut Context<Self>) -> ItemMenu {
        let (player, view, item) = (self.player.clone(), cx.entity().downgrade(), item.clone());
        let live_row = item.media_id.is_some_and(|media_id| self.live_row(media_id, cx));
        ItemMenu::new(move |mut menu, _, cx| {
            let video_id = item.video_id().map(str::to_owned);
            let downloadable = item.downloadable().is_some();
            let following = crate::ymix_live::live_following(cx);
            if downloadable {
                let (radio, item) = (player.clone(), item.clone());
                menu = menu.item(
                    PopupMenuItem::new(t(Str::MenuStartRadio))
                        .on_click(move |_, _, cx| radio.update(cx, |player, cx| player.start_radio(item.clone(), cx))),
                );
            }
            if !active && !following {
                let next = player.clone();
                menu = menu.item(
                    PopupMenuItem::new(t(Str::QueueNext))
                        .on_click(move |_, _, cx| next.update(cx, |player, cx| player.move_next(position, cx))),
                );
            }
            match (&video_id, &item.source) {
                (Some(video_id), _) => {
                    let id = video_id.clone();
                    menu = menu.item(PopupMenuItem::new(t(Str::MenuAddToPlaylist)).on_click(move |_, window, cx| {
                        crate::yt_playlist::AddToPlaylist::open(id.clone(), window, cx)
                    }));
                    if downloadable {
                        let target = DownloadTarget {
                            video_id: video_id.clone(),
                            title: item.title.clone(),
                            thumbnail_url: item.thumb(640).map(|url| url.to_string()),
                        };
                        let download = view.clone();
                        menu = menu.item(PopupMenuItem::new(t(Str::CdDownload)).on_click(move |_, _, cx| {
                            download.update(cx, |_, cx| cx.emit(NowPlayingEvent::Download(target.clone()))).ok();
                        }));
                    }
                    let link = crate::feed::youtube_share_link("video", video_id).unwrap_or_default();
                    menu = menu.item(PopupMenuItem::new(t(Str::CdShare)).on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                        window.push_notification(t(Str::LinkCopied), cx);
                    }));
                }
                (None, Source::Local(path)) if live_row => {
                    if let Some(code) = item.history_code.clone().or_else(|| item.youtube_vid.clone()) {
                        menu =
                            menu.item(PopupMenuItem::new(t(Str::MenuAddToPlaylist)).on_click(move |_, window, cx| {
                                crate::library_playlist::AddToLocalPlaylist::open(vec![code.clone()], None, window, cx)
                            }));
                    }
                    let uri = path.to_string_lossy().into_owned();
                    for (album, label) in [(false, Str::MenuGoToArtist), (true, Str::MenuGoToAlbum)] {
                        let (group, uri) = (view.clone(), uri.clone());
                        menu = menu.item(PopupMenuItem::new(t(label)).on_click(move |_, window, cx| {
                            group.update(cx, |view, cx| view.go_to_group(album, uri.clone(), window, cx)).ok();
                        }));
                    }
                }
                (None, _) => {}
            }
            let remove = player.clone();
            menu.when(!following, |menu| {
                menu.item(
                    PopupMenuItem::new(t(Str::RemoveFromQueue))
                        .on_click(move |_, _, cx| remove.update(cx, |player, cx| player.remove_at(position, cx))),
                )
            })
        })
    }

    fn live_row(&self, media_id: i64, cx: &mut Context<Self>) -> bool {
        if let Some(known) = self.live_rows.borrow().get(&media_id) {
            return known.unwrap_or(false);
        }
        self.live_rows.borrow_mut().insert(media_id, None);
        let media = cx.global::<AppGraph>().media.clone();
        let lookup = on_core(cx, async move { tokio::task::spawn_blocking(move || media.item(media_id)).await });
        cx.spawn(async move |this, cx| {
            let result = lookup.await;
            this.update(cx, |view, cx| {
                let live = match result {
                    Some(Ok(Ok(row))) => row.is_some(),
                    Some(Ok(Err(error))) => {
                        cx.global::<AppGraph>()
                            .log
                            .fork("now-playing")
                            .warn("queue item row lookup failed", Some(&error));
                        false
                    }
                    Some(Err(error)) => {
                        cx.global::<AppGraph>()
                            .log
                            .fork("now-playing")
                            .warn("queue item row lookup failed", Some(&error));
                        false
                    }
                    None => return,
                };
                view.live_rows.borrow_mut().insert(media_id, Some(live));
                cx.notify();
            })
            .ok();
        })
        .detach();
        false
    }

    /// Looks up the local file at `uri` and opens its artist (or album) in the Library.
    fn go_to_group(&mut self, album: bool, uri: String, window: &mut Window, cx: &mut Context<Self>) {
        let media = cx.global::<AppGraph>().media.clone();
        let lookup =
            on_core(cx, async move { tokio::task::spawn_blocking(move || media.find_item_by_uri(&uri)).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = lookup.await;
            this.update_in(cx, |_, window, cx| {
                let error: Box<dyn std::error::Error> = match result {
                    Some(Ok(Ok(found))) => {
                        let name = found
                            .and_then(|(item, _)| if album { item.album } else { item.artist })
                            .filter(|name| !name.trim().is_empty());
                        cx.emit(NowPlayingEvent::LibraryGroup { album, name });
                        return;
                    }
                    Some(Ok(Err(error))) => Box::new(error),
                    Some(Err(error)) => Box::new(error),
                    None => return,
                };
                cx.global::<AppGraph>()
                    .log
                    .fork("now-playing")
                    .warn("R95000 queue item lookup failed", Some(error.as_ref()));
                window.push_notification(tf(Str::ErrorGeneric, &[&"R95000"]), cx);
            })
            .ok();
        })
        .detach();
    }

    fn cached_part(&mut self, part: PanePart, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let slot = match part {
            PanePart::TopBar => 0,
            PanePart::Queue { .. } => 1,
        };
        let entity = match self.parts[slot].clone() {
            Some(entity) => {
                entity.update(cx, |cached, cx| {
                    if cached.part != part {
                        cached.part = part;
                        cx.notify();
                    }
                });
                entity
            }
            None => {
                let now_playing = cx.entity();
                let entity = cx.new(|cx| CachedPart {
                    now_playing: now_playing.downgrade(),
                    part,
                    _observe: cx.observe(&now_playing, |_, _, cx| cx.notify()),
                });
                self.parts[slot] = Some(entity.clone());
                entity
            }
        };
        let mut style = StyleRefinement::default();
        style.size.width = Some(relative(1.).into());
        if slot == 0 {
            style.size.height = Some(px(TOP_BAR).into());
            style.flex_shrink = Some(0.);
        } else {
            style.flex_grow = Some(1.);
            style.flex_shrink = Some(1.);
            style.flex_basis = Some(relative(0.).into());
            style.min_size.height = Some(px(0.).into());
        }
        crate::a11y::cached_view(entity, style, window)
    }

    fn render_queue(&self, large: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(live) = self.ranking() {
            return live.render_queue(window, cx).into_any_element();
        }
        let player = self.player.read(cx).view(cx);
        let (queue, index) = (player.queue().to_vec(), player.index());
        let theme = cx.theme().clone();
        let thumb = if large { 60. } else { 48. };
        let lifted = self.reorder.lifted();
        let reorderable = !crate::ymix_live::live_following(cx);
        let live_head = crate::ymix_live::live_head(cx);
        let live_cant_play = crate::ymix_live::live_cant_play(cx).is_some();
        let (cant_play_ink, cant_play_soft) =
            (crate::ymix_station_parts::cant_play_ink(cx), crate::ymix_station_parts::cant_play_soft(cx));
        let starts_live = live_head.is_some() && queue.first().and_then(QueueItem::video_id) == live_head.as_deref();
        self.queue_focus.set_entry((index < queue.len()).then_some(index), cx);
        let stops = self.queue_focus.list_stops(0..queue.len(), window, cx);
        let kept = stops.kept().into_iter().chain(lifted);
        let list = self.queue_rows.render(queue.len(), 0., kept, window, |position| {
            let item = &queue[position];
            let active = position == index;
            let live = live_head.is_some() && item.video_id() == live_head.as_deref();
            let cant_play = live && live_cant_play;
            let label = [
                live.then(|| t(Str::BadgeLive).to_owned()),
                Some(item.title.clone()),
                cant_play.then(|| t(Str::YmixCantPlayHere).to_owned()),
                item.artist.clone(),
                item.duration_label.clone(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let detail = [item.duration_label.clone(), item.artist.clone()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            let handle = reorderable.then(|| {
                div()
                    .id(("np-queue-handle", position))
                    .flex_shrink_0()
                    .text_color(if active { theme.primary } else { theme.input })
                    .child(Icon::new(MaterialIcon::DragHandle).with_size(px(QUEUE_HANDLE_ICON)))
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            view.reorder.start(position, event.position.y, window, cx);
                        }),
                    )
            });
            let menu = self.queue_item_menu(position, active, item, cx);
            let more =
                sized_action_icon(("np-queue-more", position), MaterialIcon::MoreVert, t(Str::CdMore), ICON, HIT);
            let more = self.queue_focus.menu_button(position, more, cx).text_color(theme.muted_foreground);
            let more = menu.dropdown(more, Anchor::TopRight);
            let row =
                list_item(h_flex().id(("np-queue-item", position)), position).aria_label(label).aria_selected(active);
            let queue_len = queue.len();
            let row = self.reorder.row(
                position,
                on_right_click(
                    self.queue_focus
                        .item(position, row, cx)
                        .px_2()
                        .py(px(if large { 10. } else { 8. }))
                        .gap(px(if large { 12. } else { 8. }))
                        .items_center()
                        .cursor_pointer()
                        .map(|row| match (cant_play, active) {
                            (true, _) => row.bg(cant_play_soft),
                            (false, true) => row.bg(theme.primary.opacity(0.1)),
                            (false, false) => row,
                        })
                        .map(|row| {
                            if lifted == Some(position) {
                                crate::reorder::lift(row, cx)
                            } else {
                                row.hover(|style| style.bg(theme.primary.opacity(crate::settings_view::HOVER_ALPHA)))
                            }
                        })
                        .children(handle)
                        .child(
                            div()
                                .size(px(thumb))
                                .flex_shrink_0()
                                .rounded(px(6.))
                                .overflow_hidden()
                                .bg(theme.secondary)
                                .when_some(item.display_thumbnail_url(), |frame, url| {
                                    frame.child(
                                        async_image_of(Some(art_request_sources(&url)))
                                            .size_full()
                                            .rounded(px(6.))
                                            .object_fit(ObjectFit::Cover),
                                    )
                                }),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_sm()
                                        .truncate()
                                        .font_semibold()
                                        .when(active, |text| text.text_color(theme.primary))
                                        .child(item.title.clone()),
                                )
                                .when(cant_play || !detail.is_empty(), |column| {
                                    column.child(div().min_w_0().text_xs().truncate().map(|line| {
                                        if cant_play {
                                            line.font_bold().text_color(cant_play_ink).child(t(Str::YmixCantPlayHere))
                                        } else {
                                            line.text_color(theme.muted_foreground).child(detail)
                                        }
                                    }))
                                }),
                        )
                        .child(more)
                        .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                            let modifiers = &event.keystroke.modifiers;
                            if !reorderable
                                || !modifiers.alt
                                || modifiers.platform
                                || modifiers.control
                                || modifiers.shift
                            {
                                return;
                            }
                            let target = match event.keystroke.key.as_str() {
                                "up" => position.checked_sub(1),
                                "down" => Some(position + 1).filter(|target| *target < queue_len),
                                _ => return,
                            };
                            cx.stop_propagation();
                            let Some(target) = target else { return };
                            view.reorder.moved(position, target, cx);
                            view.player.update(cx, |player, cx| player.move_item(position, target, cx));
                            window.focus(&view.queue_focus.handle(target, cx), cx);
                        }))
                        .on_click(
                            cx.listener(move |view, _, _, cx| PlayerTransport::of(&view.player).play_at(position, cx)),
                        ),
                    Some(&menu),
                ),
            );
            let heading =
                live_head.as_ref().and_then(|_| crate::ymix_brand::station_row_heading(position, starts_live, cx));
            match heading {
                Some(heading) => v_flex().w_full().child(heading).child(row).into_any_element(),
                None => row.into_any_element(),
            }
        });
        let list = stops.wrap(list.id("np-queue-list"), Some(t(Str::UpNext).into()), cx);
        let tracker = self.reorder.tracker(
            queue.len(),
            cx.listener(|view, event: &ReorderEvent, _, cx| {
                if let ReorderEvent::Moved { from, to } = *event {
                    view.player.update(cx, |player, cx| player.move_item(from, to, cx));
                }
            }),
        );
        let (rows, locate_shown, queue_len) = (self.queue_rows.clone(), self.locate_shown.clone(), queue.len());
        // The header renders before the list lays out; a scroll that changes its answer redraws it.
        let locate_check = canvas(
            move |_, window, _| {
                if playing_row_off_screen(&rows, index, queue_len, window) != locate_shown.get() {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        let (scroll, scrolled, now_playing) = (self.queue_scroll.clone(), self.queue_scrolled.clone(), cx.entity_id());
        // The pane's top is drawn before the list scrolls; a scroll that lifts or lands it redraws it.
        let lift_check = canvas(
            move |_, window, _| {
                let now = scroll.offset().y < px(0.);
                if scrolled.replace(now) != now {
                    window.on_next_frame(move |_, cx| cx.notify(now_playing));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        let queue = div()
            .id("np-queue")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.queue_scroll)
            .child(list)
            .child(locate_check)
            .children(self.render_queue_more(cx))
            .child(tracker);
        v_flex()
            .relative()
            .flex_1()
            .min_h_0()
            .child(queue)
            .child(lift_check)
            .when(self.queue_lifted(), |area| area.child(crate::shell::elevation_shadow(false)))
            .into_any_element()
    }

    /// Where focus goes once a queue page the user asked for settles: see [`LoadMoreFocus`].
    fn settle_queue_more_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let player = self.player.read(cx).view(cx);
        let more = player.more();
        let loading = more.is_some_and(|more| more.loading);
        let control_back = more.is_some_and(|more| more.error.is_some() || more.has_more);
        let loaded = player.queue().len();
        let Some(settled) = self.queue_more_focus.settle(loading, loaded, window) else { return };
        let control = control_back.then(|| self.bar_focus.handle(STOP_QUEUE_MORE, cx));
        if let Some(target) = settled.target(|index| Some(self.queue_focus.handle(index, cx)), control, None) {
            window.focus(&target, cx);
        }
    }

    /// The end of a growing queue: Load more, its progress, a failure with Retry, or the list's end
    /// (the JVM QueueMoreRow).
    fn render_queue_more(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let more = self.player.read(cx).view(cx).more().cloned()?;
        let muted = cx.theme().muted_foreground;
        let load_more = |id: &'static str, label: &'static str, view: &Self, cx: &mut Context<Self>| {
            view.bar_focus.button(
                STOP_QUEUE_MORE,
                Button::new(id).outline().rounded_full().small().label(label).on_click(cx.listener(
                    |view, _, window, cx| {
                        let loaded = view.player.read(cx).view(cx).queue().len();
                        view.queue_more_focus.start(loaded, window, cx);
                        view.player.update(cx, |player, cx| player.load_more(cx));
                    },
                )),
                cx,
            )
        };
        let content = if more.loading && self.queue_more_focus.pending() {
            let row = h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new())
                .child(div().text_size(px(13.)).text_color(muted).child(t(Str::QueueLoadingMore)));
            self.queue_more_focus.indicator("np-queue-loading", t(Str::QueueLoadingMore), row, cx).into_any_element()
        } else if more.loading {
            h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new())
                .child(announced("np-queue-loading", t(Str::QueueLoadingMore)).text_size(px(13.)).text_color(muted))
                .into_any_element()
        } else if let Some(code) = &more.error {
            v_flex()
                .items_center()
                .gap_1()
                .child(alert("np-queue-failed", t(Str::QueueLoadFailed)).text_size(px(13.)).text_color(muted))
                .child(
                    crate::a11y::label("np-queue-error", crate::queue_source::error_text(code))
                        .text_xs()
                        .text_center()
                        .text_color(muted.opacity(0.7)),
                )
                .child(div().pt_1().child(load_more("np-queue-retry", t(Str::Retry), self, cx)))
                .into_any_element()
        } else if more.has_more {
            load_more("np-queue-load-more", t(Str::QueueLoadMore), self, cx).into_any_element()
        } else {
            crate::a11y::label("np-queue-end", t(Str::QueueEnd)).text_size(px(13.)).text_color(muted).into_any_element()
        };
        Some(h_flex().w_full().justify_center().p_4().child(content).into_any_element())
    }
}

impl Render for NowPlaying {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_video_layer(window, cx);
        #[cfg(not(target_os = "macos"))]
        if let Some(layer) = &self.video_layer
            && let Err(error) = layer.refresh(window)
        {
            let log = &cx.global::<AppGraph>().log;
            log.warn("video picture could not leave the atlas", Some(error.as_ref()));
        }
        self.settle_queue_more_focus(window, cx);
        let painted = self.video_box.get();
        if painted.0 > 0 && painted != self.reported_box {
            self.reported_box = painted;
            self.playback.update(cx, |playback, cx| playback.set_viewport(painted.0, painted.1, cx));
        }
        self.keyboard_in_controls.set(window.last_input_was_keyboard() && self.overlay_focus.has_focus(window));
        if self.fullscreen {
            if window.is_fullscreen() {
                self.fullscreen_confirmed = true;
            } else if self.fullscreen_confirmed {
                self.end_fullscreen();
            }
        }
        let Some(current) = self.player.read(cx).view(cx).current().cloned() else { return div().into_any_element() };
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        self.landscape = width > height && width >= 640.;
        if !self.video_only() {
            self.video_fill = false;
        }
        if self.video_only() {
            return div()
                .size_full()
                .capture_key_down(cx.listener(Self::key_shows_controls))
                .child(self.render_video(&current, true, cx))
                .into_any_element();
        }
        let theme = cx.theme().clone();
        let top_bar = self.cached_part(PanePart::TopBar, window, cx);
        if self.landscape {
            let pane = (0.3 * width).clamp(320., 480.).min(width / 2.);
            let queue = self.cached_part(PanePart::Queue { large: pane >= 380. }, window, cx);
            let video = self.render_video(&current, true, cx);
            let top_ground =
                if self.queue_lifted() { crate::ymix_view::Tones::of(cx).surface_elevated } else { theme.background };
            return h_flex()
                .size_full()
                .capture_key_down(cx.listener(Self::key_shows_controls))
                .child(div().flex_1().min_w_0().h_full().child(video))
                .child(
                    v_flex()
                        .w(px(pane))
                        .h_full()
                        .flex_shrink_0()
                        .bg(theme.background)
                        .border_l_1()
                        .border_color(theme.border)
                        .child(div().flex_shrink_0().bg(top_ground).child(top_bar))
                        .child(queue),
                )
                .into_any_element();
        }
        let video = self.render_video(&current, false, cx);
        let queue = self.cached_part(PanePart::Queue { large: false }, window, cx);
        let artist = self.artist_line(STOP_CHANNEL, &current, cx);
        v_flex()
            .size_full()
            .capture_key_down(cx.listener(Self::key_shows_controls))
            .child(div().bg(theme.background).child(top_bar))
            .child(video)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .bg(theme.background)
                    .child(
                        v_flex()
                            .items_center()
                            .px(px(20.))
                            .pt(px(18.))
                            .pb_1()
                            .child(div().font_semibold().truncate().child(current.title.clone()))
                            .when_some(artist, |column, artist| {
                                column.child(
                                    div()
                                        .max_w_full()
                                        .pt_1()
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child(artist),
                                )
                            }),
                    )
                    .child(queue),
            )
            .into_any_element()
    }
}

/// No part of the playing row `index` is on screen; false while the queue has no playing row or has
/// not been laid out.
fn playing_row_off_screen(rows: &LazyRows, index: usize, queue_len: usize, window: &Window) -> bool {
    index < queue_len && rows.visible_rows(window).is_some_and(|visible| !visible.contains(&index))
}
