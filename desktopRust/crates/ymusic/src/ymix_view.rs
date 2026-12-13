//! The ymix section (the JVM `YmixScreen`): the watched room's live track, what plays next, the
//! ranking with votes and the room's chat, laid out by the window's size (`ymix_layout`). Listening
//! needs nothing; voting and chat need the ymusic account, whose dialogs open from here.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use futures::FutureExt;
use futures::future::LocalBoxFuture;

use gpui_kit::base::actions::Confirm;
use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_kit::component::input::{InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use regex::Regex;
use ym_common::log::Logger;
use ym_engine::yt::YtFeedItem;
use ym_engine::{DynamicEngine, EngineError};
use ym_i18n::{Plural, Str, plural, t, tf};
use ym_image_loader::async_image::async_image_of;
use ym_ymix::{
    GLOBAL_ROOM, REFUSAL_PREFIX, YmixCandidate, YmixChatMessage, YmixConnection, YmixError, YmixMe, YmixMyVotes,
    YmixPlay, YmixRefusal, YmixRoom, YmixRoomInfo, YmixRoomState, YmixStore, YmixVideoMeta, YmixViewer, filter,
};
use ym_ymusic_account::{YmusicAccount, YmusicAccountState, YmusicAccounts};

use crate::a11y::{FocusList, SliderStop, alert, announced, heading, is_menu_key, label, list_item};
use crate::action_icon::{action_icon, auto_mirrored, sized_action_icon};
use crate::assets::MaterialIcon;
use crate::elevated_dialog::{
    DEFAULT_WIDTH, ROW_HORIZONTAL, button_bar, chrome, press, scroll_body, text_button, title_bar,
};
use crate::graph::{AppGraph, on_core};
use crate::item_menu::{ItemMenu, on_right_click};
use crate::lazy_rows::LazyRows;
use crate::mini_player::clock;
use crate::reorder::Reorder;
use crate::spinner::Spinner;
use crate::spring::Spring;
use crate::ymix_ambience::{PHONE_STRENGTH, YmixAmbience, ambience_art};
use crate::ymix_badges::{badge_chip, badge_colors, badge_donor_name};
use crate::ymix_brand::{chip_text, live_dot, ymix_brand_green, ymix_mark_in, ymix_mark_pulsing};
use crate::ymix_live::{YmixLive, ymix_thumbnail_url};
use crate::ymusic_account_dialog::{AccountPagesEvent, AccountYmix, YmusicAccountDialog, YmusicAccountPages, follow};
use crate::ymusic_captcha_dialog::{CaptchaOutcome, YmusicCaptchaDialog};
use crate::youtube_thumbnails::{art_request_sources, thumb_request_sources};

/// The ymix room last picked (`global` or a country code); empty = global. The JVM `AppSettings.ymixRoom`.
const ROOM_KEY: &str = "ymix.room";
/// The one-time "click +1 · right-click to choose how many" hint was shown. The JVM `AppSettings.ymixVoteHintShown`.
const VOTE_HINT_KEY: &str = "ymix.voteHintShown";
const NO_CODE: &str = "R97101";
const CLOCK_TICK: Duration = Duration::from_millis(1_000);
/// Text runs at Compose's natural line height, as the JVM app's does, not gpui's default of 1.618.
const NATURAL_LINE: f32 = 1.2;
/// The service counts a message's code points, as `chars` does.
const CHAT_MAX_CHARS: usize = 200;
const CHAT_MAX_LINES: usize = 4;
/// The composer counts down the characters left from here.
const CHAT_CHARS_LEFT_SHOWN: usize = 20;
/// What the service takes out of a message.
static CHAT_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:https?://|www\.)\S|\b[a-z0-9-]+\.(?:com|net|org|io|me|ly|gg|xyz|co|tv|app|link|site|info|biz|ru|id|in|br|vn|to|cc|us|uk|be|ws|top|live|shop|club)\b",
    )
    .expect("CHAT_LINK")
});
/// How many of the plays seen the chat keeps among its messages.
const MAX_CHAT_PLAYS: usize = 20;
/// The shortest run of plays, with no message between them, that the chat folds into one line.
const MIN_FOLDED_PLAYS: usize = 3;

const ROW_THUMB: (f32, f32) = (56., 32.);
const COMPACT_THUMB: (f32, f32) = (48., 28.);
const SEARCH_THUMB: (f32, f32) = (96., 54.);
const VOTE_BOX_WIDTH: f32 = 48.;
const VOTE_BOX_HEIGHT: f32 = 52.;
/// The vote ticker (the JVM `VoteBox`): each slide, and the whole run (slide, hold, slide).
const VOTE_SLIDE: Duration = Duration::from_millis(220);
const VOTE_TICKER: Duration = Duration::from_millis(1100);
/// How long a run's "+N" holds after its last slide in, before the count slides back (the JVM `VOTE_HOLD_MS`).
const VOTE_HOLD: Duration = VOTE_TICKER.saturating_sub(VOTE_SLIDE).saturating_sub(VOTE_SLIDE);
/// How long a ranking row ignores taps after its rank changed: its glide, plus a moment for the pointer to
/// settle (the JVM `VOTE_MOVE_GUARD_MS`).
const VOTE_MOVE_GUARD: Duration = crate::reorder::GLIDE.saturating_add(Duration::from_millis(500));
const COMPACT_VOTE_BOX: f32 = 44.;
const NOMINATE_HEIGHT: f32 = 48.;
/// The tickets strip over the ranking: its height, the divider in it, its icon, Get more and the refill ring.
const TICKETS_STRIP_HEIGHT: f32 = 48.;
const STRIP_DIVIDER: f32 = 20.;
const TICKET_ICON: f32 = 18.;
const GET_MORE_HEIGHT: f32 = 34.;
const RING_STROKE: f32 = 2.5;
const AVATAR: f32 = 32.;
const COMPACT_AVATAR: f32 = 30.;
const TAB_HEIGHT: f32 = 36.;
const COMPACT_TAB_HEIGHT: f32 = 30.;
const NEXT_THUMB: f32 = 44.;
const COMPACT_NEXT_THUMB: f32 = 36.;
const PILL_THUMB: f32 = 32.;
const PILL_ICON: f32 = 18.;
/// The lock before "UP NEXT", the caption's height.
const CAPTION_ICON: f32 = 12.;
/// Off the spacing scale: the mockups' gap between the blocks under the picture.
const BLOCK_GAP: f32 = 12.;
const PANEL_CORNER: f32 = 18.;
const MARGIN_EXPANDED: f32 = 24.;
/// Landscape: the player side's share of the width (the rest is Ranking | Chat), and its art's smallest size.
const LANDSCAPE_PLAYER_SHARE: f32 = 0.4;
const RADIO_ART_LANDSCAPE_MIN: f32 = 88.;
/// Landscape's player side from this height shows the player column (art over title) instead of the radio card.
const LANDSCAPE_COLUMN_FROM: f32 = 360.;
/// The radio art: the phone's card, the player column's, and from `RADIO_ART_LARGE_FROM` the large one.
const RADIO_ART_PHONE: f32 = 136.;
const RADIO_ART: f32 = 240.;
const RADIO_ART_LARGE: f32 = 280.;
const RADIO_ART_LARGE_FROM: f32 = 1400.;
const RADIO_CORNER: f32 = 22.;
const RADIO_PROGRESS_HEIGHT: f32 = 5.;
const PLAYER_COLUMN_WIDTH: f32 = 440.;
/// Window widths: the player column beside the tabs (below it, the phone's one column), then three columns.
const PLAYER_TABS_FROM: f32 = 890.;
/// A window wider than tall takes the player column beside the tabs from this narrower width.
const PLAYER_TABS_LANDSCAPE_FROM: f32 = 710.;
const THREE_COLUMNS_FROM: f32 = 1500.;
/// A window wider than tall and lower than this lays out as a phone in landscape: the player column needs more.
const LANDSCAPE_BELOW_HEIGHT: f32 = 600.;
/// The connection states: the joining bar, the offline marks, Try again and the reconnecting bar.
const JOINING_BAR_WIDTH: f32 = 160.;
const JOINING_BAR_HEIGHT: f32 = 3.;
const JOINING_SWEEP: Duration = Duration::from_millis(1_400);
/// The joining bar's sweeping segment, as a fraction of its track.
const JOINING_SEGMENT: f32 = 0.4;
const OFFLINE_ICON: f32 = 36.;
const OFFLINE_LIST_ICON: f32 = 32.;
const RETRY_BUTTON_HEIGHT: f32 = 40.;
const RECONNECTING_BAR_HEIGHT: f32 = 36.;
/// The least chat a phone shows under the radio card on opening the chat tab; with less, the card collapses.
const PORTRAIT_CHAT_MIN_SHOWN: f32 = 240.;
/// A drop shorter than this (a network hand-over) shows no bar.
const RECONNECTING_BAR_DELAY: Duration = Duration::from_millis(2_000);
/// The join button over the thumbnail before the room plays here.
const JOIN_BUTTON: f32 = 64.;
const JOIN_ICON: f32 = 36.;
/// The scrim over the player card before the room plays here.
const JOIN_SCRIM: f32 = 0.35;
/// The chat list this close to its end still counts as at its newest line.
const CHAT_END_SLACK: f32 = 1.;
/// Landscape's player side narrower than this drops the radio card's art and what's next's caption.
const LANDSCAPE_ART_FROM: f32 = 345.;
/// The smallest the player column's radio art gets.
const ART_MIN: f32 = 64.;
const BUTTON_HEIGHT: f32 = 44.;
const RANK_ROW_ESTIMATE: f32 = 64.;
const RANK_WIDTH: f32 = 20.;
/// The #1 card while the head of the chart heads for a lock-in: its corner, edge, and how far it reaches past
/// a row's content padding on each side.
const LEADER_CORNER: f32 = 14.;
const LEADER_EDGE: f32 = 1.5;
const LEADER_EDGE_ALPHA: f32 = 0.45;
const LEADER_OUTSET: f32 = 6.;
/// The leader's countdown in its last stretch: amber in both themes.
const LEADER_URGENT: u32 = 0xF5A524;
const LEAD_URGENT_MS: i64 = 30_000;
/// Now Playing's queue: the RANKING label's sides and its gap above, and a playing card line's least height.
const QUEUE_INSET: f32 = 20.;
const RANKING_LABEL_TOP: f32 = 18.;
const PLAYING_LINE_HEIGHT: f32 = 44.;
const CHAT_ROW_ESTIMATE: f32 = 52.;
const CHAT_AVATAR: f32 = 32.;
/// Under the chat: the composer's pill with the send button in it, and the bar inviting who can't write
/// (the JVM `YmixMetrics`).
const COMPOSER_HEIGHT: f32 = 44.;
const CHAT_BAR_INSET: f32 = 12.;
const SEND_BUTTON: f32 = 36.;
const SEND_ICON: f32 = 18.;
/// The paper plane's weight sits left of its middle.
const SEND_ICON_SHIFT: f32 = 2.;
const INVITE_CORNER: f32 = 18.;
const INVITE_PLATE: f32 = 36.;
const INVITE_ICON: f32 = 19.;
const SEARCH_ROW_ESTIMATE: f32 = 72.;
const AVATAR_COLORS: [u32; 7] = [0x5B6CB8, 0xB8456B, 0x2F8A6B, 0x9A5B2F, 0x6B6B6B, 0x7A4FB0, 0x2F6F9A];

const BAR_MENU: usize = 0;
const BAR_ROOM: usize = 1;
const BAR_ACCOUNT: usize = 2;
const STOP_JOIN: usize = 0;
const STOP_LIVE: usize = 1;
const STOP_TAB_RANKING: usize = 2;
const STOP_TAB_CHAT: usize = 3;
const STOP_FIND: usize = 4;
const STOP_SIGN_IN: usize = 5;
const STOP_CHAT_FIELD: usize = 6;
const STOP_CHAT_SEND: usize = 7;
const STOP_GET_MORE: usize = 8;
const STOP_CHAT_INVITE: usize = 9;
const STOP_RETRY: usize = 10;

/// How the room lays out, by the window's size (F-*.dc.html; the JVM `YmixLayout`).
#[derive(Clone, Copy, PartialEq)]
enum YmixLayout {
    Portrait,
    Landscape,
    PlayerTabs,
    ThreeColumns,
}

fn ymix_layout(window: &Window) -> YmixLayout {
    let viewport = window.viewport_size();
    let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
    if width > height && height < LANDSCAPE_BELOW_HEIGHT {
        YmixLayout::Landscape
    } else if width >= THREE_COLUMNS_FROM {
        YmixLayout::ThreeColumns
    } else if width >= PLAYER_TABS_FROM || (width > height && width >= PLAYER_TABS_LANDSCAPE_FROM) {
        YmixLayout::PlayerTabs
    } else {
        YmixLayout::Portrait
    }
}

/// What the shell does for the screen.
pub enum YmixEvent {
    OpenDrawer,
}

/// The screen's own colors (the JVM `YmixGreen` and friends) and the palette inks it uses.
#[derive(Clone, Copy)]
/// The ymix screen's colours: it follows the app's accent; only the ymix mark keeps the brand green.
struct Tones {
    accent: Hsla,
    on_accent: Hsla,
    accent_soft: Hsla,
    refusal_ink: Hsla,
    accent_ink: Hsla,
    accent_on_picture: Hsla,
    tab_selected: Hsla,
    video_ground: Hsla,
    field_pill: Hsla,
    ink_strong: Hsla,
    ink: Hsla,
    ink_muted: Hsla,
    ink_soft: Hsla,
    ink_faint: Hsla,
    warn_ink: Hsla,
    warn_soft: Hsla,
    settings_card: Hsla,
    surface: Hsla,
    surface_dim: Hsla,
    surface_elevated: Hsla,
    divider: Hsla,
    outline: Hsla,
    placeholder: Hsla,
    badge_scrim: Hsla,
}

impl Tones {
    fn of(cx: &App) -> Self {
        let theme = cx.theme();
        let dark = theme.mode.is_dark();
        let hex =
            |dark_value: u32, light_value: u32| -> Hsla { rgb(if dark { dark_value } else { light_value }).into() };
        Self {
            accent: theme.primary,
            on_accent: theme.primary_foreground,
            accent_soft: theme.background.blend(theme.primary.opacity(if dark { 0.22 } else { 0.08 })),
            refusal_ink: hex(0xF97066, 0xB42318),
            accent_ink: if dark { theme.primary.blend(white().opacity(0.35)) } else { theme.primary },
            accent_on_picture: theme.primary.blend(white().opacity(0.35)),
            tab_selected: if dark { rgb(0x525252).into() } else { theme.background },
            video_ground: rgb(0x151515).into(),
            field_pill: hex(0x3F3F3F, 0xF1F1F1),
            ink_strong: hex(0xEDEDED, 0x222222),
            ink: hex(0xE2E2E2, 0x333333),
            ink_muted: hex(0xC6C6C6, 0x555555),
            ink_soft: hex(0xB2B2B2, 0x666666),
            ink_faint: hex(0x7E7E7E, 0x9A9A9A),
            warn_ink: hex(0xF6C9A6, 0x6B2F0A),
            warn_soft: hex(0x3D261A, 0xFCEBDD),
            settings_card: theme.secondary,
            surface: theme.background,
            surface_dim: cx.global::<crate::settings_view::CardTones>().ground,
            surface_elevated: cx.global::<crate::settings_view::ChromeTones>().lifted,
            divider: theme.border,
            outline: theme.input,
            placeholder: theme.muted,
            badge_scrim: rgba(0x000000B8).into(),
        }
    }
}

/// A failure for the user: a refusal as its own sentence, otherwise network / "Something went wrong
/// (R…)" (the JVM `ymixErrorText`).
pub(crate) fn ymix_error_text(error: &YmixError, chat: bool) -> String {
    let code = error.code().unwrap_or_else(|| NO_CODE.to_owned());
    match code.strip_prefix(REFUSAL_PREFIX).and_then(|reason| refusal_text(reason, chat)) {
        Some(text) => t(text).to_owned(),
        None if code == "network" => t(Str::ErrorNetwork).to_owned(),
        None => tf(Str::ErrorGeneric, &[&code]),
    }
}

/// A vote's failure for the user: as [`ymix_error_text`], and a cooldown refusal says when votes open.
fn vote_error_text(error: &YmixError, server_now: i64) -> String {
    if let YmixError::Refusal(refusal) = error
        && refusal.reason == "cooldown"
        && let Some(until) = refusal.until.filter(|until| *until > server_now)
    {
        return tf(Str::YmixErrorCooldown, &[&minutes_label(until - server_now)]);
    }
    ymix_error_text(error, false)
}

fn refusal_text(reason: &str, chat: bool) -> Option<Str> {
    Some(match reason {
        "unknown_room" => Str::YmixErrorUnknownRoom,
        "unauthorized" => Str::YmixErrorSignedOut,
        "no_ticket" => Str::YmixErrorNoTicket,
        "refund_blocked" => Str::YmixErrorRefundBlocked,
        "room_not_allowed" => Str::YmixErrorRoomNotAllowed,
        "vote_banned" => Str::YmixErrorVoteBanned,
        "locked" => Str::YmixErrorLocked,
        "cooldown" => Str::YmixErrorCooldownGeneric,
        "not_found" => Str::YmixErrorNotFound,
        "not_music" => Str::YmixErrorNotMusic,
        "too_short" => Str::YmixErrorTooShort,
        "too_long" if chat => Str::YmixErrorChatTooLong,
        "too_long" => Str::YmixErrorTooLong,
        "live" => Str::YmixErrorLive,
        "age" => Str::YmixErrorAge,
        "region" => Str::YmixErrorRegion,
        "blocked" => Str::YmixErrorBlocked,
        "not_premium" => Str::YmixChatJoinBody,
        "muted" => Str::YmixErrorMuted,
        "too_fast" => Str::YmixErrorTooFast,
        "empty" => Str::YmixErrorChatEmpty,
        "unknown_message" => Str::YmixErrorUnknownMessage,
        "too_many" => Str::YmixErrorTooMany,
        "unavailable" | "not_leader" | "meta_required" => Str::YmixErrorUnavailable,
        _ => return None,
    })
}

/// A network failure is the user's environment, worth a warning; anything else is captured.
pub(crate) fn capture_unless_environmental(log: &Logger, error: &YmixError, message: &str) {
    if error.is_network() {
        log.warn(message, Some(error));
    } else {
        log.capture_error(message, error);
    }
}

/// Redraws the view every `CLOCK_TICK`, for the room's clock; dropping the task stops it.
fn clock_tick<V: 'static>(cx: &mut Context<V>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(CLOCK_TICK).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                return;
            }
        }
    })
}

/// 1-based ranks: the chart's position.
fn rank_numbers(top: &[Arc<YmixCandidate>]) -> Vec<Option<usize>> {
    (1..=top.len()).map(Some).collect()
}

pub(crate) fn format_count(count: i32) -> String {
    let digits = count.to_string();
    if count < 1000 {
        return digits;
    }
    let reversed: Vec<char> = digits.chars().rev().collect();
    let grouped: Vec<String> = reversed.chunks(3).map(|chunk| chunk.iter().collect()).collect();
    grouped.join(",").chars().rev().collect()
}

/// Whole minutes, rounded up: "42 min".
fn minutes_label(ms: i64) -> i64 {
    ((ms + 59_999) / 60_000).max(1)
}

/// Java's `String.hashCode`, which picks the JVM app's avatar color for a name.
fn java_hash(text: &str) -> i32 {
    text.encode_utf16().fold(0i32, |hash, unit| hash.wrapping_mul(31).wrapping_add(i32::from(unit as i16) & 0xFFFF))
}

fn avatar_color(name: &str) -> Hsla {
    rgb(AVATAR_COLORS[((java_hash(name) & i32::MAX) as usize) % AVATAR_COLORS.len()]).into()
}

fn avatar(name: &str, size: f32) -> Div {
    badge_avatar(name, size, avatar_color(name), white())
}

/// A name's initial on a round plate; a badge holder's in its badge's colour.
fn badge_avatar(name: &str, size: f32, plate: Hsla, ink: Hsla) -> Div {
    let initial = name.chars().next().map(|first| first.to_uppercase().collect::<String>()).unwrap_or_default();
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .bg(plate)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(size * 0.44))
        .font_bold()
        .text_color(ink)
        .child(initial)
}

/// How long ago a message was: by the minute under an hour, then hours, then days.
fn chat_age(age_ms: i64) -> String {
    let minutes = age_ms / 60_000;
    match minutes {
        ..1 => t(Str::YmixChatNow).to_owned(),
        1..60 => tf(Str::YmixChatMinutesAgo, &[&minutes]),
        60..1440 => tf(Str::YmixChatHoursAgo, &[&(minutes / 60)]),
        _ => tf(Str::YmixChatDaysAgo, &[&(minutes / 1440)]),
    }
}

/// One line of the chat: a message, or a play that began between messages (`current`: the one playing).
#[derive(Clone)]
enum ChatEntry {
    Message(Arc<YmixChatMessage>),
    Played(YmixPlay, bool),
    /// Ended plays in a row, shown as one line until the reader opens it.
    FoldedPlays(Vec<YmixPlay>),
}

impl ChatEntry {
    fn at(&self) -> i64 {
        match self {
            Self::Message(message) => message.at,
            Self::Played(play, _) => play.starts_at,
            Self::FoldedPlays(plays) => plays[0].starts_at,
        }
    }
}

/// The room's messages with the plays this screen saw start, in time order (a play before messages of its own
/// time); a play older than the oldest message is left out unless it is the current one.
fn chat_entries(chat: &[Arc<YmixChatMessage>], now_seq: Option<i64>, seen: &[YmixPlay]) -> Vec<ChatEntry> {
    let oldest = chat.first().map_or(i64::MIN, |message| message.at);
    let mut entries: Vec<ChatEntry> = seen
        .iter()
        .filter(|play| play.starts_at >= oldest || Some(play.seq) == now_seq)
        .map(|play| ChatEntry::Played(play.clone(), Some(play.seq) == now_seq))
        .chain(chat.iter().cloned().map(ChatEntry::Message))
        .collect();
    entries.sort_by_key(|entry| (entry.at(), matches!(entry, ChatEntry::Message(_))));
    entries
}

/// `entries` with each run of `MIN_FOLDED_PLAYS` or more ended plays, no message between them, as one
/// [`ChatEntry::FoldedPlays`], unless `opened` holds the run's first seq. The current play never folds.
fn fold_plays(entries: Vec<ChatEntry>, opened: &HashSet<i64>) -> Vec<ChatEntry> {
    let mut lines = Vec::with_capacity(entries.len());
    let mut run: Vec<YmixPlay> = Vec::new();
    let end_run = |run: &mut Vec<YmixPlay>, lines: &mut Vec<ChatEntry>| {
        if run.len() >= MIN_FOLDED_PLAYS && !opened.contains(&run[0].seq) {
            lines.push(ChatEntry::FoldedPlays(std::mem::take(run)));
        } else {
            lines.extend(run.drain(..).map(|play| ChatEntry::Played(play, false)));
        }
    };
    for entry in entries {
        match entry {
            ChatEntry::Played(play, false) => run.push(play),
            entry => {
                end_run(&mut run, &mut lines);
                lines.push(entry);
            }
        }
    }
    end_run(&mut run, &mut lines);
    lines
}

/// What the chat's lines are built from: they are rebuilt only when it changes.
type ChatKey = (usize, Option<i64>, Option<i64>, Option<i64>, usize, Option<i64>, usize);

fn duration_tag(text: String, tones: Tones) -> Div {
    div()
        .absolute()
        .bottom(px(2.))
        .right(px(2.))
        .px(px(4.))
        .rounded(px(3.))
        .bg(tones.badge_scrim)
        .text_size(px(10.))
        .text_color(white())
        .layout_direction(LayoutDirection::Ltr)
        .child(text)
}

fn row_thumb(video_id: &str, duration_ms: i64, (width, height): (f32, f32), tones: Tones) -> Div {
    div()
        .relative()
        .w(px(width))
        .h(px(height))
        .flex_shrink_0()
        .rounded(px(6.))
        .overflow_hidden()
        .bg(tones.placeholder)
        .child(
            async_image_of(Some(art_request_sources(&ymix_thumbnail_url(video_id))))
                .size_full()
                .rounded(px(6.))
                .object_fit(ObjectFit::Cover),
        )
        .when(duration_ms > 0, |thumb| thumb.child(duration_tag(clock(duration_ms), tones)))
}

/// What a row's vote box shows (the JVM `VoteBoxState`).
#[derive(Clone, Copy, PartialEq)]
enum VoteBoxState {
    /// Tap to vote; the song's votes, `None` for a song not in the ranking ("Vote").
    Votable(Option<i32>),
    /// The account's tickets are on it: the song's count, how many of them are the account's, and how many
    /// of those are put in its run of votes. A tap adds one more.
    Voted(Option<i32>, i32, i32),
    /// Votes open again in this many ms.
    Cooling(i64),
    /// The count only: this account can't vote here, and a tap says why.
    Closed(i32),
    /// The count only, greyed: the live channel is reconnecting, so votes wait.
    Paused(i32),
}

impl VoteBoxState {
    fn tappable(self) -> bool {
        matches!(self, Self::Votable(_) | Self::Voted(..) | Self::Closed(_))
    }

    fn spoken(self) -> String {
        match self {
            Self::Votable(Some(count)) => plural(Plural::YmixCdVote, i64::from(count), &[&format_count(count)]),
            Self::Votable(None) => t(Str::YmixVote).to_owned(),
            Self::Voted(count, mine, pending) => {
                let voted = match count {
                    Some(count) => plural(Plural::YmixCdVoted, i64::from(count), &[&format_count(count)]),
                    None => t(Str::YmixVoted).to_owned(),
                };
                let mine = (mine > 0).then(|| plural(Plural::YmixVoteYours, i64::from(mine), &[&mine]));
                let pending = (pending > 0).then(|| {
                    format!("+{}", plural(Plural::YmixTicketCount, i64::from(pending), &[&format_count(pending)]))
                });
                [Some(voted), mine, pending].into_iter().flatten().collect::<Vec<_>>().join(", ")
            }
            Self::Cooling(left) => {
                let minutes = minutes_label(left);
                plural(Plural::YmixCdCooldown, minutes, &[&minutes])
            }
            Self::Closed(count) | Self::Paused(count) => {
                plural(Plural::YmixVoteCount, i64::from(count), &[&format_count(count)])
            }
        }
    }
}

/// A text moving in a vote box: from `from` to `to` (each its offset as a share of the box's width, and its
/// opacity), eased over [`VOTE_SLIDE`] from `started`.
struct SlideLayer {
    text: String,
    from: (f32, f32),
    to: (f32, f32),
    started: Instant,
}

impl SlideLayer {
    fn at(&self, now: Instant) -> (f32, f32) {
        let step =
            ease_out_quint()((now.duration_since(self.started).as_secs_f32() / VOTE_SLIDE.as_secs_f32()).min(1.));
        (self.from.0 + (self.to.0 - self.from.0) * step, self.from.1 + (self.to.1 - self.from.1) * step)
    }

    fn done(&self, now: Instant) -> bool {
        now.duration_since(self.started) >= VOTE_SLIDE
    }
}

/// Where a text comes in from, rests and leaves to.
const SLIDE_IN: (f32, f32) = (1., 0.);
const SLIDE_REST: (f32, f32) = (0., 1.);
const SLIDE_OUT: (f32, f32) = (-1., 0.);

/// What a vote box shows and the texts moving in it while it slides, the one coming in last (the JVM `VoteBox`'s
/// `AnimatedContent`: a change mid-slide turns the text coming in around from where it is, the ones leaving go
/// on); `drawn`: the box was drawn since the list's last render.
struct ShownText {
    text: String,
    layers: Vec<SlideLayer>,
    drawn: bool,
}

/// One list's vote box slides, by video: a change of the shown text to or from a run's "+N" slides (the new
/// text in from the right as the old one leaves left), a plain change of the count doesn't. A box keeps its
/// text only while it is drawn on every render, like the JVM row's `AnimatedContent`: one that comes back
/// into view, or out of cooling, shows its text without a slide.
#[derive(Clone, Default)]
struct VoteTickers(Rc<RefCell<HashMap<String, ShownText>>>);

impl VoteTickers {
    /// The tickers of the list drawn under `key`, once per render of it; they go with the list's first
    /// render missed.
    fn of(key: &'static str, window: &mut Window, cx: &mut App) -> Self {
        let tickers = window.use_keyed_state(key, cx, |_, _| Self::default()).read(cx).clone();
        tickers.0.borrow_mut().retain(|_, shown| std::mem::take(&mut shown.drawn));
        tickers
    }

    /// Notes that `video_id`'s box shows `state`; the slide to draw, while one runs.
    fn slide(&self, video_id: &str, state: VoteBoxState) -> Option<VoteSlide> {
        let mut shown = self.0.borrow_mut();
        if matches!(state, VoteBoxState::Cooling(_)) {
            shown.remove(video_id);
            return None;
        }
        let text = vote_box_text(state);
        let now = Instant::now();
        let entry = shown.entry(video_id.to_owned()).or_insert_with(|| ShownText {
            text: text.clone(),
            layers: Vec::new(),
            drawn: true,
        });
        entry.drawn = true;
        if entry.text != text {
            let slides = entry.text.starts_with('+') || text.starts_with('+');
            let old = std::mem::replace(&mut entry.text, text.clone());
            if slides {
                match entry.layers.last_mut() {
                    Some(coming) => {
                        coming.from = coming.at(now);
                        coming.to = SLIDE_OUT;
                        coming.started = now;
                    }
                    None => entry.layers.push(SlideLayer { text: old, from: SLIDE_REST, to: SLIDE_OUT, started: now }),
                }
                entry.layers.push(SlideLayer { text: text.clone(), from: SLIDE_IN, to: SLIDE_REST, started: now });
            } else if let Some(coming) = entry.layers.last_mut() {
                coming.text = text.clone();
            }
        }
        let last = entry.layers.len().saturating_sub(1);
        let mut index = 0;
        entry.layers.retain(|layer| {
            let keep = index == last || !layer.done(now);
            index += 1;
            keep
        });
        if entry.layers.iter().all(|layer| layer.done(now)) {
            entry.layers.clear();
            return None;
        }
        Some(VoteSlide {
            layers: entry
                .layers
                .iter()
                .map(|layer| {
                    let (offset, opacity) = layer.at(now);
                    (layer.text.clone(), offset, opacity)
                })
                .collect(),
        })
    }

    /// Asks for the next frame while a box of the list slides.
    fn animate(&self, window: &Window) {
        let now = Instant::now();
        let sliding =
            self.0.borrow().values().any(|shown| shown.drawn && shown.layers.iter().any(|layer| !layer.done(now)));
        if sliding {
            window.request_animation_frame();
        }
    }
}

/// A vote box's texts in motion: each with its offset (a share of the box's width) and opacity now. Timed here,
/// not by gpui's animation: the app turns gpui's reduce-motion flag on, and the slide plays even under the OS's.
struct VoteSlide {
    layers: Vec<(String, f32, f32)>,
}

/// The text a vote box shows: a run's "+N", else the count, else Vote / Voted.
fn vote_box_text(state: VoteBoxState) -> String {
    match state {
        VoteBoxState::Voted(_, _, pending) if pending > 0 => format!("+{pending}"),
        VoteBoxState::Votable(Some(count)) | VoteBoxState::Voted(Some(count), ..) => format_count(count),
        VoteBoxState::Voted(None, ..) => t(Str::YmixVoted).to_owned(),
        VoteBoxState::Votable(None) => t(Str::YmixVote).to_owned(),
        VoteBoxState::Closed(count) | VoteBoxState::Paused(count) => format_count(count),
        VoteBoxState::Cooling(_) => String::new(),
    }
}

fn vote_box_face(state: VoteBoxState, compact: bool, slide: Option<VoteSlide>, tones: Tones) -> Div {
    let ink = match state {
        VoteBoxState::Voted(..) => tones.on_accent,
        VoteBoxState::Cooling(_) | VoteBoxState::Closed(_) => tones.ink_soft,
        VoteBoxState::Paused(_) => tones.ink_faint,
        _ => tones.ink_strong,
    };
    let face = v_flex().items_center().justify_center().gap(px(1.)).text_color(ink);
    let count_size = if compact { 12. } else { 13. };
    let words = [t(Str::YmixVote), t(Str::YmixVoted)];
    let styled = move |text: String| {
        let (size, weight) = if text.starts_with('+') {
            (count_size, FontWeight::EXTRA_BOLD)
        } else if words.contains(&text.as_str()) {
            (11., FontWeight::MEDIUM)
        } else {
            (count_size, FontWeight::BOLD)
        };
        div().text_size(px(size)).font_weight(weight).child(text)
    };
    match state {
        VoteBoxState::Cooling(left) => face
            .child(Icon::new(MaterialIcon::ScheduleOutlined).size(px(18.)).text_color(ink))
            .child(div().text_size(px(12.)).font_bold().child(tf(Str::YmixCooldownBox, &[&minutes_label(left)]))),
        _ => {
            let face = face.child(Icon::new(MaterialIcon::KeyboardArrowUp).size(px(22.)).text_color(ink));
            let text = vote_box_text(state);
            let Some(slide) = slide else { return face.child(styled(text)) };
            let (width, _) = vote_box_size(compact);
            let layer = move |label: Div| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(px(width))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(label)
            };
            face.child(div().relative().w(px(width)).h(px(count_size + 6.)).overflow_hidden().children(
                slide.layers.into_iter().map(move |(shown, offset, opacity)| {
                    layer(styled(shown)).left(px(offset * width)).text_color(ink.opacity(opacity))
                }),
            ))
        }
    }
}

/// A tappable vote box (votable or voted), focusable like any button.
fn vote_box_button(
    id: impl Into<ElementId>,
    state: VoteBoxState,
    compact: bool,
    slide: Option<VoteSlide>,
    tones: Tones,
    cx: &App,
) -> Button {
    let voted = matches!(state, VoteBoxState::Voted(..));
    let (fill, edge) = if voted { (tones.accent, tones.accent) } else { (transparent_black(), tones.outline) };
    let ink = match state {
        VoteBoxState::Voted(..) => tones.on_accent,
        VoteBoxState::Closed(_) => tones.ink_soft,
        _ => tones.ink_strong,
    };
    let (width, height) = vote_box_size(compact);
    solid_button(
        id,
        (
            fill,
            ink,
            if voted { fill.opacity(0.9) } else { tones.accent_soft },
            if voted { fill.opacity(0.8) } else { tones.accent.opacity(0.18) },
        ),
        cx,
    )
    .w(px(width))
    .h(px(height))
    .flex_shrink_0()
    .p_0()
    .rounded(px(if compact { 10. } else { 12. }))
    .border(px(1.5))
    .border_color(edge)
    .accessibility_label(state.spoken())
    .child(vote_box_face(state, compact, slide, tones))
}

/// A right click, the context-menu key (or Shift+F10) or a screen reader's show-menu action on a vote box
/// does `more`: the sheet choosing how many tickets. The reader also hears what that does (the JVM
/// `onLongClickLabel`).
fn with_vote_more(button: Button, more: OnVoteMore) -> Button {
    let (click, key, reader) = (more.clone(), more.clone(), more);
    button
        .aria_description(t(Str::YmixVoteMore))
        .on_a11y_action(AccessibleAction::ShowContextMenu, move |_, window, cx| reader(window, cx))
        .on_mouse_down(MouseButton::Right, move |_, window, cx| {
            cx.stop_propagation();
            click(window, cx);
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if is_menu_key(&event.keystroke) {
                cx.stop_propagation();
                key(window, cx);
            }
        })
}

fn vote_box_size(compact: bool) -> (f32, f32) {
    if compact { (COMPACT_VOTE_BOX, COMPACT_VOTE_BOX) } else { (VOTE_BOX_WIDTH, VOTE_BOX_HEIGHT) }
}

/// A vote box that takes no tap (cooling, paused).
fn vote_box_static(
    id: impl Into<ElementId>,
    state: VoteBoxState,
    compact: bool,
    slide: Option<VoteSlide>,
    tones: Tones,
) -> Stateful<Div> {
    let (width, height) = vote_box_size(compact);
    div()
        .id(id)
        .role(Role::Image)
        .aria_label(state.spoken())
        .w(px(width))
        .h(px(height))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(if compact { 10. } else { 12. }))
        .border(px(1.5))
        .border_color(if matches!(state, VoteBoxState::Paused(_)) { tones.divider } else { tones.outline })
        .child(vote_box_face(state, compact, slide, tones))
}

/// A button drawn in `fill` with `ink`, `hover` and `active` as given: gpui-component's custom variant alone draws
/// its color at a fifth of its alpha.
fn solid_button(id: impl Into<ElementId>, (fill, ink, hover, active): (Hsla, Hsla, Hsla, Hsla), cx: &App) -> Button {
    Button::new(id)
        .custom(ButtonCustomVariant::new(cx).color(fill).foreground(ink).hover(hover).active(active))
        .bg(fill)
}

fn green_button(id: impl Into<ElementId>, text: &'static str, tones: Tones, cx: &App) -> Button {
    solid_button(id, (tones.accent, tones.on_accent, tones.accent.opacity(0.9), tones.accent.opacity(0.8)), cx)
        .rounded_full()
        .h(px(BUTTON_HEIGHT))
        .px_4()
        .text_size(px(15.))
        .font_medium()
        .label(text)
}

/// The head of the chart's countdown to `lock_at` (server clock), when it locks in (the JVM `LeadRound`).
#[derive(Clone, Copy)]
struct LeadRound {
    lock_at: i64,
}

impl LeadRound {
    /// The last stretch before the lock-in.
    fn urgent(self, server_now: i64) -> bool {
        self.lock_at - server_now <= LEAD_URGENT_MS
    }
}

/// While nothing is locked in, when the head of the chart locks in: then #1 gets its card and countdown.
fn lead_round(state: &YmixRoomState) -> Option<LeadRound> {
    if state.next.is_some() {
        return None;
    }
    state.now.as_ref().map(|now| LeadRound { lock_at: now.ends_at() - state.rules.lock_in_ms })
}

/// What a ranking list draws: the chart `top` (a row's rank is its position), the account's votes, whether
/// votes wait (`paused`), and `lead`, which heads #1's card with its countdown.
struct RankingInput<'a> {
    top: &'a [Arc<YmixCandidate>],
    me: Option<&'a YmixMe>,
    my_votes: &'a YmixMyVotes,
    loaded: bool,
    compact: bool,
    lead: Option<LeadRound>,
    paused: bool,
    server_now: i64,
}

type OnVote<V> = Rc<dyn Fn(&mut V, String, &mut Window, &mut Context<V>)>;
/// Opens the vote sheet for a song: its video id and title.
type OnMore = Rc<dyn Fn(String, String, &mut Window, &mut App)>;
type OnVoteMore = Rc<dyn Fn(&mut Window, &mut App)>;
/// A song's box through its run of votes: its video id, the live count and the account's live tickets on it;
/// `None` without a run.
type OnRun = Rc<dyn Fn(&str, Option<i32>, i32, &App) -> Option<RunShown>>;
/// How many tickets the vote sheet puts on its song.
pub(crate) type OnAmount = Rc<dyn Fn(i32, &mut Window, &mut App)>;

/// What a vote box does (the JVM `VoteActions`): `one` puts one ticket on the song, `more` opens the
/// sheet choosing how many; `run` is what its run of votes shows.
struct VoteActions<V> {
    one: OnVote<V>,
    more: OnMore,
    run: OnRun,
}

/// One ranking list (the JVM `rankingItems` over a keyed lazy list): rows follow their song, so a row the
/// votes move glides to its new place, focus goes with it, and #1's card stays put behind the rows while a
/// song that takes #1 glides into it.
struct RankingList {
    scroll: ScrollHandle,
    focus: FocusList,
    rows: LazyRows,
    reorder: Reorder,
    /// The video ids as last drawn, to tell `reorder` and `focus` how they moved.
    order: RefCell<Vec<String>>,
    /// When each song last changed rank: a vote box that just moved under the pointer ignores taps (the JVM
    /// `RankMove`).
    moved_at: Rc<RefCell<HashMap<String, Instant>>>,
}

impl RankingList {
    fn new(scroll: ScrollHandle) -> Self {
        Self {
            focus: FocusList::new(Some(scroll.clone())),
            rows: LazyRows::new(scroll.clone(), RANK_ROW_ESTIMATE),
            reorder: Reorder::new(scroll.clone()),
            order: RefCell::default(),
            moved_at: Rc::default(),
            scroll,
        }
    }

    /// The listen-only hint, the empty state, the countdown over #1 and the rows with their vote boxes; draw
    /// it inside a container scrolled by `self.scroll`.
    fn render<V: 'static>(
        &self,
        input: RankingInput,
        votes: VoteActions<V>,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Div {
        let RankingInput { top, me, my_votes, loaded, compact, lead, paused, server_now } = input;
        let tickers = VoteTickers::of("ymix-rank-tickers", window, cx);
        let ids: Vec<String> = top.iter().map(|candidate| candidate.video_id.clone()).collect();
        let moved = {
            let mut order = self.order.borrow_mut();
            (*order != ids).then(|| {
                let sources: Vec<Option<usize>> =
                    ids.iter().map(|id| order.iter().position(|drawn| drawn == id)).collect();
                let now = Instant::now();
                let mut moved_at = self.moved_at.borrow_mut();
                moved_at.retain(|id, _| ids.contains(id));
                for (index, (id, source)) in ids.iter().zip(&sources).enumerate() {
                    if source.is_some_and(|source| source != index) {
                        moved_at.insert(id.clone(), now);
                    }
                }
                *order = ids;
                sources
            })
        };
        if let Some(sources) = moved {
            self.reorder.permuted(&sources, cx);
            self.focus.follow_reorder(&sources, window, cx);
        }
        let listen_only = me.is_some_and(|me| !me.can_vote).then(|| {
            label("ymix-listen-only", t(Str::YmixListenOnlyHint))
                .px_4()
                .py_1()
                .text_size(px(13.))
                .text_color(tones.ink_muted)
        });
        let empty = (loaded && top.is_empty()).then(|| {
            announced("ymix-rank-empty", t(Str::YmixRankEmpty))
                .w_full()
                .p_6()
                .text_center()
                .text_size(px(14.))
                .text_color(tones.ink_soft)
        });
        let head = (!top.is_empty()).then(|| match lead {
            Some(lead) => {
                label("ymix-lead", tf(Str::YmixLeadingLocksIn, &[&clock((lead.lock_at - server_now).max(0))]))
                    .when(!compact, |header| header.pl_4())
                    .pt_2()
                    .pb_1()
                    .layout_direction(LayoutDirection::Ltr)
                    .whitespace_nowrap()
                    .text_size(px(11.))
                    .font_extrabold()
                    .text_color(if lead.urgent(server_now) { rgb(LEADER_URGENT).into() } else { tones.accent })
                    .into_any_element()
            }
            None => div().h_2().into_any_element(),
        });
        let stops = self.focus.list_stops(0..top.len(), window, cx);
        let kept = stops.kept();
        let rows = self.rows.render(top.len(), 0., kept, window, |index| {
            let candidate = &top[index];
            let video_id = &candidate.video_id;
            let leader = lead.is_some() && index == 0;
            let live_mine = my_votes.tickets_on(video_id);
            let run = (votes.run)(video_id, Some(candidate.score), live_mine, cx);
            let mine = run.map_or(live_mine, |run| run.mine);
            let count = run.map_or(candidate.score, |run| run.count);
            let state = if paused {
                VoteBoxState::Paused(count)
            } else if mine > 0 {
                VoteBoxState::Voted(Some(count), mine, run.map_or(0, |run| run.run_count))
            } else if me.is_some_and(|me| !me.can_vote) {
                VoteBoxState::Closed(count)
            } else {
                VoteBoxState::Votable(Some(count))
            };
            let channel = Some(candidate.channel.clone()).filter(|channel| !channel.trim().is_empty());
            let meta = [channel.clone(), (candidate.duration_ms > 0).then(|| clock(candidate.duration_ms))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            let spoken = [Some((index + 1).to_string()), Some(candidate.title.clone()), channel]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", ");
            let slide = tickers.slide(video_id, state);
            let trailing: AnyElement = if state.tappable() {
                let (on_vote, voted_id) = (votes.one.clone(), video_id.clone());
                let settled = {
                    let (moved_at, video_id) = (self.moved_at.clone(), video_id.clone());
                    Rc::new(move || moved_at.borrow().get(&video_id).is_none_or(|at| at.elapsed() >= VOTE_MOVE_GUARD))
                };
                let tap_settled = settled.clone();
                let mut button = vote_box_button(
                    SharedString::from(format!("ymix-vote:{video_id}")),
                    state,
                    compact,
                    slide,
                    tones,
                    cx,
                )
                .on_click(cx.listener(move |view, _, window, cx| {
                    if tap_settled() {
                        on_vote(view, voted_id.clone(), window, cx)
                    }
                }));
                if matches!(state, VoteBoxState::Votable(_) | VoteBoxState::Voted(..)) {
                    let (more, video_id, title) = (votes.more.clone(), video_id.clone(), candidate.title.clone());
                    button = with_vote_more(
                        button,
                        Rc::new(move |window, cx| {
                            if settled() {
                                more(video_id.clone(), title.clone(), window, cx)
                            }
                        }),
                    );
                }
                self.focus.trailing_stop(index, 0, button, cx).into_any_element()
            } else {
                vote_box_static(SharedString::from(format!("ymix-vote-box:{video_id}")), state, compact, slide, tones)
                    .into_any_element()
            };
            let row = list_item(h_flex().id(SharedString::from(format!("ymix-rank:{video_id}"))), index + 1)
                .aria_label(spoken);
            let element = self
                .focus
                .item(index, row, cx)
                .w_full()
                .when(!compact, |row| row.px_4())
                .py(px(if leader { 8. } else { 4. }))
                .gap(px(if compact { 8. } else { BLOCK_GAP }))
                .items_center()
                .child(
                    div()
                        .w(px(RANK_WIDTH))
                        .flex_shrink_0()
                        .text_center()
                        .text_size(px(14.))
                        .font_weight(if leader { FontWeight::BLACK } else { FontWeight::BOLD })
                        .text_color(if leader { tones.accent } else { tones.ink_muted })
                        .child((index + 1).to_string()),
                )
                .child(row_thumb(video_id, 0, if compact { COMPACT_THUMB } else { ROW_THUMB }, tones))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(if compact { 13. } else { 14. }))
                                .font_semibold()
                                .text_color(tones.ink_strong)
                                .child(candidate.title.clone()),
                        )
                        .when(!meta.is_empty(), |column| {
                            column.child(
                                div()
                                    .truncate()
                                    .text_size(px(if compact { 11. } else { 12. }))
                                    .text_color(tones.ink_soft)
                                    .child(meta),
                            )
                        }),
                )
                .child(trailing);
            self.reorder.row(index, element).into_any_element()
        });
        tickers.animate(window);
        let card = lead.filter(|_| !top.is_empty()).map(|_| {
            let reorder = self.reorder.clone();
            let inset = if compact { -LEADER_OUTSET } else { 16. - LEADER_OUTSET };
            let (fill, edge) = (tones.accent_soft, tones.accent.opacity(LEADER_EDGE_ALPHA));
            // Painted at #1's laid-out slot, not with its row, so a song gliding into #1 moves under a card that stays.
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let Some(slot) = reorder.slot(0) else { return };
                    let card = Bounds::new(
                        point(bounds.left() + px(inset), slot.top()),
                        size(bounds.size.width - px(inset * 2.), slot.size.height),
                    );
                    window.paint_quad(quad(card, px(LEADER_CORNER), fill, px(LEADER_EDGE), edge, BorderStyle::Solid));
                },
            )
            .absolute()
            .inset_0()
        });
        let list = stops.wrap(
            div()
                .id("ymix-ranking-list")
                .relative()
                .w_full()
                .children(card)
                .child(rows)
                .child(self.reorder.tracker(top.len(), |_, _, _| {})),
            Some(t(Str::YmixRanking).into()),
            cx,
        );
        v_flex().w_full().children(listen_only).children(empty).children(head).child(list)
    }
}

type OnAccount = Rc<dyn Fn(&mut Window, &mut App)>;

/// The votes cast on the watched room from every place that shows its ranking (the JVM `YmixVotes`): each
/// song's run of votes and the order the rankings hold while the "+N" of a vote cast from a ranking shows, so
/// a vote shows the same "+N" and freezes every ranking together. One per ymix service ([`YmixVotesHandle`]);
/// every view showing it observes it.
pub struct YmixVotes {
    room: Arc<YmixRoom>,
    /// Each song's run of votes while one lasts, by video.
    runs: HashMap<String, VoteRun>,
    /// The serial of the next run, by which a run's "+N" timer knows it.
    next_run: u64,
    /// The video ids in the order the ranking showed when the hold on it began; `None` while nothing holds it
    /// (the JVM `heldOrder`).
    held_order: Option<Vec<String>>,
    hold_end: Option<Task<()>>,
}

/// The current ymix service's votes (the JVM `YmixServices.votes`), for every view that votes in the room.
pub struct YmixVotesHandle(pub Entity<YmixVotes>);

impl Global for YmixVotesHandle {}

/// Voting in the room from one place (the JVM `YmixVoting`): the vote and what it may open (the account, a
/// captcha, no ticket, the store), which open in that place only. The votes themselves go through the room's
/// shared [`YmixVotes`]. Clones share the region names.
#[derive(Clone)]
pub(crate) struct YmixVoting {
    room: Arc<YmixRoom>,
    accounts: Option<Arc<YmusicAccounts>>,
    store: Option<Arc<YmixStore>>,
    log: Logger,
    /// Country names from the engine's region list, by code.
    region_names: Rc<RefCell<HashMap<String, String>>>,
    /// Opens the screen's own account pages; `None`: the account dialog over the app (the JVM
    /// `accountInScreen`).
    account_in_screen: Option<OnAccount>,
    /// The room's votes, shared by every place that votes in it.
    room_votes: Entity<YmixVotes>,
    /// How this place cast its last tickets on each song, with the serial of the run they went into.
    sends: Rc<RefCell<HashMap<String, (u64, SendVote)>>>,
    /// The out-of-tickets dialog while it is open (the JVM `noTicket`): one at a time, a later run out of
    /// tickets retargets it.
    no_ticket: Rc<RefCell<Option<WeakEntity<NoTicketDialog>>>>,
    /// The view redraws as the room's votes change.
    _redraw: Rc<Subscription>,
}

/// How a vote goes out (the JVM `SendVote`): `send` puts some tickets on one song, true when they went
/// through; `holds_order`: casting it holds the rankings' order, as a vote from a ranking does (a search
/// result's has no ranking under the pointer).
#[derive(Clone)]
struct SendVote {
    holds_order: bool,
    send: Rc<dyn Fn(i32, AsyncWindowContext) -> LocalBoxFuture<'static, bool>>,
}

/// A song's run of votes, from its first tap until its "+N" is gone and none of its votes is on its way
/// (the JVM `VoteRun`): `on_fly_count` tickets whose vote is on its way, `run_count` the "+N" showing (put
/// while it shows and not failed; 0 once it went), `holds_order` that "+N" holds the rankings' order (a vote
/// in it [`SendVote::holds_order`]). `accepted_count` and `accepted_mine` are the song's count and the
/// account's tickets on it when the run started, plus the votes that went through; while the run lasts,
/// neither shows lower than that plus `on_fly_count`, whatever the live channel says.
struct VoteRun {
    serial: u64,
    accepted_count: i32,
    accepted_mine: i32,
    on_fly_count: i32,
    run_count: i32,
    holds_order: bool,
    label_end: Option<Task<()>>,
}

impl VoteRun {
    fn count(&self, live: Option<i32>) -> i32 {
        live.unwrap_or(0).max(self.accepted_count + self.on_fly_count)
    }

    fn mine(&self, live: i32) -> i32 {
        live.max(self.accepted_mine + self.on_fly_count)
    }
}

/// What a box shows through its song's run of votes: [`VoteRun::count`], [`VoteRun::mine`] and the run's
/// "+N".
#[derive(Clone, Copy)]
struct RunShown {
    count: i32,
    mine: i32,
    run_count: i32,
}

/// `top` in `held`'s order (the JVM `heldTop`): a song gone from the chart is left out, a song new to it goes at
/// its live position.
fn held_top(held: &[String], top: &[Arc<YmixCandidate>]) -> Vec<Arc<YmixCandidate>> {
    let held_at: HashMap<&str, usize> = held.iter().enumerate().map(|(index, id)| (id.as_str(), index)).collect();
    let mut shown: Vec<Arc<YmixCandidate>> =
        top.iter().filter(|candidate| held_at.contains_key(candidate.video_id.as_str())).cloned().collect();
    shown.sort_by_key(|candidate| held_at[candidate.video_id.as_str()]);
    for (index, candidate) in top.iter().enumerate() {
        if !held_at.contains_key(candidate.video_id.as_str()) {
            shown.insert(index.min(shown.len()), candidate.clone());
        }
    }
    shown
}

/// The song's count in the room (the JVM `countOf`): its ranking score, else what the room was told of it,
/// else 0.
fn count_of(state: &YmixRoomState, video_id: &str) -> i32 {
    state
        .top
        .iter()
        .find(|candidate| candidate.video_id == video_id)
        .map(|candidate| candidate.score)
        .or_else(|| state.watched.get(video_id).map(|watched| watched.score))
        .unwrap_or(0)
}

impl YmixVotes {
    pub fn new(room: Arc<YmixRoom>) -> Self {
        Self { room, runs: HashMap::new(), next_run: 0, held_order: None, hold_end: None }
    }

    /// What `video_id`'s box shows through its run of votes, given the `live` count and the account's
    /// `live_mine` tickets on it; `None` without a run (the JVM `runOn`).
    fn run_on(&self, video_id: &str, live: Option<i32>, live_mine: i32) -> Option<RunShown> {
        self.runs.get(video_id).map(|run| RunShown {
            count: run.count(live),
            mine: run.mine(live_mine),
            run_count: run.run_count,
        })
    }

    /// The serial of `video_id`'s run of votes, while one lasts.
    fn run_serial(&self, video_id: &str) -> Option<u64> {
        self.runs.get(video_id).map(|run| run.serial)
    }

    /// Tickets whose vote is on its way, on every song.
    fn on_fly_count(&self) -> i32 {
        self.runs.values().map(|run| run.on_fly_count).sum()
    }

    /// `top` in the order the ranking shows (the JVM `displayed`): while a ranking vote's "+N" is up and through
    /// the count's slide back in, the order shown when the first went up, so no row moves under the pointer; a
    /// song new to the chart meanwhile takes its live place.
    fn displayed<'a>(&self, top: &'a [Arc<YmixCandidate>]) -> Cow<'a, [Arc<YmixCandidate>]> {
        match self.held_order.as_deref() {
            Some(held) => Cow::Owned(held_top(held, top)),
            None => Cow::Borrowed(top),
        }
    }

    /// Once no ranking vote's "+N" is up, the ranking takes its live order as the count finishes sliding back
    /// in (the JVM `endHold`).
    fn end_hold(&mut self, cx: &mut Context<Self>) {
        if self.held_order.is_none()
            || self.hold_end.is_some()
            || self.runs.values().any(|run| run.holds_order && run.run_count > 0)
        {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(VOTE_SLIDE).await;
            this.update(cx, |votes, cx| {
                let ended = votes.hold_end.take();
                votes.held_order = None;
                cx.notify();
                drop(ended);
            })
            .ok();
        });
        self.hold_end = Some(task);
    }

    /// `amount` tickets on `video_id` as one vote through `send`, starting the song's run or adding to it
    /// (the JVM `cast`); returns the run's serial. Its "+N" grows while it shows and goes [`VOTE_HOLD`] after
    /// its last slide in, whatever is still on its way; the run itself (and its floor under the count) lasts
    /// until none of its votes is on its way either. A vote whose [`SendVote::holds_order`] is set holds the
    /// rankings' order.
    fn cast(
        &mut self,
        video_id: String,
        amount: i32,
        send: SendVote,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        let current = self.room.state();
        let serial = {
            let next_run = &mut self.next_run;
            let run = self.runs.entry(video_id.clone()).or_insert_with(|| {
                let serial = *next_run;
                *next_run += 1;
                VoteRun {
                    serial,
                    accepted_count: count_of(&current, &video_id),
                    accepted_mine: current.my_votes.tickets_on(&video_id),
                    on_fly_count: 0,
                    run_count: 0,
                    holds_order: false,
                    label_end: None,
                }
            });
            run.holds_order = send.holds_order || run.holds_order && run.run_count > 0;
            run.on_fly_count += amount;
            run.run_count += amount;
            run.serial
        };
        if send.holds_order {
            drop(self.hold_end.take());
            self.held_order
                .get_or_insert_with(|| current.top.iter().map(|candidate| candidate.video_id.clone()).collect());
        }
        let label_end = {
            let video_id = video_id.clone();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(VOTE_SLIDE + VOTE_HOLD).await;
                this.update(cx, |votes, cx| votes.label_ended(&video_id, serial, cx)).ok();
            })
        };
        if let Some(run) = self.runs.get_mut(&video_id) {
            run.label_end = Some(label_end);
        }
        let this = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let went = (send.send)(amount, cx.clone()).await;
                this.update(cx, |votes, cx| votes.answered(&video_id, amount, went, cx)).ok();
            })
            .detach();
        cx.notify();
        serial
    }

    /// `video_id`'s vote of `amount` came back, through (`went`) or not.
    fn answered(&mut self, video_id: &str, amount: i32, went: bool, cx: &mut Context<Self>) {
        let Some(run) = self.runs.get_mut(video_id) else { return };
        run.on_fly_count -= amount;
        if went {
            run.accepted_count += amount;
            run.accepted_mine += amount;
        } else {
            run.run_count = (run.run_count - amount).max(0);
        }
        self.settle(video_id, cx);
        if !went {
            self.end_hold(cx);
        }
    }

    /// The "+N" of `video_id`'s run `serial` is gone, unless that run already went.
    fn label_ended(&mut self, video_id: &str, serial: u64, cx: &mut Context<Self>) {
        match self.runs.get_mut(video_id) {
            Some(run) if run.serial == serial => run.run_count = 0,
            _ => return,
        }
        self.settle(video_id, cx);
        self.end_hold(cx);
    }

    /// Drops `video_id`'s run once its "+N" is gone and none of its votes is on its way; dropping it cancels
    /// its "+N" timer.
    fn settle(&mut self, video_id: &str, cx: &mut Context<Self>) {
        let finished = self.runs.get(video_id).is_some_and(|run| run.on_fly_count <= 0 && run.run_count <= 0);
        let done = finished.then(|| self.runs.remove(video_id)).flatten();
        drop(done);
        cx.notify();
    }
}

impl YmixVoting {
    /// Loads the region names for `V`, which redraws once they are in and as the room's votes change.
    pub(crate) fn new<V: 'static>(log: Logger, account_in_screen: Option<OnAccount>, cx: &mut Context<V>) -> Self {
        let room_votes = cx.global::<YmixVotesHandle>().0.clone();
        let redraw = cx.observe(&room_votes, |_, _, cx| cx.notify());
        let ymix = crate::ymix_services::current(cx);
        let graph = cx.global::<AppGraph>();
        let voting = Self {
            room: room_votes.read(cx).room.clone(),
            accounts: ymix.as_ref().map(|ymix| ymix.accounts.clone()),
            store: ymix.map(|ymix| ymix.store.clone()),
            log,
            region_names: Rc::default(),
            account_in_screen,
            room_votes,
            sends: Rc::default(),
            no_ticket: Rc::default(),
            _redraw: Rc::new(redraw),
        };
        let (engine, log, names) = (graph.engine(), voting.log.clone(), voting.region_names.clone());
        let load = on_core(cx, async move { engine.locale_options(&log).await });
        let log = voting.log.clone();
        cx.spawn(async move |this, cx| match load.await {
            Some(Ok(locales)) => {
                *names.borrow_mut() =
                    locales.regions.into_iter().map(|region| (region.code.to_uppercase(), region.label)).collect();
                this.update(cx, |_, cx| cx.notify()).ok();
            }
            Some(Err(error)) => log.warn("ymix: region names not loaded", Some(&error)),
            None => {}
        })
        .detach();
        voting
    }

    pub(crate) fn room_name(&self, room_id: Option<&str>) -> String {
        match room_id {
            None | Some(GLOBAL_ROOM) => t(Str::YmixGlobal).to_owned(),
            Some(code) => {
                self.region_names.borrow().get(&code.to_uppercase()).cloned().unwrap_or_else(|| code.to_owned())
            }
        }
    }

    fn region_names(&self) -> HashMap<String, String> {
        self.region_names.borrow().clone()
    }

    fn account(&self) -> Option<YmusicAccount> {
        match self.accounts.as_ref()?.state() {
            YmusicAccountState::SignedIn(account) => Some(account),
            YmusicAccountState::SignedOut => None,
        }
    }

    /// What the account pages show of the room (the JVM `accountYmix`).
    fn account_ymix(&self) -> AccountYmix {
        AccountYmix {
            room: self.room.clone(),
            on_get_more: self.on_store(),
            store: self.store.clone(),
            region_names: self.region_names(),
        }
    }

    fn show_account(&self, window: &mut Window, cx: &mut App) {
        match (&self.account_in_screen, &self.accounts) {
            (Some(open), _) => open(window, cx),
            (None, Some(accounts)) => {
                YmusicAccountDialog::open(accounts.clone(), Some(self.account_ymix()), true, window, cx);
            }
            (None, None) => {}
        }
    }

    /// Opens the store, where there is one (the JVM `onStore`).
    fn on_store(&self) -> Option<OnStore> {
        self.store.is_some().then(|| {
            let voting = self.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| voting.open_store(window, cx)) as OnStore
        })
    }

    /// The ticket shop, which on desktop only says to buy in the Android app; signed out, the account
    /// instead.
    fn open_store(&self, window: &mut Window, cx: &mut App) {
        if self.store.is_none() {
            return;
        }
        match self.account() {
            Some(_) => BuyOnAndroidDialog::open(window, cx),
            None => self.show_account(window, cx),
        }
    }

    /// The one-time "click +1 · right-click to choose how many" hint (the JVM `hintOnce`).
    fn hint_once(&self, window: &mut Window, cx: &mut App) {
        let shown = cx.global::<AppGraph>().settings.get_raw(VOTE_HINT_KEY).ok().flatten();
        if shown.and_then(|raw| raw.parse::<bool>().ok()).unwrap_or(false) {
            return;
        }
        crate::shell::persist_setting(cx, VOTE_HINT_KEY, true.to_string());
        window.push_notification(t(Str::YmixVoteHintManyPointer).to_owned(), cx);
    }

    /// Signed in, allowed to vote here and not refund-blocked (the service refuses every vote of such an
    /// account); otherwise opens the account or says why.
    fn may_vote(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.account().is_none() {
            self.show_account(window, cx);
            return false;
        }
        let current = self.room.state();
        if current.me.as_ref().is_some_and(|me| !me.can_vote) {
            self.say_cannot_vote(&current, window, cx);
            return false;
        }
        if current.me.as_ref().is_some_and(|me| me.purchase_blocked) {
            window.push_notification(t(Str::YmixErrorRefundBlocked).to_owned(), cx);
            return false;
        }
        true
    }

    /// Why the account can't vote in `current` (the JVM `sayCannotVote`): a country room takes votes from its
    /// country only, Global from any account not banned.
    fn say_cannot_vote(&self, current: &YmixRoomState, window: &mut Window, cx: &mut App) {
        let text = match current.room_id.as_deref() {
            None | Some(GLOBAL_ROOM) => t(Str::YmixErrorVoteBanned).to_owned(),
            room_id => tf(Str::YmixCannotVoteInRoom, &[&self.room_name(room_id)]),
        };
        window.push_notification(text, cx);
    }

    fn run_on(&self, video_id: &str, live: Option<i32>, live_mine: i32, cx: &App) -> Option<RunShown> {
        self.room_votes.read(cx).run_on(video_id, live, live_mine)
    }

    pub(crate) fn displayed<'a>(&self, top: &'a [Arc<YmixCandidate>], cx: &App) -> Cow<'a, [Arc<YmixCandidate>]> {
        self.room_votes.read(cx).displayed(top)
    }

    /// A tap (the JVM `tap`): one more ticket on `video_id`, cast through `send` at once as its own vote.
    /// With no ticket held beyond those on their way, the out-of-tickets dialog instead.
    fn tap(&self, video_id: String, send: SendVote, window: &mut Window, cx: &mut App) {
        if !self.may_vote(window, cx) {
            return;
        }
        let held = self.room.state().me.as_ref().map(|me| me.tickets(self.room.server_now()));
        let on_fly = self.room_votes.read(cx).on_fly_count();
        if held.is_some_and(|held| held - on_fly <= 0) {
            self.open_no_ticket(video_id, Some(send), window, cx);
            return;
        }
        self.cast(video_id, 1, send, window, cx);
    }

    /// `amount` tickets on `video_id` as one vote through `send`, in the room's shared runs
    /// ([`YmixVotes::cast`]).
    fn cast(&self, video_id: String, amount: i32, send: SendVote, window: &mut Window, cx: &mut App) {
        let serial =
            self.room_votes.update(cx, |votes, cx| votes.cast(video_id.clone(), amount, send.clone(), window, cx));
        {
            let votes = self.room_votes.read(cx);
            let mut sends = self.sends.borrow_mut();
            sends.retain(|id, (sent, _)| votes.run_serial(id) == Some(*sent));
            sends.insert(video_id, (serial, send));
        }
        self.hint_once(window, cx);
    }

    /// How this place cast its last tickets on `video_id`, while the run they went into lasts.
    fn last_send(&self, video_id: &str, cx: &App) -> Option<SendVote> {
        let serial = self.room_votes.read(cx).run_serial(video_id)?;
        self.sends.borrow().get(video_id).filter(|(sent, _)| *sent == serial).map(|(_, send)| send.clone())
    }

    /// How a ranking's vote on `video_id` goes out; a refusal is said in a notification (the JVM
    /// `sendVote`).
    fn send_vote(&self, video_id: String) -> SendVote {
        let voting = self.clone();
        SendVote {
            holds_order: true,
            send: Rc::new(move |amount, mut cx| {
                let (voting, video_id) = (voting.clone(), video_id.clone());
                async move {
                    match voting.post_vote(&video_id, amount, &mut cx).await {
                        Ok(()) => true,
                        Err(text) => {
                            if let Some(text) = text {
                                say(&mut cx, text);
                            }
                            false
                        }
                    }
                }
                .boxed_local()
            }),
        }
    }

    /// The out-of-tickets dialog for `video_id` (the JVM `openNoTicket`); once the account holds a ticket,
    /// its Vote taps one on through `send` (`None`: how this place's last tickets of the song's run went).
    fn open_no_ticket(&self, video_id: String, send: Option<SendVote>, window: &mut Window, cx: &mut App) {
        let send = send.or_else(|| self.last_send(&video_id, cx)).unwrap_or_else(|| self.send_vote(video_id.clone()));
        let open = self.no_ticket.borrow().as_ref().and_then(WeakEntity::upgrade);
        match open {
            Some(dialog) => dialog.update(cx, |dialog, cx| {
                dialog.video_id = video_id;
                dialog.send = send;
                cx.notify();
            }),
            None => NoTicketDialog::open(self.clone(), video_id, send, window, cx),
        }
    }

    /// The sheet choosing how many tickets go on `video_id`, cast through `send` (`None`: [`Self::send_vote`]);
    /// signed out, unable to vote here or without a ticket, what stands in the way instead (the JVM
    /// `openVoteSheet`).
    fn open_vote_sheet(
        &self,
        video_id: String,
        title: String,
        send: Option<SendVote>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !self.may_vote(window, cx) {
            return;
        }
        let current = self.room.state();
        let send = send.unwrap_or_else(|| self.send_vote(video_id.clone()));
        if current.me.as_ref().is_some_and(|me| me.tickets(self.room.server_now()) <= 0) {
            self.open_no_ticket(video_id, Some(send), window, cx);
            return;
        }
        let (voting, cast_id) = (self.clone(), video_id.clone());
        let submit: OnAmount =
            Rc::new(move |amount, window, cx| voting.cast(cast_id.clone(), amount, send.clone(), window, cx));
        VoteDialog::open(self.room.clone(), video_id, title, submit, window, cx);
    }

    /// A tap puts one ticket on a song of the chart; a right click or the menu key opens the sheet.
    fn votes<V: 'static>(&self) -> VoteActions<V> {
        let (one, more, run) = (self.clone(), self.clone(), self.clone());
        VoteActions {
            one: Rc::new(move |_, video_id, window, cx| one.tap(video_id.clone(), one.send_vote(video_id), window, cx)),
            more: Rc::new(move |video_id, title, window, cx| more.open_vote_sheet(video_id, title, None, window, cx)),
            run: Rc::new(move |video_id, live, live_mine, cx| run.run_on(video_id, live, live_mine, cx)),
        }
    }

    /// A vote of `amount` tickets, through a captcha when the service asks for one (then sent again; the
    /// JVM `vote`): the song's claim goes with it when the room lacks the song (`known` false) or refuses
    /// the vote `meta_required` (then sent once more with it), and a refusal the filter answers on the
    /// claim sends nothing. `Ok` once it went through; out of tickets opens the no-ticket dialog, a
    /// refusal comes back as its text, anything else (reading the claim included) is said.
    async fn post_vote(&self, video_id: &str, amount: i32, cx: &mut AsyncWindowContext) -> Result<(), Option<String>> {
        let mut needs_claim = self.room.state().watched.get(video_id).is_some_and(|watched| !watched.known);
        let mut meta: Option<YmixVideoMeta> = None;
        let mut captcha_token: Option<String> = None;
        loop {
            if needs_claim && meta.is_none() {
                let claim = self.read_claim(video_id, cx).await?;
                if let Some(reason) = filter::reason(&claim, &self.room.state().rules) {
                    return Err(Some(ymix_error_text(&YmixError::Refusal(YmixRefusal::new(reason, 0)), false)));
                }
                meta = Some(claim);
            }
            let (room, video, token, claim) =
                (self.room.clone(), video_id.to_owned(), captcha_token.clone(), meta.clone());
            let result = core(cx, async move { room.vote(&video, amount, claim.as_ref(), token.as_deref()).await })
                .await
                .ok_or(None)?;
            match result {
                Ok(()) => return Ok(()),
                Err(YmixError::CaptchaRequired(ticket)) => {
                    captcha_token = match solve_captcha(self.accounts.clone(), cx, ticket).await {
                        CaptchaOutcome::Passed(token) => Some(token),
                        CaptchaOutcome::Renew => None,
                        CaptchaOutcome::Cancelled => return Err(None),
                    };
                }
                Err(YmixError::Refusal(refusal)) if refusal.reason == "meta_required" && !needs_claim => {
                    needs_claim = true;
                }
                Err(YmixError::Refusal(refusal)) if refusal.reason == "no_ticket" => {
                    cx.update(|window, cx| self.open_no_ticket(video_id.to_owned(), None, window, cx)).ok();
                    return Err(None);
                }
                Err(error @ YmixError::Refusal(_)) => {
                    return Err(Some(vote_error_text(&error, self.room.server_now())));
                }
                Err(error) => {
                    capture_unless_environmental(&self.log, &error, "ymix: vote failed");
                    say(cx, ymix_error_text(&error, false));
                    return Err(None);
                }
            }
        }
    }

    /// `video_id`'s claim for a vote; a failure is said and ends the vote.
    async fn read_claim(&self, video_id: &str, cx: &mut AsyncWindowContext) -> Result<YmixVideoMeta, Option<String>> {
        let engine = cx.update(|_, cx| cx.global::<AppGraph>().engine()).map_err(|_| None)?;
        let (video, log) = (video_id.to_owned(), self.log.clone());
        match core(cx, async move { video_claim(&engine, &video, &log).await }).await.ok_or(None)? {
            Ok(claim) => Ok(claim),
            Err(error) => {
                crate::feed::capture_unless_environmental(&self.log, &error, "ymix: video meta for a vote failed");
                say(cx, crate::feed::error_text(&error));
                Err(None)
            }
        }
    }
}

/// The room the player follows, as Now Playing shows it (the JVM `LiveRoomView`): its listeners over the
/// picture, its ranking for the queue, voted on as on the ymix screen. Now Playing holds one while it shows
/// and the player follows the room; the room's chart keeps coming meanwhile.
pub(crate) struct LiveRoomView {
    room: Arc<YmixRoom>,
    viewer: YmixViewer,
    voting: YmixVoting,
    ranking: RankingList,
    /// The window is in sight ([`YmixView::set_started`]): the chart is viewed and the clock ticks only then.
    started: bool,
    _tick: Option<Task<()>>,
}

impl LiveRoomView {
    /// `V` (Now Playing) redraws with the clock.
    pub(crate) fn new<V: 'static>(room: Arc<YmixRoom>, started: bool, cx: &mut Context<V>) -> Self {
        let viewer = room.viewer();
        room.view(viewer, started, false);
        let log = cx.global::<AppGraph>().log.fork("now-playing-ymix");
        let voting = YmixVoting::new(log, None, cx);
        let tick = started.then(|| clock_tick(cx));
        Self { room, viewer, voting, ranking: RankingList::new(ScrollHandle::new()), started, _tick: tick }
    }

    pub(crate) fn room(&self) -> &Arc<YmixRoom> {
        &self.room
    }

    pub(crate) fn set_started<V: 'static>(&mut self, started: bool, cx: &mut Context<V>) {
        if started == self.started {
            return;
        }
        self.started = started;
        self.room.view(self.viewer, started, false);
        self._tick = started.then(|| clock_tick(cx));
    }

    /// "• 1,204 listening" for the video's top end once the room loaded (the JVM `LiveListeners`).
    pub(crate) fn listeners_badge(&self, cx: &App) -> Option<Div> {
        let state = self.room.state();
        state.loaded.then(|| listening_badge(state.listeners, Tones::of(cx), cx))
    }

    /// The followed room's name after the ymix mark, where the queue header names the queue (the JVM
    /// `LiveRoomTitle`).
    pub(crate) fn title(&self, cx: &App) -> Stateful<Div> {
        let name = format!("· {}", self.voting.room_name(self.room.state().room_id.as_deref()));
        let tones = Tones::of(cx);
        h_flex()
            .id("np-ymix-room")
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(format!("{} {name}", t(Str::YmixSection)))
            .min_w_0()
            .gap_1()
            .items_center()
            .child(ymix_mark(15., cx))
            .child(div().truncate().text_size(px(15.)).font_bold().text_color(tones.ink).child(name))
    }

    /// Now Playing's queue while following (the JVM `liveRankingItems`): the playing card, the RANKING label,
    /// then the ranking to vote on, in its own scroll container.
    pub(crate) fn render_queue<V: 'static>(&self, window: &mut Window, cx: &mut Context<V>) -> Stateful<Div> {
        let state = self.room.state();
        let tones = Tones::of(cx);
        let server_now = self.room.server_now();
        let card = state.now.as_ref().map(|now| playing_card(now, state.next.as_ref(), server_now, tones));
        let ranking_label = heading("np-ymix-ranking", 3, t(Str::YmixRanking).to_uppercase())
            .px(px(QUEUE_INSET))
            .pt(px(RANKING_LABEL_TOP))
            .text_size(px(11.))
            .font_bold()
            .text_color(tones.ink_muted);
        let top = self.voting.displayed(&state.top, cx);
        let input = RankingInput {
            top: &top,
            me: state.me.as_ref(),
            my_votes: &state.my_votes,
            loaded: state.loaded,
            compact: false,
            lead: lead_round(&state),
            paused: false,
            server_now,
        };
        let ranking = self.ranking.render(input, self.voting.votes(), tones, window, cx);
        div()
            .id("np-ymix-queue")
            .flex_1()
            .min_h_0()
            .line_height(relative(NATURAL_LINE))
            .overflow_y_scroll()
            .track_scroll(&self.ranking.scroll)
            .child(v_flex().w_full().children(card).child(ranking_label).child(ranking))
    }
}

impl Drop for LiveRoomView {
    fn drop(&mut self) {
        self.room.view(self.viewer, false, false);
    }
}

/// What the room plays, opening Now Playing's queue (the JVM `PlayingCard`): `now` with its time left, then
/// `next` once it is locked in, with when it starts.
fn playing_card(now: &YmixPlay, next: Option<&YmixPlay>, server_now: i64, tones: Tones) -> Div {
    let left = clock((now.ends_at() - server_now).max(0));
    let playing_now = t(Str::YmixPlayingNow);
    let card = v_flex()
        .mx(px(16. - LEADER_OUTSET))
        .mt_2()
        .rounded(px(LEADER_CORNER))
        .bg(tones.surface_elevated)
        .border_1()
        .border_color(tones.divider)
        .overflow_hidden()
        .child(playing_line(
            "np-ymix-playing",
            (MaterialIcon::GraphicEqOutlined, playing_now),
            playing_now.to_uppercase(),
            now,
            format!("\u{2212}{left}"),
            tones,
        ));
    let Some(next) = next else { return card };
    card.child(div().ml(px(LEADER_OUTSET + RANK_WIDTH + BLOCK_GAP)).h(px(1.)).bg(tones.divider)).child(playing_line(
        "np-ymix-up-next",
        (MaterialIcon::LockOutlined, t(Str::YmixUpNextLockedIn)),
        t(Str::YmixUpNext).to_owned(),
        next,
        tf(Str::YmixInTime, &[&left]),
        tones,
    ))
}

/// One line of the playing card (the JVM `PlayingLine`): the icon in the rank column, the play under its
/// caption, and its time; read as one label.
fn playing_line(
    id: &'static str,
    (icon, icon_label): (MaterialIcon, &str),
    caption: String,
    play: &YmixPlay,
    time: String,
    tones: Tones,
) -> Stateful<Div> {
    let title = play_line(play);
    h_flex()
        .id(id)
        .role(Role::Label)
        .aria_value(format!("{icon_label}, {title}, {time}"))
        .px(px(LEADER_OUTSET))
        .py_2()
        .min_h(px(PLAYING_LINE_HEIGHT + 16.))
        .gap(px(BLOCK_GAP))
        .items_center()
        .child(
            div()
                .w(px(RANK_WIDTH))
                .flex_shrink_0()
                .flex()
                .justify_center()
                .child(Icon::new(icon).size(px(16.)).text_color(tones.accent)),
        )
        .child(row_thumb(&play.video_id, 0, ROW_THUMB, tones))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(10.))
                        .font_extrabold()
                        .text_color(tones.accent)
                        .child(caption),
                )
                .child(div().truncate().text_size(px(14.)).font_semibold().text_color(tones.ink_strong).child(title)),
        )
        .child(
            div()
                .flex_shrink_0()
                .min_w(px(VOTE_BOX_WIDTH))
                .layout_direction(LayoutDirection::Ltr)
                .text_center()
                .whitespace_nowrap()
                .text_size(px(13.))
                .text_color(tones.ink_muted)
                .child(time),
        )
}

/// One of the screen's lists (the ranking, the chat) as a view of its own, drawn from its last frame until the
/// screen notifies: gpui builds every view above a notified one again, so without it the ambience's frames (30 a
/// second, a child of the screen) would build the lists again with the rest of the screen.
struct ScreenList {
    screen: WeakEntity<YmixView>,
    build: fn(&mut YmixView, &mut Window, &mut Context<YmixView>) -> AnyElement,
    _redraw: Subscription,
}

impl ScreenList {
    fn new(
        screen: &Entity<YmixView>,
        build: fn(&mut YmixView, &mut Window, &mut Context<YmixView>) -> AnyElement,
        cx: &mut Context<Self>,
    ) -> Self {
        Self { screen: screen.downgrade(), build, _redraw: cx.observe(screen, |_, _, cx| cx.notify()) }
    }
}

impl Render for ScreenList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let build = self.build;
        self.screen.update(cx, |screen, cx| build(screen, window, cx)).unwrap_or_else(|_| div().into_any_element())
    }
}

/// A [`ScreenList`]'s box: the whole area (`fill`), or the rest of a column.
fn list_box(fill: bool) -> StyleRefinement {
    let mut frame = if fill { div().size_full() } else { div().flex_1().min_h_0().w_full() };
    frame.style().clone()
}

pub struct YmixView {
    room: Arc<YmixRoom>,
    live: Entity<YmixLive>,
    /// The art and the audio's wave over the picture while following (Now Playing's audio-only view).
    ambience: Entity<YmixAmbience>,
    accounts: Option<Arc<YmusicAccounts>>,
    store: Option<Arc<YmixStore>>,
    log: Logger,
    /// The section is on screen: the room is joined and the clock ticks.
    shown: bool,
    /// The window is in sight (the JVM `Lifecycle.State.STARTED`): while shown, the screen views the room's
    /// streams and the clock ticks only then. The room stays joined either way.
    started: bool,
    /// This screen as a viewer of the room's chart and chat streams.
    viewer: YmixViewer,
    /// The view last told to the room: the chart, the chat.
    viewed: Cell<(bool, bool)>,
    /// A chat list was drawn in the frame being rendered (the JVM `ChatOnScreen`).
    chat_drawn: Cell<bool>,
    /// A ranking list, or the search page (its results show their chart rank), was drawn in the frame being
    /// rendered (the JVM `RankingOnScreen`).
    ranking_drawn: Cell<bool>,
    /// The screen's width as last laid out, for the phone picture's height.
    width: Rc<Cell<f32>>,
    /// The layout last rendered.
    layout: Cell<YmixLayout>,
    /// Phone portrait: the radio card's height as last laid out, how far it is collapsed (shared by both tabs),
    /// its collapsing on a short screen, and the list's bounds.
    radio_height: Rc<Cell<f32>>,
    collapse: f32,
    collapse_spring: Option<Spring>,
    check_short_chat: bool,
    portrait_list_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The columns layouts' height as last laid out, for the radio art's size.
    columns_height: Rc<Cell<f32>>,
    /// Landscape's player side's height as last laid out, to choose the player column or the radio card.
    landscape_height: Rc<Cell<f32>>,
    chat_tab: bool,
    nominating: bool,
    nominate_input: Option<Entity<InputState>>,
    nominate_submitted: Option<String>,
    /// The search's videos, each once, live ones left out; shown as far as the room's length rule lets in.
    nominate_found: Option<Vec<YtFeedItem>>,
    /// The video ids the room last watched for the page.
    nominate_watched: RefCell<Vec<String>>,
    clear_nominate_input: bool,
    nominate_failure: Option<String>,
    nominate_refusals: HashMap<String, String>,
    focus_nominate_input: bool,
    chat_input: Option<Entity<TextareaState>>,
    sending: bool,
    /// Since when the live channel has been reconnecting after the room loaded.
    reconnecting_since: Option<Instant>,
    _reconnecting: Option<Task<()>>,
    /// The reader sits at the chat's newest line (the JVM `FollowChat`'s `atEnd`): new lines keep the list there.
    chat_following: Cell<bool>,
    /// The plays this screen saw start in `plays_room`, oldest first: the chat shows each where it began.
    plays: Vec<YmixPlay>,
    plays_room: Option<String>,
    /// The folded runs of plays the reader opened, by their first play's seq.
    opened_plays: HashSet<i64>,
    chat_entries: RefCell<Option<(ChatKey, Rc<Vec<ChatEntry>>)>>,
    /// A chat list was drawn in the last frame: one drawn anew opens at its newest line.
    chat_was_drawn: Cell<bool>,
    /// Votes and what they open: the account (this screen's own pages), a captcha, no ticket, the store.
    voting: YmixVoting,
    bar_focus: FocusList,
    focus: FocusList,
    chat_focus: FocusList,
    nominate_focus: FocusList,
    chat_scroll: ScrollHandle,
    nominate_scroll: ScrollHandle,
    /// The ranking list, shared by every layout (one is drawn at a time).
    ranking: RankingList,
    /// The ranking's and the chat's scroll containers as views of their own ([`ScreenList`]).
    ranking_view: Entity<ScreenList>,
    chat_view: Entity<ScreenList>,
    chat_rows: LazyRows,
    nominate_rows: LazyRows,
    /// The account pages, shown in the room's place while open (the JVM `YmusicAccountInScreen`).
    account: Option<(Entity<YmusicAccountPages>, Subscription)>,
    _tick: Option<Task<()>>,
    _search: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<YmixEvent> for YmixView {}

impl YmixView {
    pub fn new(
        room: Arc<YmixRoom>,
        live: Entity<YmixLive>,
        playback: Entity<crate::playback::Playback>,
        cx: &mut Context<Self>,
    ) -> Self {
        let ymix = crate::ymix_services::current(cx);
        let accounts = ymix.as_ref().map(|ymix| ymix.accounts.clone());
        let store = ymix.map(|ymix| ymix.store.clone());
        let log = cx.global::<AppGraph>().log.fork("ymix-screen");
        follow(room.subscribe(), cx, |view: &mut Self, state, cx| view.room_changed(&state, cx));
        if let Some(accounts) = &accounts {
            follow(accounts.subscribe(), cx, |_: &mut Self, _, cx| cx.notify());
        }
        let observe = cx.observe(&live, |_, _, cx| cx.notify());
        let (rank_scroll, chat_scroll, nominate_scroll) =
            (ScrollHandle::new(), ScrollHandle::new(), ScrollHandle::new());
        let ambience = cx.new(|cx| YmixAmbience::new(playback.clone(), cx));
        let this = cx.entity();
        let ranking_view = cx.new(|cx| ScreenList::new(&this, Self::build_ranking, cx));
        let chat_view = cx.new(|cx| ScreenList::new(&this, Self::build_chat, cx));
        let viewer = room.viewer();
        let screen = cx.weak_entity();
        // Deferred: a tap inside this screen's own listener asks for it while the screen is being updated.
        let account_in_screen: OnAccount = Rc::new(move |window: &mut Window, cx: &mut App| {
            let screen = screen.clone();
            window.defer(cx, move |window, cx| {
                screen.update(cx, |view, cx| view.open_account(window, cx)).ok();
            });
        });
        let voting = YmixVoting::new(log.clone(), Some(account_in_screen), cx);
        Self {
            room,
            live,
            ambience,
            accounts,
            store,
            log,
            shown: false,
            started: true,
            viewer,
            viewed: Cell::new((false, false)),
            chat_drawn: Cell::new(false),
            ranking_drawn: Cell::new(false),
            width: Rc::new(Cell::new(0.)),
            layout: Cell::new(YmixLayout::Portrait),
            radio_height: Rc::new(Cell::new(0.)),
            collapse: 0.,
            collapse_spring: None,
            check_short_chat: false,
            portrait_list_bounds: Rc::new(Cell::new(Bounds::default())),
            columns_height: Rc::new(Cell::new(0.)),
            landscape_height: Rc::new(Cell::new(0.)),
            chat_tab: false,
            nominating: false,
            nominate_input: None,
            nominate_submitted: None,
            nominate_found: None,
            nominate_watched: RefCell::default(),
            clear_nominate_input: false,
            nominate_failure: None,
            nominate_refusals: HashMap::new(),
            focus_nominate_input: false,
            chat_input: None,
            sending: false,
            reconnecting_since: None,
            _reconnecting: None,
            chat_following: Cell::new(true),
            plays: Vec::new(),
            plays_room: None,
            opened_plays: HashSet::new(),
            chat_entries: RefCell::default(),
            chat_was_drawn: Cell::new(false),
            voting,
            bar_focus: FocusList::new(None),
            focus: FocusList::new(None),
            chat_focus: FocusList::new(Some(chat_scroll.clone())),
            nominate_focus: FocusList::new(Some(nominate_scroll.clone())),
            ranking: RankingList::new(rank_scroll),
            ranking_view,
            chat_view,
            chat_rows: LazyRows::new(chat_scroll.clone(), CHAT_ROW_ESTIMATE),
            nominate_rows: LazyRows::new(nominate_scroll.clone(), SEARCH_ROW_ESTIMATE),
            chat_scroll,
            nominate_scroll,
            account: None,
            _tick: None,
            _search: None,
            _subscriptions: vec![observe],
        }
    }

    /// The section came up: in sight, it holds the room ([`Self::sync_hold`]).
    pub fn shown(&mut self, cx: &mut Context<Self>) {
        if self.shown {
            return;
        }
        self.shown = true;
        self.sync_hold(cx);
        self.sync_tick(cx);
        cx.notify();
    }

    /// The window came into sight or went out of it: out of sight, the screen stops viewing the chart and the
    /// chat, its clock stops and it no longer holds the room.
    pub fn set_started(&mut self, started: bool, cx: &mut Context<Self>) {
        if started == self.started {
            return;
        }
        self.started = started;
        if !started {
            self.tell_view(false, false);
        }
        self.sync_hold(cx);
        self.sync_tick(cx);
        cx.notify();
    }

    /// In sight (shown, the window started) the screen watches the saved room (or the one still joined) and holds it,
    /// as the JVM screen does while STARTED; out of sight live mode leaves it a while later unless it follows the room.
    fn sync_hold(&mut self, cx: &mut Context<Self>) {
        let in_sight = self.shown && self.started;
        if in_sight {
            let saved = cx.global::<AppGraph>().settings.string(ROOM_KEY, "").unwrap_or_default();
            let saved = if saved.is_empty() { GLOBAL_ROOM.to_owned() } else { saved };
            let room_id = self.room.room_id().unwrap_or(saved);
            self.room.join(&room_id);
        }
        self.live.update(cx, |live, cx| live.set_screen_shown(in_sight, cx));
    }

    fn sync_tick(&mut self, cx: &mut Context<Self>) {
        let ticking = self.shown && self.started;
        if ticking != self._tick.is_some() {
            self._tick = ticking.then(|| clock_tick(cx));
        }
    }

    /// The section went away: it no longer holds the room.
    pub fn hidden(&mut self, cx: &mut Context<Self>) {
        if !self.shown {
            return;
        }
        if self.nominating {
            self.stop_nominating(cx);
        }
        self.shown = false;
        self.sync_hold(cx);
        self.sync_tick(cx);
        self.plays.clear();
        self.opened_plays.clear();
        self.tell_view(false, false);
    }

    /// Tells the room what this screen shows when that changed: the chart while a ranking list or the search
    /// page is drawn, the chat while a chat list is.
    fn tell_view(&self, chart: bool, chat: bool) {
        if self.viewed.replace((chart, chat)) != (chart, chat) {
            self.room.view(self.viewer, chart, chat);
        }
    }

    fn room_changed(&mut self, state: &YmixRoomState, cx: &mut Context<Self>) {
        self.note_play(state);
        let reconnecting = state.loaded && state.connection == YmixConnection::Reconnecting;
        if reconnecting != self.reconnecting_since.is_some() {
            self.reconnecting_since = reconnecting.then(Instant::now);
            self._reconnecting = reconnecting.then(|| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(RECONNECTING_BAR_DELAY).await;
                    this.update(cx, |_, cx| cx.notify()).ok();
                })
            });
        }
        cx.notify();
    }

    /// The chat's scroll (the JVM `FollowChat`): a chat list drawn anew opens at its newest line; while the reader
    /// sits at the end it stays there as lines come and rows are measured, and once they scroll back new lines
    /// leave their place alone until they scroll to the end again. Only the reader moves the list off its end,
    /// so the offset as last laid out tells where they left it. The list keeps to its end as it is built
    /// ([`Self::build_chat`]).
    fn follow_chat(&self) {
        if !self.chat_drawn.get() {
            return;
        }
        let at_end = self.chat_scroll.offset().y <= -self.chat_scroll.max_offset().y + px(CHAT_END_SLACK);
        if !self.chat_was_drawn.get() {
            self.chat_following.set(true);
        } else if self.chat_following.get() != at_end {
            self.chat_following.set(at_end);
        }
    }

    /// The ranking's scroll container and list, as `ranking_view` draws it: compact with room for the floating
    /// Nominate in landscape.
    fn build_ranking(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let state = self.room.state();
        let landscape = self.layout.get() == YmixLayout::Landscape;
        div()
            .id("ymix-ranking-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.ranking.scroll)
            .child(self.ranking_list(&state, landscape, lead_round(&state), Tones::of(cx), window, cx))
            .when(landscape, |list| list.child(div().h(px(BUTTON_HEIGHT + 16.))))
            .into_any_element()
    }

    /// The chat's scroll container and lines, as `chat_view` draws it.
    fn build_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // gpui scrolls at the container's next layout: asked from here, it is this one's, not a later frame's
        // after the reader scrolled away.
        if self.chat_following.get() {
            self.chat_scroll.scroll_to_bottom();
        }
        let state = self.room.state();
        let rows = self.chat_rows(&state, self.room.server_now(), Tones::of(cx), window, cx);
        div()
            .id("ymix-chat-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.chat_scroll)
            .child(v_flex().w_full().min_h_full().justify_end().child(rows))
            .into_any_element()
    }

    /// Keeps the play that started for the chat (the last `MAX_CHAT_PLAYS` of the room shown).
    fn note_play(&mut self, state: &YmixRoomState) {
        if self.plays_room != state.room_id {
            self.plays_room = state.room_id.clone();
            self.plays.clear();
            self.opened_plays.clear();
        }
        let Some(now) = &state.now else { return };
        if self.shown && !self.plays.iter().any(|play| play.seq == now.seq) {
            self.plays.push(now.clone());
            if self.plays.len() > MAX_CHAT_PLAYS {
                self.plays.remove(0);
            }
        }
    }

    /// The chat's lines, built again only when the chat, the current play, the plays seen or the runs opened
    /// changed.
    fn chat_lines(&self, state: &YmixRoomState) -> Rc<Vec<ChatEntry>> {
        let now_seq = state.now.as_ref().map(|now| now.seq);
        let key: ChatKey = (
            state.chat.len(),
            state.chat.first().map(|message| message.id),
            state.chat.last().map(|message| message.id),
            now_seq,
            self.plays.len(),
            self.plays.last().map(|play| play.seq),
            self.opened_plays.len(),
        );
        let mut cached = self.chat_entries.borrow_mut();
        if let Some((cached_key, entries)) = cached.as_ref()
            && *cached_key == key
        {
            return entries.clone();
        }
        let entries = Rc::new(fold_plays(chat_entries(&state.chat, now_seq, &self.plays), &self.opened_plays));
        *cached = Some((key, entries.clone()));
        entries
    }

    /// Opens the folded run of plays that starts at `seq`, for as long as the plays seen are kept.
    fn open_plays(&mut self, seq: i64, cx: &mut Context<Self>) {
        if self.opened_plays.insert(seq) {
            cx.notify();
        }
    }

    /// Ranking | Chat. In phone portrait the chat opening on a short screen collapses the card.
    fn select_tab(&mut self, chat: bool, cx: &mut Context<Self>) {
        if chat == self.chat_tab {
            return;
        }
        self.chat_tab = chat;
        self.check_short_chat = chat && self.layout.get() == YmixLayout::Portrait;
        cx.notify();
    }

    fn room_name(&self, room_id: Option<&str>) -> String {
        self.voting.room_name(room_id)
    }

    fn account(&self) -> Option<YmusicAccount> {
        match self.accounts.as_ref()?.state() {
            YmusicAccountState::SignedIn(account) => Some(account),
            YmusicAccountState::SignedOut => None,
        }
    }

    fn open_account(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(accounts) = self.accounts.clone() else { return };
        if self.account.is_some() {
            return;
        }
        let ymix = self.voting.account_ymix();
        let pages = cx.new(|cx| YmusicAccountPages::in_screen(accounts, false, Some(ymix), true, cx));
        let dismissed = cx.subscribe(&pages, |view, _, AccountPagesEvent::Dismiss, cx| {
            view.account = None;
            crate::shell::untrack_scroll(cx);
            cx.notify();
        });
        self.account = Some((pages, dismissed));
        cx.notify();
    }

    /// Debug builds: `YMUSIC_DEV_ROUTE=ymix:<spec>`: `account[:<page>]` opens the account pages (on that page),
    /// `store` the store over them, `nominate[:<query>]` the search page (searching), `chat` the chat tab, `rooms` the
    /// room list, `noticket` the out-of-tickets dialog.
    pub fn dev_route(&mut self, spec: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (name, argument) = spec.split_once(':').unwrap_or((spec, ""));
        match name {
            "account" | "store" => {
                self.open_account(window, cx);
                if let Some((pages, _)) = &self.account {
                    pages.update(cx, |pages, cx| pages.dev_page(argument, cx));
                }
                if name == "store" {
                    self.voting.open_store(window, cx);
                }
            }
            "nominate" => {
                self.start_nominating(cx);
                if !argument.is_empty() {
                    self.submit_search(argument.to_owned(), cx);
                }
            }
            "chat" => self.select_tab(true, cx),
            "rooms" => self.open_rooms(window, cx),
            "noticket" => {
                let video_id = self.room.state().top.first().map(|song| song.video_id.clone()).unwrap_or_default();
                self.voting.open_no_ticket(video_id, None, window, cx);
            }
            _ => {}
        }
    }

    fn open_rooms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.room.state().room_id.clone();
        let voting = self.voting.clone();
        let view = cx.entity().downgrade();
        RoomsDialog::open(
            self.room.clone(),
            current,
            voting,
            self.log.clone(),
            Rc::new(move |room_id: String, _: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| {
                    view.room.join(&room_id);
                    crate::shell::persist_setting(cx, ROOM_KEY, room_id);
                    cx.notify();
                })
                .ok();
            }),
            window,
            cx,
        );
    }

    /// Opens the search page on an empty search.
    fn start_nominating(&mut self, cx: &mut Context<Self>) {
        self.nominating = true;
        self.focus_nominate_input = true;
        self.clear_nominate_input = true;
        self.nominate_submitted = None;
        self.nominate_found = None;
        self.nominate_failure = None;
        self.nominate_refusals.clear();
        cx.notify();
    }

    fn stop_nominating(&mut self, cx: &mut Context<Self>) {
        self.nominating = false;
        self.nominate_watched.borrow_mut().clear();
        self.room.watch(&[]);
        self.nominate_found = None;
        self.nominate_failure = None;
        self._search = None;
        cx.notify();
    }

    /// The search results the room's length rule lets in; the room watches them while the page shows them.
    fn nominate_results(&self, rules: &ym_ymix::YmixRules) -> Option<Vec<YtFeedItem>> {
        let results: Vec<YtFeedItem> =
            self.nominate_found.as_ref()?.iter().filter(|item| rules.fits(item.duration_ms)).cloned().collect();
        let ids: Vec<String> = results.iter().map(|item| item.id.clone()).collect();
        let mut watched = self.nominate_watched.borrow_mut();
        if *watched != ids {
            self.room.watch(&ids);
            *watched = ids;
        }
        Some(results)
    }

    /// Esc steps back through the account pages, or from the search page to the room; true when it did.
    pub fn back(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some((pages, _)) = &self.account {
            if !pages.update(cx, |pages, cx| pages.step_back(cx)) {
                self.account = None;
                cx.notify();
            }
            return true;
        }
        if !self.nominating {
            return false;
        }
        self.stop_nominating(cx);
        true
    }

    fn submit_search(&mut self, query: String, cx: &mut Context<Self>) {
        let query = query.trim().to_owned();
        if query.is_empty() {
            self.nominate_submitted = None;
            cx.notify();
            return;
        }
        if self.nominate_submitted.as_ref() == Some(&query) {
            return;
        }
        self.nominate_submitted = Some(query.clone());
        self.nominate_found = None;
        self.nominate_failure = None;
        self.nominate_rows = LazyRows::new(self.nominate_scroll.clone(), SEARCH_ROW_ESTIMATE);
        let graph = cx.global::<AppGraph>();
        let (engine, log) = (graph.engine(), self.log.clone());
        let search = on_core(cx, {
            let log = log.clone();
            async move { engine.search(Some(&query), None, None, &log).await }
        });
        self._search = Some(cx.spawn(async move |this, cx| {
            let Some(result) = search.await else { return };
            this.update(cx, |view, cx| {
                match result {
                    Ok(page) => {
                        let mut seen = HashSet::new();
                        view.nominate_found = Some(
                            page.sections
                                .into_iter()
                                .flat_map(|section| section.items)
                                .filter(|item| item.kind == "video" && !item.live && seen.insert(item.id.clone()))
                                .collect(),
                        );
                    }
                    Err(error) => {
                        crate::feed::capture_unless_environmental(&log, &error, "ymix: search failed");
                        view.nominate_failure = Some(crate::feed::error_text(&error));
                        view.nominate_found = Some(Vec::new());
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// How a search result's vote goes out (the JVM `nominate`): as [`YmixVoting::post_vote`], with a
    /// refusal kept on the row.
    fn nominate(&self, video_id: String, cx: &Context<Self>) -> SendVote {
        let (room, voting, view) = (self.room.clone(), self.voting.clone(), cx.entity().downgrade());
        let send = Rc::new(move |amount, mut cx: AsyncWindowContext| {
            let (room, voting, view, video_id) = (room.clone(), voting.clone(), view.clone(), video_id.clone());
            async move {
                if room.state().room_id.is_none() {
                    return false;
                }
                view.update(&mut cx, |view, cx| {
                    view.nominate_refusals.remove(&video_id);
                    cx.notify();
                })
                .ok();
                let refusal = match voting.post_vote(&video_id, amount, &mut cx).await {
                    Ok(()) => return true,
                    Err(text) => text,
                };
                if let Some(text) = refusal {
                    view.update(&mut cx, |view, cx| {
                        view.nominate_refusals.insert(video_id, text);
                        cx.notify();
                    })
                    .ok();
                }
                false
            }
            .boxed_local()
        });
        SendVote { holds_order: false, send }
    }

    /// Posts the composer's text; it is cleared once it went out.
    fn send_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.chat_input.clone() else { return };
        let text = input.read(cx).value().trim().to_owned();
        if text.is_empty() || self.sending {
            return;
        }
        self.sending = true;
        cx.notify();
        let (room, log, accounts) = (self.room.clone(), self.log.clone(), self.accounts.clone());
        cx.spawn_in(window, async move |this, cx| {
            let mut captcha_token: Option<String> = None;
            let sent = loop {
                let (chatting, message, token) = (room.clone(), text.clone(), captcha_token.clone());
                let Some(result) = core(cx, async move { chatting.chat(&message, token.as_deref()).await }).await
                else {
                    break false;
                };
                match result {
                    Ok(_) => break true,
                    Err(YmixError::CaptchaRequired(ticket)) => {
                        captcha_token = match solve_captcha(accounts.clone(), cx, ticket).await {
                            CaptchaOutcome::Passed(token) => Some(token),
                            CaptchaOutcome::Renew => None,
                            CaptchaOutcome::Cancelled => break false,
                        };
                    }
                    Err(error @ YmixError::Refusal(_)) => {
                        say(cx, ymix_error_text(&error, true));
                        break false;
                    }
                    Err(error) => {
                        capture_unless_environmental(&log, &error, "ymix: chat failed");
                        say(cx, ymix_error_text(&error, false));
                        break false;
                    }
                }
            };
            this.update_in(cx, |view, window, cx| {
                if sent && let Some(input) = &view.chat_input {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
                view.sending = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn report(&mut self, message: Arc<YmixChatMessage>, window: &mut Window, cx: &mut Context<Self>) {
        let (room, log) = (self.room.clone(), self.log.clone());
        cx.spawn_in(window, async move |_, cx| {
            let result = core(cx, async move { room.report_message(&message).await }).await;
            match result {
                Some(Ok(())) => say(cx, t(Str::YmixReported).to_owned()),
                Some(Err(error)) => attempt_failed(cx, &log, &error, "report message"),
                None => {}
            }
        })
        .detach();
    }

    fn delete_message(&mut self, message: Arc<YmixChatMessage>, window: &mut Window, cx: &mut Context<Self>) {
        let (room, log) = (self.room.clone(), self.log.clone());
        cx.spawn_in(window, async move |_, cx| {
            let result = core(cx, async move { room.delete_message(&message).await }).await;
            if let Some(Err(error)) = result {
                attempt_failed(cx, &log, &error, "delete message");
            }
        })
        .detach();
    }

    fn block(&mut self, message: Arc<YmixChatMessage>, window: &mut Window, cx: &mut Context<Self>) {
        let (room, log) = (self.room.clone(), self.log.clone());
        let user = message.nickname.clone();
        cx.spawn_in(window, async move |_, cx| {
            let result = core(cx, async move { room.block(&message).await }).await;
            match result {
                Some(Ok(())) => say(cx, tf(Str::YmixBlocked, &[&user])),
                Some(Err(error)) => attempt_failed(cx, &log, &error, "block"),
                None => {}
            }
        })
        .detach();
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.nominate_input.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(t(Str::YmixNominateSearch)));
            let subscription = cx.subscribe_in(&input, window, |view, input, event: &InputEvent, _, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    view.submit_search(input.read(cx).value().to_string(), cx);
                }
            });
            self._subscriptions.push(subscription);
            self.nominate_input = Some(input);
        }
        if self.chat_input.is_none() {
            let input = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder(t(Str::YmixChatInput))
                    .auto_grow(1, CHAT_MAX_LINES)
                    .submit_on_enter(true)
            });
            let subscription =
                cx.subscribe_in(&input, window, |view, input, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        let value = input.read(cx).value().to_string();
                        let kept: String = value.replace(['\r', '\n'], " ").chars().take(CHAT_MAX_CHARS).collect();
                        if kept != value {
                            input.update(cx, |input, cx| {
                                let caret = input.cursor().min(kept.len());
                                input.set_value(kept, window, cx);
                                input.set_selected_range(caret..caret, cx);
                            });
                        }
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => view.send_chat(window, cx),
                    _ => {}
                });
            self._subscriptions.push(subscription);
            self.chat_input = Some(input);
        }
    }
}

/// The app's own reading of `video_id` for a vote's claim.
async fn video_claim(engine: &DynamicEngine, video_id: &str, log: &Logger) -> Result<YmixVideoMeta, EngineError> {
    let meta = engine.video_meta(video_id, log).await?;
    Ok(YmixVideoMeta {
        title: meta.title,
        channel: meta.channel,
        channel_id: meta.channel_id,
        duration_ms: meta.duration_ms,
        category: meta.category,
        family_safe: meta.family_safe,
        live: meta.live,
        countries: meta.countries,
        age_gated: meta.age_gated,
        not_found: meta.not_found,
    })
}

/// Runs `future` on the core runtime from a window task; `None` when the window or runtime is gone.
async fn core<T: Send + 'static>(
    cx: &mut AsyncWindowContext,
    future: impl Future<Output = T> + Send + 'static,
) -> Option<T> {
    let task = cx.update(|_, cx| on_core(cx, future)).ok()?;
    task.await
}

fn say(cx: &mut AsyncWindowContext, text: String) {
    cx.update(|window, cx| window.push_notification(text, cx)).ok();
}

fn attempt_failed(cx: &mut AsyncWindowContext, log: &Logger, error: &YmixError, what: &str) {
    if error.refusal().is_none() {
        capture_unless_environmental(log, error, &format!("ymix: {what} failed"));
    }
    say(cx, ymix_error_text(error, false));
}

async fn solve_captcha(
    accounts: Option<Arc<YmusicAccounts>>,
    cx: &mut AsyncWindowContext,
    ticket: String,
) -> CaptchaOutcome {
    let Some(accounts) = accounts else { return CaptchaOutcome::Cancelled };
    let Ok(answer) = cx.update(|window, cx| YmusicCaptchaDialog::open(accounts, ticket, window, cx)) else {
        return CaptchaOutcome::Cancelled;
    };
    answer.await.unwrap_or(CaptchaOutcome::Cancelled)
}

impl YmixView {
    fn render_app_bar(
        &mut self,
        state: &YmixRoomState,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let account = self.account_button(AVATAR, tones, cx);
        crate::shell::top_bar(cx)
            .children(self.bar_leading(state, 20., rail_mode(window), tones, cx))
            .child(div().flex_1())
            .child(account)
            .into_any_element()
    }

    /// The bar's start: the drawer button, the mark and the room chip (the JVM `YmixBarLeading`).
    fn bar_leading(
        &self,
        state: &YmixRoomState,
        mark_size: f32,
        rail_mode: bool,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let room_name = self.room_name(state.room_id.as_deref());
        let chip = div()
            .id("ymix-room")
            .role(Role::Button)
            .aria_label(format!("{}, {room_name}", t(Str::YmixRoomsTitle)))
            .cursor_pointer()
            .flex()
            .items_center()
            .rounded_full()
            .bg(tones.field_pill)
            .pl_4()
            .pr_2()
            .py_1()
            .gap_1()
            .text_size(px(14.))
            .font_medium()
            .text_color(tones.ink_strong)
            .child(room_name)
            .child(Icon::new(MaterialIcon::ExpandMore).size(px(18.)).text_color(tones.ink_muted))
            .on_click(cx.listener(|view, _, window, cx| view.open_rooms(window, cx)));
        let leading: AnyElement = if rail_mode {
            div().w(px(8.)).into_any_element()
        } else {
            self.bar_focus
                .button(
                    BAR_MENU,
                    action_icon("ymix-drawer", MaterialIcon::Menu, t(Str::CdMenu))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(YmixEvent::OpenDrawer))),
                    cx,
                )
                .into_any_element()
        };
        vec![
            leading,
            ymix_mark(mark_size, cx)
                .id("ymix-mark")
                .role(Role::Heading)
                .aria_level(1)
                .aria_label(t(Str::YmixSection))
                .into_any_element(),
            self.bar_focus.item(BAR_ROOM, chip, cx).into_any_element(),
        ]
    }

    /// Sign in, or the account's avatar (the JVM `AccountButton`).
    fn account_button(&self, avatar_size: f32, tones: Tones, cx: &mut Context<Self>) -> AnyElement {
        match self.account() {
            None => self
                .bar_focus
                .button(
                    BAR_ACCOUNT,
                    Button::new("ymix-sign-in")
                        .ghost()
                        .rounded_full()
                        .px_4()
                        .text_size(px(15.))
                        .font_medium()
                        .text_color(tones.accent)
                        .label(t(Str::YmixSignIn))
                        .on_click(cx.listener(|view, _, window, cx| view.open_account(window, cx))),
                    cx,
                )
                .into_any_element(),
            Some(account) => {
                let button = Button::new("ymix-account")
                    .ghost()
                    .rounded_full()
                    .size(px(avatar_size + BLOCK_GAP))
                    .p_0()
                    .accessibility_label(t(Str::YmixYourAccount))
                    .tooltip(t(Str::YmixYourAccount))
                    .child(avatar(&account.nickname, avatar_size))
                    .on_click(cx.listener(|view, _, window, cx| view.open_account(window, cx)));
                self.bar_focus.button(BAR_ACCOUNT, button, cx).into_any_element()
            }
        }
    }

    /// The app's search bar over the search page (the JVM `NominateBar` over `SearchInputBar`).
    fn render_nominate_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(input) = self.nominate_input.clone() else { return div().into_any_element() };
        if std::mem::take(&mut self.clear_nominate_input) {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        if std::mem::take(&mut self.focus_nominate_input) {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        let back = action_icon("ymix-search-back", auto_mirrored(MaterialIcon::ArrowBack), t(Str::CdBack))
            .on_click(cx.listener(|view, _, _, cx| view.stop_nominating(cx)));
        crate::search_view::search_input_bar(&self.bar_focus, back, &input, cx).into_any_element()
    }
}

/// The shell shows its rail, whose menu opens the drawer: the bar has no menu button of its own.
fn rail_mode(window: &Window) -> bool {
    let viewport = window.viewport_size();
    f32::from(viewport.width) >= 750. && f32::from(viewport.height) >= 480.
}

/// A flex child taking `weight` shares of the row (Compose's `Modifier.weight`).
fn weighted(weight: f32) -> Div {
    let mut cell = div().min_w_0().flex_basis(relative(0.));
    cell.style().flex_grow = Some(weight);
    cell.style().flex_shrink = Some(1.);
    cell
}

/// What the media area shows: the room, the clock and the live mode.
struct Media<'a> {
    state: &'a YmixRoomState,
    server_now: i64,
    following: bool,
    behind: bool,
}

impl YmixView {
    /// The locked-in next play and when it starts, captioned with a lock and "UP NEXT"; nothing before
    /// lock-in (the JVM `NextCard`).
    fn render_next_card(
        &self,
        state: &YmixRoomState,
        server_now: i64,
        compact: bool,
        on_picture: bool,
        tones: Tones,
    ) -> Option<Div> {
        let now = state.now.as_ref()?;
        let next = state.next.as_ref()?;
        let green = if on_picture { tones.accent_on_picture } else { tones.accent };
        let ink = if on_picture { white() } else { tones.ink_strong };
        let soft = if on_picture { white().opacity(0.72) } else { tones.ink_muted };
        let thumb = if compact { COMPACT_NEXT_THUMB } else { NEXT_THUMB };
        let thumb_frame = div().size(px(thumb)).flex_shrink_0().overflow_hidden().bg(tones.placeholder);
        let thumb_frame = if on_picture { thumb_frame.rounded_full() } else { thumb_frame.rounded(px(8.)) };
        let caption = h_flex()
            .id("ymix-next-caption")
            .role(Role::Label)
            .aria_label(t(Str::YmixUpNextLockedIn))
            .gap_1()
            .items_center()
            .child(Icon::new(MaterialIcon::LockOutlined).size(px(CAPTION_ICON)).text_color(green))
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(if compact { 10. } else { 11. }))
                    .font_bold()
                    .text_color(green)
                    .child(t(Str::YmixUpNext)),
            );
        Some(
            h_flex()
                .w_full()
                .gap(px(BLOCK_GAP))
                .items_center()
                .rounded(px(if on_picture { 14. } else { 12. }))
                .bg(if on_picture { tones.accent_on_picture.opacity(0.12) } else { tones.accent_soft })
                .px(px(BLOCK_GAP))
                .py(px(if compact { 8. } else { 10. }))
                .child(thumb_frame.child({
                    let image = async_image_of(Some(art_request_sources(&ymix_thumbnail_url(&next.video_id))))
                        .size_full()
                        .object_fit(ObjectFit::Cover);
                    if on_picture { image.rounded_full() } else { image.rounded(px(8.)) }
                }))
                .child(
                    v_flex().flex_1().min_w_0().child(caption).child(
                        label("ymix-next-title", play_line(next))
                            .truncate()
                            .text_size(px(if compact {
                                13.
                            } else if on_picture {
                                15.
                            } else {
                                14.
                            }))
                            .font_semibold()
                            .text_color(ink),
                    ),
                )
                .child(
                    label("ymix-next-in", tf(Str::YmixInTime, &[&clock((now.ends_at() - server_now).max(0))]))
                        .flex_shrink_0()
                        .layout_direction(LayoutDirection::Ltr)
                        .text_size(px(if compact { 12. } else { 13. }))
                        .text_color(soft),
                ),
        )
    }

    /// The radio card's pill once the next play is locked in: "Next in 0:14 · Levitating — Dua Lipa"; short,
    /// an icon labelled with the caption before the timer (the JVM `NextPill`).
    fn render_next_pill(&self, state: &YmixRoomState, server_now: i64, lead: bool, tones: Tones) -> Option<Div> {
        let now = state.now.as_ref()?;
        let next = state.next.as_ref()?;
        let timer = clock((now.ends_at() - server_now).max(0));
        let caption = tf(Str::YmixNextIn, &[&timer]);
        let icon = (!lead).then(|| {
            div().id("ymix-next-pill-icon").role(Role::Image).aria_label(caption.clone()).flex_shrink_0().child(
                Icon::new(MaterialIcon::ScheduleOutlined).size(px(PILL_ICON)).text_color(tones.accent_on_picture),
            )
        });
        Some(
            h_flex()
                .gap_2()
                .items_center()
                .min_w_0()
                .rounded_full()
                .bg(tones.accent_on_picture.opacity(0.12))
                .pl_2()
                .pr_4()
                .py_2()
                .child(
                    div()
                        .size(px(PILL_THUMB))
                        .flex_shrink_0()
                        .rounded_full()
                        .overflow_hidden()
                        .bg(tones.placeholder)
                        .child(
                            async_image_of(Some(art_request_sources(&ymix_thumbnail_url(&next.video_id))))
                                .size_full()
                                .rounded_full()
                                .object_fit(ObjectFit::Cover),
                        ),
                )
                .children(icon)
                .child(
                    h_flex()
                        .min_w_0()
                        .text_size(px(14.))
                        .text_color(white())
                        .child(div().flex_shrink_0().font_bold().text_color(tones.accent_on_picture).child(if lead {
                            caption
                        } else {
                            timer
                        }))
                        .child(div().min_w_0().truncate().child(format!(" · {}", play_line(next)))),
                ),
        )
    }

    /// Ranking | Chat, a segmented control (the JVM `Tabs`).
    fn render_tabs(&self, compact: bool, tones: Tones, cx: &mut Context<Self>) -> Stateful<Div> {
        let track = if compact { 10. } else { 12. };
        let gap = if compact { 3. } else { 4. };
        let mut row = h_flex()
            .id("ymix-tabs")
            .role(Role::TabList)
            .w_full()
            .gap(px(gap))
            .rounded(px(track))
            .bg(tones.field_pill)
            .p(px(gap));
        for (chat, text, stop) in
            [(false, Str::YmixTabRanking, STOP_TAB_RANKING), (true, Str::YmixTabChat, STOP_TAB_CHAT)]
        {
            let selected = self.chat_tab == chat;
            let tab = div().id(("ymix-tab", stop)).role(Role::Tab).aria_label(t(text)).aria_selected(selected);
            row = row.child(
                self.focus
                    .item(stop, tab, cx)
                    .flex_1()
                    .h(px(if compact { COMPACT_TAB_HEIGHT } else { TAB_HEIGHT }))
                    .rounded(px(track - gap + 1.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(selected, |tab| tab.bg(tones.tab_selected))
                    .text_size(px(if compact { 13. } else { 14. }))
                    .when(selected, |tab| tab.font_semibold())
                    .when(!selected, |tab| tab.font_medium())
                    .text_color(if selected { tones.ink_strong } else { tones.ink_muted })
                    .child(t(text))
                    .on_click(cx.listener(move |view, _, _, cx| view.select_tab(chat, cx))),
            );
        }
        row
    }

    /// The account's tickets over the ranking (the JVM `TicketsLine`): the votes it can cast now (bought ones
    /// plus the free one once ready), the refill toward the next free ticket, and Get more. Out of tickets, the
    /// strip turns to a warning.
    fn render_tickets(
        &self,
        me: &YmixMe,
        free_ticket_ms: i64,
        server_now: i64,
        horizontal: f32,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> Div {
        let free_ready = me.free_ticket_ready(server_now);
        let total = me.paid_tickets + i32::from(free_ready);
        let out = total <= 0;
        let progress = if free_ready {
            1.
        } else {
            (1. - (me.free_ticket_at - server_now) as f32 / free_ticket_ms.max(1) as f32).clamp(0., 1.)
        };
        let refill = if free_ready {
            t(Str::YmixFreeTicketReady).to_owned()
        } else {
            tf(Str::YmixFreeTicketRefill, &[&clock((me.free_ticket_at - server_now).max(0))])
        };
        let get_more = self.store.is_some().then(|| {
            let button = solid_button(
                "ymix-get-more",
                (
                    if out { tones.accent } else { tones.accent_soft },
                    if out { tones.on_accent } else { tones.accent },
                    if out { tones.accent.opacity(0.9) } else { tones.accent.opacity(0.18) },
                    if out { tones.accent.opacity(0.8) } else { tones.accent.opacity(0.24) },
                ),
                cx,
            )
            .rounded_full()
            .h(px(GET_MORE_HEIGHT))
            .px_4()
            .border_1()
            .border_color(if out { tones.accent } else { tones.accent.opacity(0.35) })
            .accessibility_label(t(Str::YmixStoreGetMore))
            .child(chip_text(t(Str::YmixStoreGetMore), 13., cx).font_bold().text_color(if out {
                tones.on_accent
            } else {
                tones.accent
            }))
            .on_click(cx.listener(|view, _, window, cx| view.voting.open_store(window, cx)));
            self.focus.button(STOP_GET_MORE, button, cx)
        });
        let ring_track = tones.divider;
        let ring_arc = tones.accent;
        div().w_full().px(px(horizontal)).pt_2().pb_1().child(
            h_flex()
                .w_full()
                .h(px(TICKETS_STRIP_HEIGHT))
                .rounded_full()
                .bg(tones.settings_card)
                .pl_4()
                .pr(px((TICKETS_STRIP_HEIGHT - GET_MORE_HEIGHT) / 2.))
                .gap_2()
                .items_center()
                .child(Icon::new(MaterialIcon::ConfirmationNumberOutlined).size(px(TICKET_ICON)).text_color(if out {
                    tones.warn_ink
                } else {
                    tones.accent
                }))
                .child(ticket_count(total, if out { tones.warn_ink } else { tones.ink_strong }, tones))
                .child(div().w(px(1.)).h(px(STRIP_DIVIDER)).flex_shrink_0().bg(tones.divider))
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| paint_refill_ring(bounds, progress, ring_track, ring_arc, window),
                    )
                    .size_4()
                    .flex_shrink_0(),
                )
                .child(
                    label("ymix-free-ticket", refill)
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .layout_direction(LayoutDirection::Ltr)
                        .text_size(px(13.))
                        .when(free_ready || out, |text| text.font_semibold())
                        .text_color(if free_ready {
                            tones.accent
                        } else if out {
                            tones.ink_strong
                        } else {
                            tones.ink_muted
                        }),
                )
                .children(get_more),
        )
    }

    /// A panel's ranking: tickets, the list, then Nominate or signing in (the JVM `RankingPanel`).
    fn render_ranking(
        &self,
        state: &YmixRoomState,
        server_now: i64,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        self.ranking_drawn.set(true);
        let tickets =
            state.me.as_ref().map(|me| self.render_tickets(me, state.rules.free_ticket_ms, server_now, 16., tones, cx));
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .children(tickets)
            .child(if state.loaded {
                crate::a11y::cached_view(self.ranking_view.clone(), list_box(false), window)
            } else {
                status_box(state.connection, tones).into_any_element()
            })
            .child(self.ranking_footer(is_live(state), tones, cx))
    }

    /// The room's ranking list as `compact` rows, #1 in its card while `lead` counts down.
    fn ranking_list(
        &self,
        state: &YmixRoomState,
        compact: bool,
        lead: Option<LeadRound>,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let top = self.voting.displayed(&state.top, cx);
        let input = RankingInput {
            top: &top,
            me: state.me.as_ref(),
            my_votes: &state.my_votes,
            loaded: state.loaded,
            compact,
            lead,
            paused: state.connection != YmixConnection::Live,
            server_now: self.room.server_now(),
        };
        self.ranking.render(input, self.voting.votes(), tones, window, cx)
    }

    /// Under the ranking: Nominate a song, or why and how to sign in (the JVM `RankingFooter`).
    /// `enabled` while the room is live: Nominate waits for it.
    fn ranking_footer(&self, enabled: bool, tones: Tones, cx: &mut Context<Self>) -> Div {
        if self.account().is_some() {
            let (fill, ink) =
                if enabled { (tones.accent, tones.on_accent) } else { (tones.surface_elevated, tones.ink_faint) };
            let nominate = solid_button("ymix-nominate", (fill, ink, fill.opacity(0.9), fill.opacity(0.8)), cx)
                .disabled(!enabled)
                .rounded_full()
                .w_full()
                .h(px(NOMINATE_HEIGHT))
                .text_size(px(15.))
                .font_bold()
                .label(t(Str::YmixNominateSong))
                .on_click(cx.listener(|view, _, _, cx| view.start_nominating(cx)));
            div().w_full().px_4().pt_2().pb(px(BLOCK_GAP)).child(self.focus.button(STOP_FIND, nominate, cx).w_full())
        } else {
            let every = minutes_label(self.voting.room.state().rules.free_ticket_ms);
            let sign_in = green_button("ymix-sign-in-to-vote", t(Str::YmixSignInToVote), tones, cx)
                .on_click(cx.listener(|view, _, window, cx| view.open_account(window, cx)));
            v_flex().w_full().child(div().h(px(1.)).w_full().bg(tones.divider)).child(
                h_flex()
                    .w_full()
                    .p_4()
                    .gap_4()
                    .items_center()
                    .child(Icon::new(MaterialIcon::ConfirmationNumberOutlined).size(px(24.)).text_color(tones.accent))
                    .child(
                        label("ymix-sign-in-hint", tf(Str::YmixSignInHint, &[&every]))
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .text_color(tones.ink_muted),
                    )
                    .child(self.focus.button(STOP_SIGN_IN, sign_in, cx)),
            )
        }
    }

    /// A panel's chat: the messages kept at the newest, then the composer or why one can't write (the JVM
    /// `ChatPanel`).
    fn render_chat(&self, state: &YmixRoomState, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.chat_drawn.set(true);
        if !state.loaded {
            return status_box(state.connection, tones);
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(crate::a11y::cached_view(self.chat_view.clone(), list_box(false), window))
            .child(self.chat_footer(state, tones, window, cx))
    }

    /// The empty state and the chat's lines, oldest first; a play shows as a line where it began (the JVM
    /// `chatItems`).
    fn chat_rows(
        &self,
        state: &YmixRoomState,
        server_now: i64,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let account_id = self.account().map(|account| account.id);
        let signed_in = account_id.is_some();
        let entries = self.chat_lines(state);
        let reported = state.reported.clone();
        let stops = self.chat_focus.list_stops(0..entries.len(), window, cx);
        let kept = stops.kept();
        let view = cx.entity().downgrade();
        let rows = self.chat_rows.render(entries.len(), 0., kept, window, |index| {
            let message = match &entries[index] {
                ChatEntry::Message(message) => message,
                ChatEntry::Played(play, current) => {
                    let line = played_line(play, *current);
                    let row = list_item(div().id(("ymix-chat-played", index)), index + 1).aria_label(line.clone());
                    return self
                        .chat_focus
                        .item(index, row, cx)
                        .w_full()
                        .px_4()
                        .py_1()
                        .child(
                            div()
                                .w_full()
                                .rounded(px(8.))
                                .bg(tones.accent_soft)
                                .p_2()
                                .line_clamp(2)
                                .text_center()
                                .text_size(px(12.))
                                .text_color(tones.accent)
                                .child(line),
                        )
                        .into_any_element();
                }
                ChatEntry::FoldedPlays(plays) => {
                    let line =
                        tf(Str::YmixChatPlayedSongs, &[&format_count(i32::try_from(plays.len()).unwrap_or(i32::MAX))]);
                    let seq = plays[0].seq;
                    let open = {
                        let view = view.clone();
                        Rc::new(move |cx: &mut App| {
                            view.update(cx, |view, cx| view.open_plays(seq, cx)).ok();
                        })
                    };
                    let on_enter = open.clone();
                    let row = div().id(("ymix-chat-plays", index)).role(Role::Button).aria_label(line.clone());
                    return self
                        .chat_focus
                        .item(index, row, cx)
                        .w_full()
                        .px_4()
                        .py_1()
                        .child(
                            h_flex()
                                .w_full()
                                .justify_center()
                                .rounded(px(8.))
                                .bg(tones.accent_soft)
                                .p_2()
                                .cursor_pointer()
                                .text_size(px(12.))
                                .text_color(tones.accent)
                                .child(line)
                                .child(Icon::new(MaterialIcon::ExpandMore).size(px(16.)).text_color(tones.accent)),
                        )
                        .on_click(move |_, _, cx| open(cx))
                        .on_action(move |_: &Confirm, _, cx| on_enter(cx))
                        .into_any_element();
                }
            };
            let is_reported = reported.contains(&message.id);
            let mine = account_id.is_some() && message.user_id == account_id;
            let can_menu = signed_in && !is_reported;
            let age = chat_age(server_now - message.at);
            let text = if is_reported { t(Str::YmixChatReported).to_owned() } else { message.text.clone() };
            let badge = message.badge;
            let spoken = [
                Some(message.nickname.clone()),
                badge.map(|badge| badge_donor_name(badge).to_owned()),
                Some(age.clone()),
                Some(text.clone()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let menu = can_menu.then(|| {
                let (view, message) = (view.clone(), message.clone());
                ItemMenu::new(move |menu, _, _| {
                    if mine {
                        let (view, message) = (view.clone(), message.clone());
                        return menu.item(
                            PopupMenuItem::new(t(Str::YmixChatDelete))
                                .icon(Icon::new(MaterialIcon::DeleteOutlined))
                                .on_click(move |_, window, cx| {
                                    view.update(cx, |view, cx| view.delete_message(message.clone(), window, cx)).ok();
                                }),
                        );
                    }
                    let (report_view, report_message) = (view.clone(), message.clone());
                    let menu = menu.item(
                        PopupMenuItem::new(t(Str::YmixChatReport))
                            .icon(Icon::new(MaterialIcon::FlagOutlined))
                            .on_click(move |_, window, cx| {
                                report_view.update(cx, |view, cx| view.report(report_message.clone(), window, cx)).ok();
                            }),
                    );
                    if message.user_id.is_none() {
                        return menu;
                    }
                    let (block_view, block_message) = (view.clone(), message.clone());
                    menu.item(
                        PopupMenuItem::new(tf(Str::YmixChatBlock, &[&message.nickname]))
                            .icon(Icon::new(MaterialIcon::Close))
                            .on_click(move |_, window, cx| {
                                block_view.update(cx, |view, cx| view.block(block_message.clone(), window, cx)).ok();
                            }),
                    )
                })
            });
            let more = menu.as_ref().map(|menu| {
                let button = sized_action_icon(
                    ("ymix-chat-more", index),
                    MaterialIcon::MoreVert,
                    t(Str::YmixChatOptions),
                    18.,
                    36.,
                );
                menu.dropdown(self.chat_focus.menu_button(index, button, cx), Anchor::TopRight)
            });
            let row = list_item(h_flex().id(("ymix-chat", index)), index + 1).aria_label(spoken);
            let row = self
                .chat_focus
                .item(index, row, cx)
                .w_full()
                .pl_4()
                .pr_2()
                .py_1()
                .gap_2()
                .items_start()
                .child(match badge {
                    Some(badge) => {
                        badge_avatar(&message.nickname, CHAT_AVATAR, badge_colors(badge, cx).ink, tones.surface)
                    }
                    None => avatar(&message.nickname, CHAT_AVATAR),
                })
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .items_center()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(14.))
                                        .font_bold()
                                        .text_color(tones.ink_strong)
                                        .child(message.nickname.clone()),
                                )
                                .when_some(badge, |line, badge| {
                                    line.child(badge_chip(("ymix-chat-badge", index), badge, false, cx))
                                })
                                .child(div().text_size(px(12.)).text_color(tones.ink_soft).child(age)),
                        )
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(if is_reported { tones.ink_soft } else { tones.ink_strong })
                                .when(is_reported, |line| line.italic())
                                .child(text),
                        ),
                )
                .children(more);
            on_right_click(row, menu.as_ref()).into_any_element()
        });
        let empty = state.chat.is_empty().then(|| {
            announced("ymix-chat-empty", t(Str::YmixChatEmpty))
                .w_full()
                .p_6()
                .text_center()
                .text_size(px(13.))
                .text_color(tones.ink_soft)
        });
        let list = stops.wrap(div().id("ymix-chat-list").w_full().child(rows), Some(t(Str::YmixTabChat).into()), cx);
        v_flex().w_full().children(empty).child(list)
    }

    /// Under the chat: the composer, the muted line for a Premium account, or for the rest the bar
    /// inviting them in (the JVM `ChatFooter`).
    fn chat_footer(&self, state: &YmixRoomState, tones: Tones, window: &Window, cx: &mut Context<Self>) -> Div {
        let me = state.me.as_ref();
        let signed_in = self.account().is_some();
        let footer: AnyElement = if me.is_some_and(|me| me.can_chat) {
            self.render_composer(tones, window, cx).into_any_element()
        } else if signed_in && me.is_some_and(|me| me.premium) {
            muted_line(tones).into_any_element()
        } else {
            chat_invite(tones, self.invite_button(signed_in, tones, cx)).into_any_element()
        };
        div().w_full().px(px(CHAT_BAR_INSET)).py_2().child(footer)
    }

    /// The way into the chat: sign-in while signed out, then the ticket shop, where there is a store.
    fn invite_button(&self, signed_in: bool, tones: Tones, cx: &mut Context<Self>) -> Option<Div> {
        let button = if signed_in {
            self.store.as_ref()?;
            green_button("ymix-get-tickets", t(Str::YmixStoreGetTickets), tones, cx)
                .on_click(cx.listener(|view, _, window, cx| view.voting.open_store(window, cx)))
        } else {
            green_button("ymix-chat-sign-in", t(Str::YmixSignIn), tones, cx)
                .on_click(cx.listener(|view, _, window, cx| view.open_account(window, cx)))
        };
        Some(self.focus.button(STOP_CHAT_INVITE, button, cx))
    }

    /// The chat's field, a pill that grows with the message and sends it; Enter sends too (the JVM
    /// `ChatComposer`).
    fn render_composer(&self, tones: Tones, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(input) = self.chat_input.clone() else { return div() };
        let draft = input.read(cx).value();
        let ready = !draft.trim().is_empty() && !self.sending;
        let left = CHAT_MAX_CHARS.saturating_sub(draft.chars().count());
        let focused = input.focus_handle(cx).is_focused(window);
        let fill = if ready { tones.accent } else { transparent_black() };
        let shift = if ym_i18n::is_rtl() { -SEND_ICON_SHIFT } else { SEND_ICON_SHIFT };
        let icon = auto_mirrored(MaterialIcon::Send).size(px(SEND_ICON)).text_color(if ready {
            tones.on_accent
        } else {
            tones.ink_faint
        });
        let send = solid_button(
            "ymix-chat-send",
            (fill, tones.on_accent, tones.accent.opacity(0.9), tones.accent.opacity(0.8)),
            cx,
        )
        .rounded_full()
        .size(px(SEND_BUTTON))
        .p_0()
        .accessibility_label(t(Str::YmixChatSend))
        .tooltip(t(Str::YmixChatSend))
        .disabled(!ready)
        .child(div().relative().left(px(shift)).child(icon))
        .on_click(cx.listener(|view, _, window, cx| view.send_chat(window, cx)));
        let field = Textarea::new(&input).appearance(false).text_size(px(15.));
        v_flex()
            .w_full()
            .gap_1()
            .when(CHAT_LINK.is_match(&draft), |composer| {
                composer.child(
                    label("ymix-chat-links", t(Str::YmixChatLinks))
                        .px_4()
                        .text_size(px(12.))
                        .text_color(tones.ink_soft),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .min_h(px(COMPOSER_HEIGHT))
                    .rounded(px(COMPOSER_HEIGHT / 2.))
                    .border_1()
                    .border_color(if focused { tones.accent } else { transparent_black() })
                    .bg(tones.field_pill)
                    .pl(px(6.))
                    .pr(px(3.))
                    .items_end()
                    .child(
                        self.focus
                            .field(STOP_CHAT_FIELD, &input.focus_handle(cx), field, cx)
                            .flex_1()
                            .min_w_0()
                            .py(px(3.)),
                    )
                    .when(left <= CHAT_CHARS_LEFT_SHOWN, |pill| {
                        pill.child(
                            h_flex()
                                .h(px(COMPOSER_HEIGHT - 2.))
                                .px_2()
                                .items_center()
                                .text_size(px(12.))
                                .font_bold()
                                .text_color(tones.accent)
                                .child(left.to_string()),
                        )
                    })
                    .child(self.focus.button(STOP_CHAT_SEND, send, cx).mb(px(3.))),
            )
    }

    /// The search results: vote for a video; one the room's filter would refuse says why up front.
    fn render_nominate_page(
        &self,
        state: &YmixRoomState,
        server_now: i64,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        self.ranking_drawn.set(true);
        let room_name = self.room_name(state.room_id.as_deref());
        let page = v_flex().size_full().bg(tones.surface).child(nominate_header(state, &room_name, server_now, tones));
        let ranks = rank_numbers(&state.top);
        let results = self.nominate_results(&state.rules);
        match (&self.nominate_submitted, results) {
            (Some(_), None) => page.child(h_flex().w_full().p_6().justify_center().child(Spinner::new())),
            (_, Some(_)) if self.nominate_failure.is_some() => page.child(
                alert("ymix-nominate-failure", self.nominate_failure.clone().unwrap_or_default())
                    .p_4()
                    .text_size(px(14.))
                    .text_color(tones.ink_muted),
            ),
            (_, Some(list)) if list.is_empty() => page.child(
                announced("ymix-nothing-found", t(Str::YmixNothingFound))
                    .p_4()
                    .text_size(px(14.))
                    .text_color(tones.ink_muted),
            ),
            (_, Some(list)) => {
                let stops = self.nominate_focus.list_stops(0..list.len(), window, cx);
                let kept = stops.kept();
                let tickers = VoteTickers::of("ymix-nominate-tickers", window, cx);
                let rows = self.nominate_rows.render(list.len(), 0., kept, window, |index| {
                    let item = &list[index];
                    let position = state.top.iter().position(|candidate| candidate.video_id == item.id);
                    let candidate = position.map(|position| &state.top[position]);
                    let rank = position.and_then(|position| ranks[position]);
                    let watched = position.is_none().then(|| state.watched.get(&item.id)).flatten();
                    let cooldown_until =
                        watched.and_then(|watched| watched.cooldown_until).filter(|until| *until > server_now);
                    let status = if state.now.as_ref().is_some_and(|now| now.video_id == item.id) {
                        Some(t(Str::YmixPlayingNow).to_owned())
                    } else if state.next.as_ref().is_some_and(|next| next.video_id == item.id) {
                        Some(t(Str::YmixLockedIn).to_owned())
                    } else {
                        None
                    };
                    let score = candidate
                        .map(|candidate| candidate.score)
                        .or_else(|| watched.map(|watched| watched.score).filter(|score| *score > 0));
                    let live_mine = state.my_votes.tickets_on(&item.id);
                    let run = self.voting.run_on(&item.id, score, live_mine, cx);
                    let mine = run.map_or(live_mine, |run| run.mine);
                    let box_state = if let Some(until) = cooldown_until {
                        VoteBoxState::Cooling(until - server_now)
                    } else if mine > 0 {
                        VoteBoxState::Voted(
                            run.map_or(score, |run| Some(run.count)),
                            mine,
                            run.map_or(0, |run| run.run_count),
                        )
                    } else {
                        VoteBoxState::Votable(score)
                    };
                    let rank_line =
                        rank.filter(|_| status.is_none()).map(|rank| tf(Str::YmixRankIn, &[&rank, &room_name]));
                    let refusal = self.nominate_refusals.get(&item.id).cloned().or_else(|| {
                        let until = cooldown_until.filter(|_| status.is_none())?;
                        Some(tf(Str::YmixErrorCooldown, &[&minutes_label(until - server_now)]))
                    });
                    let channel = item.channel_title.clone().or_else(|| item.subtitle_line1.clone());
                    let spoken = [
                        Some(item.title.clone()),
                        channel.clone(),
                        item.duration.clone(),
                        rank_line.clone(),
                        refusal.clone(),
                        status.clone(),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", ");
                    let slide = status.is_none().then(|| tickers.slide(&item.id, box_state)).flatten();
                    let trailing: AnyElement = if let Some(status) = status {
                        div()
                            .max_w(px(96.))
                            .flex_shrink_0()
                            .text_right()
                            .text_size(px(12.))
                            .text_color(tones.ink_muted)
                            .child(status)
                            .into_any_element()
                    } else if box_state.tappable() {
                        let (video_id, send) = (item.id.clone(), self.nominate(item.id.clone(), cx));
                        let tap = send.clone();
                        let mut button =
                            vote_box_button(("ymix-nominate-vote", index), box_state, false, slide, tones, cx)
                                .on_click(cx.listener(move |view, _, window, cx| {
                                    view.voting.tap(video_id.clone(), tap.clone(), window, cx)
                                }));
                        if matches!(box_state, VoteBoxState::Votable(_) | VoteBoxState::Voted(..)) {
                            let voting = self.voting.clone();
                            let (video_id, title) = (item.id.clone(), item.title.clone());
                            button = with_vote_more(
                                button,
                                Rc::new(move |window, cx| {
                                    let send = Some(send.clone());
                                    voting.open_vote_sheet(video_id.clone(), title.clone(), send, window, cx);
                                }),
                            );
                        }
                        self.nominate_focus.trailing_stop(index, 0, button, cx).into_any_element()
                    } else {
                        vote_box_static(("ymix-nominate-box", index), box_state, false, slide, tones).into_any_element()
                    };
                    let thumb = div()
                        .relative()
                        .w(px(SEARCH_THUMB.0))
                        .h(px(SEARCH_THUMB.1))
                        .flex_shrink_0()
                        .rounded(px(6.))
                        .overflow_hidden()
                        .bg(tones.placeholder)
                        .when_some(thumb_request_sources(&item.thumbs), |thumb, request| {
                            thumb.child(
                                async_image_of(Some(request)).size_full().rounded(px(6.)).object_fit(ObjectFit::Cover),
                            )
                        })
                        .when_some(item.duration.clone(), |thumb, duration| thumb.child(duration_tag(duration, tones)));
                    let row = list_item(h_flex().id(("ymix-nominate", index)), index + 1).aria_label(spoken);
                    self.nominate_focus
                        .item(index, row, cx)
                        .w_full()
                        .min_h(px(72.))
                        .px_4()
                        .py_2()
                        .gap_4()
                        .items_center()
                        .child(thumb)
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .line_clamp(2)
                                        .text_size(px(14.))
                                        .font_medium()
                                        .text_color(tones.ink_strong)
                                        .child(item.title.clone()),
                                )
                                .when_some(channel, |column, channel| {
                                    column.child(
                                        div().truncate().text_size(px(12.)).text_color(tones.ink_soft).child(channel),
                                    )
                                })
                                .when_some(rank_line, |column, line| {
                                    column.child(
                                        div()
                                            .mt(px(2.))
                                            .text_size(px(12.))
                                            .font_medium()
                                            .text_color(tones.accent_ink)
                                            .child(line),
                                    )
                                })
                                .when_some(refusal, |column, refusal| {
                                    column.child(
                                        div()
                                            .mt(px(2.))
                                            .text_size(px(12.))
                                            .text_color(tones.refusal_ink)
                                            .child(refusal),
                                    )
                                }),
                        )
                        .child(trailing)
                        .into_any_element()
                });
                tickers.animate(window);
                let list = stops.wrap(
                    div().id("ymix-nominate-list").w_full().child(rows),
                    Some(t(Str::YmixNominateSong).into()),
                    cx,
                );
                page.child(
                    div()
                        .id("ymix-nominate-scroll")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.nominate_scroll)
                        .child(list),
                )
            }
            (None, None) => page,
        }
    }

    fn panel(
        id: &'static str,
        title: Option<&'static str>,
        subtitle: Option<String>,
        content: Div,
        tones: Tones,
    ) -> Div {
        v_flex()
            .h_full()
            .rounded(px(PANEL_CORNER))
            .overflow_hidden()
            .bg(tones.surface)
            .border_1()
            .border_color(tones.divider)
            .children(title.map(|title| {
                h_flex()
                    .px_4()
                    .pt_4()
                    .pb_1()
                    .items_center()
                    .child(heading(id, 2, title).text_size(px(17.)).font_bold().text_color(tones.ink_strong))
                    .when_some(subtitle, |row, subtitle| {
                        row.child(
                            div()
                                .text_size(px(17.))
                                .font_medium()
                                .text_color(tones.ink_soft)
                                .child(format!(" · {subtitle}")),
                        )
                    })
            }))
            .child(content)
    }
}

/// "64 tickets" with the number set large in `ink` (the JVM `TicketCount`).
fn ticket_count(total: i32, ink: Hsla, tones: Tones) -> Stateful<Div> {
    let number = format_count(total);
    let line = plural(Plural::YmixTicketCount, i64::from(total), &[&number]);
    let row = h_flex()
        .id("ymix-ticket-count")
        .role(Role::Label)
        .aria_label(line.clone())
        .flex_shrink_0()
        .items_baseline()
        .whitespace_nowrap()
        .text_size(px(13.))
        .text_color(tones.ink_muted);
    let Some(at) = line.find(&number) else { return row.child(line) };
    let (before, after) = (line[..at].to_owned(), line[at + number.len()..].to_owned());
    row.when(!before.is_empty(), |row| row.child(before))
        .child(div().text_size(px(16.)).font_extrabold().text_color(ink).child(number))
        .when(!after.is_empty(), |row| row.child(after))
}

/// How far the next free ticket has come back, `progress` 0..1, as a ring filling clockwise from the top (the
/// JVM `RefillRing`).
fn paint_refill_ring(bounds: Bounds<Pixels>, progress: f32, track: Hsla, arc: Hsla, window: &mut Window) {
    let side = f32::from(bounds.size.width.min(bounds.size.height));
    let radius = (side - RING_STROKE) / 2.;
    let center = bounds.center();
    window.paint_quad(quad(
        Bounds::centered_at(center, size(px(side), px(side))),
        px(side / 2.),
        transparent_black(),
        px(RING_STROKE),
        track,
        BorderStyle::Solid,
    ));
    if progress <= 0. {
        return;
    }
    let at = |fraction: f32| {
        let angle = (fraction * 360. - 90.).to_radians();
        point(center.x + px(radius * angle.cos()), center.y + px(radius * angle.sin()))
    };
    let steps = ((progress * 48.).ceil() as usize).max(2);
    let mut path = PathBuilder::stroke(px(RING_STROKE));
    path.move_to(at(0.));
    for step in 1..=steps {
        path.line_to(at(progress * step as f32 / steps as f32));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, arc);
    }
    // Round caps.
    for end in [at(0.), at(progress)] {
        window.paint_quad(
            fill(Bounds::centered_at(end, size(px(RING_STROKE), px(RING_STROKE))), arc)
                .corner_radii(px(RING_STROKE / 2.)),
        );
    }
}

/// "Voting in Global · free ticket ready · only songs of 2–10 min are shown" (the JVM `NominateHeader`).
fn nominate_header(state: &YmixRoomState, room_name: &str, server_now: i64, tones: Tones) -> Stateful<Div> {
    let voting_in = tf(Str::YmixNominateVotingIn, &[&room_name]);
    let ticket = state.me.as_ref().map(|me| {
        if me.free_ticket_ready(server_now) {
            t(Str::YmixNominateTicketReady).to_owned()
        } else if me.paid_tickets > 0 {
            plural(Plural::YmixNominateTickets, i64::from(me.paid_tickets), &[&me.paid_tickets])
        } else {
            tf(Str::YmixNominateTicketIn, &[&clock(me.free_ticket_at - server_now)])
        }
    });
    let bold = voting_in.find(room_name).map(|at| at..at + room_name.len());
    let mut text = voting_in;
    for part in [ticket, Some(t(Str::YmixNominateOnlyFit).to_owned())].into_iter().flatten() {
        text.push_str(" · ");
        text.push_str(&part);
    }
    let highlight =
        HighlightStyle { font_weight: Some(FontWeight::BOLD), color: Some(tones.ink_strong), ..Default::default() };
    div()
        .id("ymix-nominate-context")
        .role(Role::Label)
        .aria_value(text.clone())
        .px_4()
        .pt_1()
        .pb_2()
        .text_size(px(13.))
        .text_color(tones.ink_muted)
        .child(StyledText::new(text).with_highlights(bold.map(|range| (range, highlight))))
}

/// A play in the chat: "Playing now · title · won with N votes" for the current one, the title and votes before.
fn played_line(play: &YmixPlay, current: bool) -> String {
    [
        current.then(|| t(Str::YmixPlayingNow).to_owned()),
        Some(play.title.clone()),
        play.score.map(|score| plural(Plural::YmixWonWith, i64::from(score), &[&format_count(score)])),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

/// The composer's pill for an account that may not write now.
fn muted_line(tones: Tones) -> Div {
    h_flex()
        .w_full()
        .min_h(px(COMPOSER_HEIGHT))
        .rounded(px(COMPOSER_HEIGHT / 2.))
        .bg(tones.settings_card)
        .px_4()
        .py_2()
        .gap_2()
        .items_center()
        .text_color(tones.ink_soft)
        .child(Icon::new(MaterialIcon::SpeakerNotesOffOutlined).size(px(SEND_ICON)))
        .child(label("ymix-chat-muted", t(Str::YmixChatMuted)).flex_1().min_w_0().text_size(px(14.)))
}

/// Under the chat for an account that isn't Premium: what opens the chat, and `button`, the way there
/// (the JVM `ChatInvite`).
fn chat_invite(tones: Tones, button: Option<Div>) -> Div {
    h_flex()
        .w_full()
        .rounded(px(INVITE_CORNER))
        .bg(tones.settings_card)
        .border_1()
        .border_color(tones.divider)
        .px(px(CHAT_BAR_INSET))
        .py_2()
        .gap(px(CHAT_BAR_INSET))
        .items_center()
        .child(
            div()
                .flex_shrink_0()
                .size(px(INVITE_PLATE))
                .rounded_full()
                .bg(tones.accent_soft)
                .flex()
                .items_center()
                .justify_center()
                .child(auto_mirrored(MaterialIcon::ChatOutlined).size(px(INVITE_ICON)).text_color(tones.accent)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    heading("ymix-chat-join-title", 3, t(Str::YmixChatJoinTitle))
                        .text_size(px(15.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(tones.ink_strong),
                )
                .child(
                    label("ymix-chat-join", t(Str::YmixChatJoinBody))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(tones.ink_muted),
                ),
        )
        .children(button)
}

/// "y" + green "mix", the brand mark, at `size`.
pub(crate) fn ymix_mark(size: f32, cx: &App) -> Div {
    ymix_mark_in(size, Tones::of(cx).ink_strong, cx)
}

/// A ymix room in a seek bar's duration slot: the live dot and the mark; ymix itself means live (the
/// JVM `YmixLiveTag`).
pub(crate) fn live_tag(size: f32, cx: &App) -> Div {
    h_flex().gap_1().items_center().child(live_dot(ymix_brand_green(cx))).child(ymix_mark(size, cx))
}

/// A player's artist line; while following a ymix room the ymix tag comes first, unless `tag` is false (the tag
/// is elsewhere) (the JVM `PlayerArtistLine`).
pub(crate) fn player_artist_line(text: Option<String>, size: f32, color: Hsla, tag: bool, cx: &App) -> Div {
    let line = |text: String| div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(text);
    if !tag || !crate::ymix_live::live_locked(cx) {
        return h_flex().min_w_0().text_size(px(size)).text_color(color).children(text.map(line));
    }
    h_flex()
        .min_w_0()
        .gap_1()
        .items_center()
        .text_size(px(size))
        .text_color(color)
        .child(live_tag(size, cx))
        .children(text.map(|text| line(format!("· {text}"))))
}

/// "• 1,204 listening" over the room's picture (the JVM `ListeningBadge`).
fn listening_badge(listeners: i32, tones: Tones, cx: &App) -> Div {
    h_flex()
        .line_height(relative(NATURAL_LINE))
        .gap_1()
        .items_center()
        .rounded(px(4.))
        .bg(black().opacity(0.6))
        .px_2()
        .py_1()
        .child(live_dot(tones.accent_on_picture))
        .child(
            chip_text(tf(Str::YmixListening, &[&format_count(listeners)]), 12., cx).font_medium().text_color(white()),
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

/// The seek bar's place while following a ymix room: the track's progress in ymix green, no thumb,
/// nothing to drag (the JVM `SeekSlider` under `LocalLiveLocked`).
pub(crate) fn live_progress(fraction: f32, track: Hsla, cx: &App) -> Div {
    div().h(px(20.)).w_full().flex().items_center().layout_direction(LayoutDirection::Ltr).child(
        div()
            .h(px(3.))
            .w_full()
            .rounded_full()
            .bg(track)
            .child(div().h_full().rounded_full().w(relative(fraction.clamp(0., 1.))).bg(Tones::of(cx).accent)),
    )
}

/// "Title — Channel", either left out when empty.
fn play_line(play: &YmixPlay) -> String {
    [play.title.as_str(), play.channel.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" — ")
}

/// The room loaded and its live channel is up: votes and nominations go through.
fn is_live(state: &YmixRoomState) -> bool {
    state.loaded && state.connection == YmixConnection::Live
}

fn played_fraction(now: &YmixPlay, server_now: i64) -> f32 {
    ((server_now - now.starts_at) as f32 / now.playable_ms().max(1) as f32).clamp(0., 1.)
}

/// A list's place before the room's first `state` (the JVM `RoomStatusMark`): a spinner while it connects, the
/// offline mark once it can't, the error mark after a fault.
fn status_mark(connection: YmixConnection, tones: Tones) -> AnyElement {
    match connection {
        YmixConnection::Offline => div()
            .id("ymix-offline-mark")
            .role(Role::Image)
            .aria_label(t(Str::YmixOfflineTitle))
            .child(Icon::new(MaterialIcon::CloudOffOutlined).size(px(OFFLINE_LIST_ICON)).text_color(tones.ink_faint))
            .into_any_element(),
        YmixConnection::Failed => Icon::new(MaterialIcon::ErrorOutlineOutlined)
            .size(px(OFFLINE_LIST_ICON))
            .text_color(tones.ink_faint)
            .into_any_element(),
        _ => div().text_color(tones.accent).child(Spinner::new().large()).into_any_element(),
    }
}

/// `status_mark` centred in the place of a list.
fn status_box(connection: YmixConnection, tones: Tones) -> Div {
    div().flex_1().min_h_0().w_full().flex().items_center().justify_center().child(status_mark(connection, tones))
}

/// The running bar under "Joining …": a segment sweeping across its track.
fn joining_bar(tones: Tones) -> impl IntoElement {
    let (track, bar) = (white().opacity(0.08), tones.accent_on_picture);
    div().pt_1().child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                window.request_animation_frame();
                let radius = bounds.size.height / 2.;
                window.paint_quad(fill(bounds, track).corner_radii(radius));
                let period = JOINING_SWEEP.as_millis();
                let millis = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_millis())
                    .unwrap_or_default();
                let head = (millis % period) as f32 / period as f32 * (1. + JOINING_SEGMENT);
                let (start, end) = ((head - JOINING_SEGMENT).max(0.), head.min(1.));
                let width = bounds.size.width;
                let segment = Bounds::new(
                    point(bounds.left() + width * start, bounds.top()),
                    size(width * (end - start), bounds.size.height),
                );
                window.paint_quad(fill(segment, bar).corner_radii(radius));
            },
        )
        .w(px(JOINING_BAR_WIDTH))
        .h(px(JOINING_BAR_HEIGHT)),
    )
}

fn join_button() -> Div {
    div()
        .size(px(JOIN_BUTTON))
        .rounded_full()
        .bg(black().opacity(0.6))
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(MaterialIcon::PlayArrow).size(px(JOIN_ICON)).text_color(white()))
}

impl YmixView {
    /// The room's picture before it plays (the JVM `RoomPictureStatus`): joining it, offline with Try again, the
    /// fault with Try again, or nothing playing yet.
    fn picture_status(
        &self,
        state: &YmixRoomState,
        server_now: i64,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let column = v_flex().items_center().text_center();
        match (state.connection, &state.failure) {
            (YmixConnection::Failed, Some(code)) => column
                .p_6()
                .gap_2()
                .child(
                    Icon::new(MaterialIcon::ErrorOutlineOutlined)
                        .size(px(OFFLINE_ICON))
                        .text_color(white().opacity(0.55)),
                )
                .child(
                    alert("ymix-failed", crate::queue_source::error_text(code))
                        .text_size(px(15.))
                        .font_semibold()
                        .text_color(white()),
                )
                .child(self.retry_button(tones, cx))
                .into_any_element(),
            (YmixConnection::Offline, _) => {
                let note = match state.retry_at {
                    Some(at) => tf(Str::YmixRetryingIn, &[&clock((at - server_now).max(0))]),
                    None => t(Str::YmixConnecting).to_owned(),
                };
                column
                    .p_6()
                    .gap_1()
                    .child(
                        Icon::new(MaterialIcon::CloudOffOutlined)
                            .size(px(OFFLINE_ICON))
                            .text_color(white().opacity(0.55)),
                    )
                    .child(
                        announced("ymix-offline-title", t(Str::YmixOfflineTitle))
                            .pt_1()
                            .text_size(px(17.))
                            .font_bold()
                            .text_color(white()),
                    )
                    .child(
                        label("ymix-offline-body", t(Str::YmixOfflineBody))
                            .text_size(px(13.))
                            .text_color(white().opacity(0.7)),
                    )
                    .child(self.retry_button(tones, cx))
                    .child(
                        label("ymix-retrying", note)
                            .layout_direction(LayoutDirection::Ltr)
                            .text_size(px(12.))
                            .text_color(white().opacity(0.5)),
                    )
                    .into_any_element()
            }
            _ if !state.loaded => {
                let joining = tf(Str::YmixJoining, &[&self.room_name(state.room_id.as_deref())]);
                column
                    .id("ymix-joining")
                    .role(Role::ProgressIndicator)
                    .aria_label(joining.clone())
                    .p_4()
                    .gap_2()
                    .child(ymix_mark_pulsing(34., white(), cx))
                    .child(div().text_size(px(13.)).text_color(white().opacity(0.7)).child(joining))
                    .child(joining_bar(tones))
                    .into_any_element()
            }
            _ => column
                .p_4()
                .child(
                    label("ymix-nothing-playing", t(Str::YmixNothingPlaying))
                        .text_size(px(13.))
                        .text_color(white().opacity(0.7)),
                )
                .into_any_element(),
        }
    }

    /// Try again over the room's picture: the live channel tries now.
    fn retry_button(&self, tones: Tones, cx: &mut Context<Self>) -> Div {
        let green = tones.accent_on_picture;
        let button =
            solid_button("ymix-retry", (green.opacity(0.12), green, green.opacity(0.2), green.opacity(0.28)), cx)
                .rounded_full()
                .h(px(RETRY_BUTTON_HEIGHT))
                .px_6()
                .border_1()
                .border_color(green.opacity(0.35))
                .text_size(px(14.))
                .font_bold()
                .label(t(Str::YmixTryAgain))
                .on_click(cx.listener(|view, _, _, _| view.room.retry_now()));
        div().pt_1().child(self.focus.button(STOP_RETRY, button, cx))
    }

    /// The live channel dropped after the room loaded (the JVM `ReconnectingBar`): a bar under the app bar once
    /// it has been away a moment.
    fn reconnecting_bar(&self, tones: Tones) -> Option<Div> {
        self.reconnecting_since.filter(|since| since.elapsed() >= RECONNECTING_BAR_DELAY)?;
        Some(
            h_flex()
                .w_full()
                .h(px(RECONNECTING_BAR_HEIGHT))
                .flex_shrink_0()
                .bg(tones.warn_soft)
                .gap_2()
                .items_center()
                .justify_center()
                .child(div().text_color(tones.warn_ink).child(Spinner::new().small()))
                .child(
                    announced("ymix-reconnecting", t(Str::YmixReconnecting))
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .font_medium()
                        .text_color(tones.warn_ink),
                ),
        )
    }

    /// A scrim over the whole player card before the room plays here (play) or while paused off live ("Back
    /// to live"), a tap anywhere doing what its button says (the JVM `CardOverlay`).
    fn card_overlay(&self, media: &Media, corner: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !media.following {
            return Some(self.join_overlay(corner, cx).into_any_element());
        }
        if !media.behind {
            return None;
        }
        let back_to_live =
            |view: &mut Self, cx: &mut Context<Self>| view.live.update(cx, |live, cx| live.back_to_live(cx));
        let button = solid_button(
            "ymix-live-button",
            (black().opacity(0.7), white(), black().opacity(0.8), black().opacity(0.9)),
            cx,
        )
        .rounded_full()
        .px_4()
        .py_2()
        .h_auto()
        .text_size(px(15.))
        .font_medium()
        .icon(Icon::new(MaterialIcon::PlayArrow).size(px(20.)))
        .label(t(Str::YmixBackToLive))
        .on_click(cx.listener(move |view, _, _, cx| back_to_live(view, cx)));
        Some(
            div()
                .id("ymix-behind")
                .absolute()
                .inset_0()
                .rounded(px(corner))
                .bg(black().opacity(JOIN_SCRIM))
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(move |view, _, _, cx| back_to_live(view, cx)))
                .child(self.focus.button(STOP_LIVE, button, cx))
                .into_any_element(),
        )
    }

    /// Behind the art: the thumbnail dimmed, with the ambience over it while the room plays here (the JVM
    /// `RadioBackdrop`).
    fn radio_backdrop(
        &self,
        media: &Media,
        now: &YmixPlay,
        strength: f32,
        ambience: bool,
        corner: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if ambience && media.following {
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
            .shadow(vec![BoxShadow {
                color: black().opacity(0.5),
                offset: point(px(0.), px(22.)),
                blur_radius: px(46.),
                spread_radius: px(0.),
                inset: false,
            }])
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

    /// Title, artist and "Won with N votes" over the room's picture (the JVM `RadioTitle`).
    fn radio_title(now: &YmixPlay, sizes: (f32, f32, f32), center: bool) -> Div {
        let (title_size, artist_size, won_size) = sizes;
        let column = v_flex().min_w_0();
        let column = if center { column.items_center().text_center() } else { column };
        column
            .child(
                heading("ymix-now-title", 2, now.title.clone())
                    .line_clamp(2)
                    .text_ellipsis()
                    .text_size(px(title_size))
                    .font_extrabold()
                    .text_color(white()),
            )
            .when(!now.channel.is_empty() || now.score.is_some(), |column| {
                let won = now.score.map(|score| plural(Plural::YmixWonWith, i64::from(score), &[&format_count(score)]));
                let line = h_flex().pt_1().w_full().min_w_0().items_baseline();
                let line = if center { line.justify_center() } else { line };
                // The votes stay whole; the channel gives way with an ellipsis.
                column.child(
                    line.when(!now.channel.is_empty(), |line| {
                        line.child(
                            label("ymix-now-channel", now.channel.clone())
                                .min_w_0()
                                .flex_shrink(1.)
                                .truncate()
                                .text_size(px(artist_size))
                                .text_color(white().opacity(0.78)),
                        )
                    })
                    .children(won.map(|won| {
                        let text = if now.channel.is_empty() { won } else { format!(" · {won}") };
                        label("ymix-now-won", text)
                            .flex_none()
                            .whitespace_nowrap()
                            .text_size(px(won_size))
                            .text_color(white().opacity(0.6))
                    })),
                )
            })
    }

    /// The track's progress over the room's picture, elapsed and duration under it (the JVM `RadioProgress`).
    fn radio_progress(now: &YmixPlay, server_now: i64, tones: Tones) -> Div {
        let elapsed = (server_now - now.starts_at).min(now.playable_ms()).max(0);
        v_flex()
            .w_full()
            .layout_direction(LayoutDirection::Ltr)
            .child(
                div().w_full().h(px(RADIO_PROGRESS_HEIGHT)).rounded_full().bg(white().opacity(0.15)).child(
                    div().h_full().rounded_full().w(relative(played_fraction(now, server_now))).bg(tones.accent),
                ),
            )
            .child(
                h_flex()
                    .w_full()
                    .pt_1()
                    .text_size(px(12.))
                    .text_color(white().opacity(0.6))
                    .child(div().flex_1().child(clock(elapsed)))
                    .child(clock(now.playable_ms())),
            )
    }

    /// The phone's radio card (the JVM `RadioBlock`): the art beside the title, the artist, the votes it won, its
    /// progress and the listener count, then what's next once locked in. `narrow` (a narrow landscape player
    /// side) drops the art, the wave around it and what's next's caption. `min_height` grows it to fill a
    /// landscape player side, its content centred.
    fn radio_block(
        &self,
        media: &Media,
        art: f32,
        narrow: bool,
        min_height: f32,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> Div {
        let block = div()
            .relative()
            .w_full()
            .min_h(px(min_height))
            .flex()
            .flex_col()
            .justify_center()
            .rounded(px(RADIO_CORNER))
            .overflow_hidden()
            .bg(tones.video_ground);
        let Some(now) = media.state.now.clone() else {
            return block.child(
                div().w_full().min_h(px(art)).flex().items_center().justify_center().child(self.picture_status(
                    media.state,
                    media.server_now,
                    tones,
                    cx,
                )),
            );
        };
        let space = px(16.);
        let listening = media.state.loaded.then(|| listening_line(media.state.listeners, tones, cx));
        block
            .child(self.radio_backdrop(media, &now, PHONE_STRENGTH, !narrow, RADIO_CORNER, cx))
            .child(
                v_flex()
                    .relative()
                    .p(space)
                    .gap(space)
                    .child(
                        h_flex()
                            .gap(space)
                            .items_center()
                            .when(!narrow, |row| row.child(self.radio_art(&now, art, tones, cx)))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_2()
                                    .child(Self::radio_title(&now, (20., 14., 12.), false))
                                    .child(div().pt_2().child(Self::radio_progress(&now, media.server_now, tones)))
                                    .children(listening),
                            ),
                    )
                    .children(
                        self.render_next_pill(media.state, media.server_now, !narrow, tones)
                            .map(|pill| h_flex().w_full().child(pill.w_full())),
                    ),
            )
            .children(self.card_overlay(media, RADIO_CORNER, cx))
    }

    /// Before the room plays here: the play button in the middle of the scrim; a tap anywhere tunes in (the JVM
    /// `JoinOverlay`).
    fn join_overlay(&self, corner: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let overlay = div().id("ymix-join").role(Role::Button).aria_label(t(Str::YmixListenLive));
        self.focus
            .item(STOP_JOIN, overlay, cx)
            .absolute()
            .inset_0()
            .rounded(px(corner))
            .bg(black().opacity(JOIN_SCRIM))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(cx.listener(|view, _, _, cx| view.live.update(cx, |live, cx| live.start(cx))))
            .child(join_button())
    }

    /// The player column (the JVM `RadioColumn`): the listener count in its corner, the radio art centred, the
    /// title under it and what plays next at the bottom.
    fn radio_column(
        &self,
        media: &Media,
        art: f32,
        column_width: f32,
        column_height: f32,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> Div {
        let column = div().relative().h_full().rounded(px(PANEL_CORNER)).overflow_hidden().bg(tones.video_ground);
        let Some(now) = media.state.now.clone() else {
            let status = self.picture_status(media.state, media.server_now, tones, cx);
            return column.flex().items_center().justify_center().child(status);
        };
        let side = art.min(column_width - 32.).min(column_height * 0.5).max(ART_MIN);
        let listening = media
            .state
            .loaded
            .then(|| listening_badge(media.state.listeners, tones, cx).absolute().top(px(16.)).left(px(16.)));
        column
            .child(self.radio_backdrop(media, &now, 1., true, PANEL_CORNER, cx))
            .child(
                v_flex()
                    .relative()
                    .size_full()
                    .p_4()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .items_center()
                            .justify_center()
                            .gap_4()
                            .child(self.radio_art(&now, side, tones, cx))
                            .child(Self::radio_title(
                                &now,
                                (if art == RADIO_ART_LARGE { 26. } else { 24. }, 15., 13.),
                                true,
                            ))
                            .child(div().w(px(side)).child(Self::radio_progress(&now, media.server_now, tones))),
                    )
                    .children(self.render_next_card(media.state, media.server_now, false, true, tones)),
            )
            .children(listening)
            .children(self.card_overlay(media, PANEL_CORNER, cx))
    }

    /// Phone portrait (F-phone-portrait*.dc.html; the JVM `PortraitRoom`): the radio card over the tabs (with the
    /// tickets strip) and the tab's own list. The card is a collapsing header: every wheel or trackpad scroll, in
    /// either direction, moves it first and the list takes the rest; the app's own scrolls (the chat opening on
    /// its newest line) leave it alone. Each tab keeps its own scroll position; Nominate or the chat field stays
    /// at the bottom.
    fn render_portrait(
        &mut self,
        media: &Media,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = media.state;
        let server_now = media.server_now;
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
        let measured = self.radio_height.clone();
        let view = cx.entity().downgrade();
        let card = div()
            .relative()
            .w_full()
            .px_4()
            .pt_2()
            .pb(px(BLOCK_GAP))
            .child(self.radio_block(media, RADIO_ART_PHONE, false, 0., tones, cx))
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
        let tickets = (!self.chat_tab)
            .then(|| {
                state
                    .me
                    .as_ref()
                    .map(|me| self.render_tickets(me, state.rules.free_ticket_ms, server_now, 16., tones, cx))
            })
            .flatten();
        let tabs = v_flex()
            .w_full()
            .bg(tones.surface)
            .pb_1()
            .when(pinned, |header| header.border_b_1().border_color(tones.divider))
            .child(div().w_full().px_4().pt_1().child(self.render_tabs(false, tones, cx)))
            .children(tickets);
        if !self.chat_tab {
            self.ranking_drawn.set(true);
        }
        let list: AnyElement = if !state.loaded {
            status_box(state.connection, tones).size_full().into_any_element()
        } else if self.chat_tab {
            self.chat_drawn.set(true);
            crate::a11y::cached_view(self.chat_view.clone(), list_box(true), window)
        } else {
            crate::a11y::cached_view(self.ranking_view.clone(), list_box(true), window)
        };
        let list_bounds = self.portrait_list_bounds.clone();
        let list_area = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(list)
            .when(pinned, |area| area.child(crate::shell::elevation_shadow(false)))
            .child(canvas(move |bounds, _, _| list_bounds.set(bounds), |_, _, _, _| {}).absolute().inset_0());
        let footer = if self.chat_tab {
            state.loaded.then(|| self.chat_footer(state, tones, window, cx))
        } else {
            Some(self.ranking_footer(is_live(state), tones, cx))
        };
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
            let scroll = if self.chat_tab { &self.chat_scroll } else { &self.ranking.scroll };
            let offset = scroll.offset();
            let lowest = -scroll.max_offset().y;
            scroll.set_offset(point(offset.x, (offset.y + px(rest)).clamp(lowest, px(0.))));
        }
        cx.notify();
    }

    /// Phone portrait's chat just opened: with less than `PORTRAIT_CHAT_MIN_SHOWN` of chat under it, the card
    /// collapses.
    fn collapse_if_short(&mut self, cx: &mut Context<Self>) {
        if !self.chat_tab || f32::from(self.chat_scroll.bounds().size.height) >= PORTRAIT_CHAT_MIN_SHOWN {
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
    /// `LandscapeRoom`): one bar with the room, the Ranking | Chat tabs and the account; under it the
    /// player on the left (`LANDSCAPE_PLAYER_SHARE` of the width): the player column from
    /// `LANDSCAPE_COLUMN_FROM` of height, else the phone's radio card with its art scaled to fit; and
    /// tickets and the list on the right with a floating Nominate. It takes the whole page when there is
    /// no mini player.
    fn render_landscape(
        &mut self,
        media: &Media,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = media.state;
        let server_now = media.server_now;
        let player_width = self.width.get() * LANDSCAPE_PLAYER_SHARE;
        let art = ((player_width - 64.) * 0.4).clamp(RADIO_ART_LANDSCAPE_MIN, RADIO_ART_PHONE);
        let bar = h_flex()
            .w_full()
            .min_h(px(BUTTON_HEIGHT))
            .px_2()
            .gap_2()
            .items_center()
            .child(h_flex().w(px(player_width - 8.)).flex_shrink_0().gap_2().items_center().children(self.bar_leading(
                state,
                18.,
                rail_mode(window),
                tones,
                cx,
            )))
            .child(div().flex_1().min_w_0().child(self.render_tabs(true, tones, cx)))
            .child(self.account_button(COMPACT_AVATAR, tones, cx));
        let side_height = self.landscape_height.get();
        let left = if side_height >= LANDSCAPE_COLUMN_FROM {
            div().w(px(player_width)).flex_shrink_0().h_full().pl_4().pt_1().pb_2().child(self.radio_column(
                media,
                RADIO_ART,
                player_width - 16.,
                side_height - 12. - 32.,
                tones,
                cx,
            ))
        } else {
            div().w(px(player_width)).flex_shrink_0().h_full().child(
                div().id("ymix-landscape-card").size_full().overflow_y_scroll().pl_4().pt_1().pb_2().child(
                    self.radio_block(media, art, player_width < LANDSCAPE_ART_FROM, side_height - 12., tones, cx),
                ),
            )
        };
        let measured = self.landscape_height.clone();
        let left = left.relative().child(
            canvas(move |bounds, _, _| measured.set(f32::from(bounds.size.height)), |_, _, _, _| {})
                .absolute()
                .size_full(),
        );
        let body: Div = if self.chat_tab {
            self.render_chat(state, tones, window, cx)
        } else {
            self.ranking_drawn.set(true);
            let tickets = state
                .me
                .as_ref()
                .map(|me| self.render_tickets(me, state.rules.free_ticket_ms, server_now, 0., tones, cx));
            v_flex().flex_1().min_h_0().w_full().children(tickets).child(if !state.loaded {
                status_box(state.connection, tones).into_any_element()
            } else {
                crate::a11y::cached_view(self.ranking_view.clone(), list_box(false), window)
            })
        };
        let floating = (!self.chat_tab).then(|| {
            let signed_in = self.account().is_some();
            let enabled = !signed_in || is_live(state);
            let (fill, ink) =
                if enabled { (tones.accent, tones.on_accent) } else { (tones.surface_elevated, tones.ink_faint) };
            let button = solid_button("ymix-floating", (fill, ink, fill.opacity(0.9), fill.opacity(0.8)), cx)
                .disabled(!enabled)
                .rounded_full()
                .h(px(BUTTON_HEIGHT))
                .px_4()
                .text_size(px(14.))
                .font_bold()
                .shadow(vec![BoxShadow {
                    color: black().opacity(0.4),
                    offset: point(px(0.), px(6.)),
                    blur_radius: px(18.),
                    spread_radius: px(0.),
                    inset: false,
                }])
                .when(signed_in, |button| button.icon(Icon::new(MaterialIcon::Search).size(px(18.))))
                .label(t(if signed_in { Str::YmixNominate } else { Str::YmixSignInToVote }))
                .on_click(cx.listener(move |view, _, window, cx| {
                    if signed_in {
                        view.start_nominating(cx);
                    } else {
                        view.open_account(window, cx);
                    }
                }));
            div().absolute().right(px(16.)).bottom(px(8.)).child(self.focus.button(
                if signed_in { STOP_FIND } else { STOP_SIGN_IN },
                button,
                cx,
            ))
        });
        let right = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(v_flex().size_full().pl_4().pr_2().child(body))
            .children(floating);
        v_flex()
            .size_full()
            .bg(tones.surface)
            .child(bar)
            .child(h_flex().flex_1().min_h_0().w_full().child(left).child(right))
            .into_any_element()
    }

    /// From `PLAYER_TABS_FROM` (the JVM `ColumnsRoom`): the player column beside Ranking | Chat tabs, or from
    /// `THREE_COLUMNS_FROM` beside Ranking and Chat, weighted 1 : 1.3 : 1.4.
    fn render_columns(
        &mut self,
        media: &Media,
        three: bool,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = media.state;
        let server_now = media.server_now;
        let art =
            if f32::from(window.viewport_size().width) >= RADIO_ART_LARGE_FROM { RADIO_ART_LARGE } else { RADIO_ART };
        let width = self.width.get();
        let height = self.columns_height.get();
        let row = h_flex().size_full().bg(tones.surface_dim).p(px(MARGIN_EXPANDED)).gap(px(MARGIN_EXPANDED));
        let row = if three {
            let column_width = (width - MARGIN_EXPANDED * 4.) / 3.7;
            let ranking = self.render_ranking(state, server_now, tones, window, cx);
            let chat = self.render_chat(state, tones, window, cx);
            let room_name = self.room_name(state.room_id.as_deref());
            row.child(weighted(1.).h_full().child(self.radio_column(media, art, column_width, height, tones, cx)))
                .child(weighted(1.3).h_full().child(Self::panel(
                    "ymix-ranking-heading",
                    Some(t(Str::YmixRanking)),
                    Some(room_name),
                    ranking,
                    tones,
                )))
                .child(weighted(1.4).h_full().child(Self::panel(
                    "ymix-chat-heading",
                    Some(t(Str::YmixTabChat)),
                    None,
                    chat,
                    tones,
                )))
        } else {
            let player_width = PLAYER_COLUMN_WIDTH.min((width - MARGIN_EXPANDED * 3.) * 0.45);
            let tabs = div().w_full().max_w(px(300.)).child(self.render_tabs(false, tones, cx));
            let content = if self.chat_tab {
                self.render_chat(state, tones, window, cx)
            } else {
                self.render_ranking(state, server_now, tones, window, cx)
            };
            row.child(div().w(px(player_width)).flex_shrink_0().h_full().child(self.radio_column(
                media,
                art,
                player_width,
                height,
                tones,
                cx,
            )))
            .child(
                weighted(1.).h_full().child(Self::panel(
                    "ymix-tabs-panel",
                    None,
                    None,
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(div().w_full().px_4().pt_4().pb_1().child(tabs))
                        .child(content),
                    tones,
                )),
            )
        };
        let measured = self.columns_height.clone();
        row.child(
            canvas(
                move |bounds, _, _| measured.set(f32::from(bounds.size.height) - MARGIN_EXPANDED * 2. - 32.),
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .relative()
        .into_any_element()
    }
}

impl Render for YmixView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((pages, _)) = &self.account {
            self.tell_view(false, false);
            return div().size_full().child(pages.clone());
        }
        self.ensure_inputs(window, cx);
        let tones = Tones::of(cx);
        let state = self.room.state();
        let server_now = self.room.server_now();
        let (following, behind) = {
            let live = self.live.read(cx);
            (live.following(), live.behind())
        };
        if self.width.get() <= 0. {
            self.width.set(crate::feed::feed_width(window));
        }
        let layout = ymix_layout(window);
        self.layout.set(layout);
        self.chat_drawn.set(false);
        self.ranking_drawn.set(false);
        let bar = if self.nominating {
            Some(self.render_nominate_bar(window, cx))
        } else if layout == YmixLayout::Landscape {
            None
        } else {
            Some(self.render_app_bar(&state, tones, window, cx))
        };
        let media = Media { state: &state, server_now, following, behind };
        let body: AnyElement = if self.nominating {
            self.render_nominate_page(&state, server_now, tones, window, cx).into_any_element()
        } else {
            let room = match layout {
                YmixLayout::Portrait => self.render_portrait(&media, tones, window, cx),
                YmixLayout::Landscape => self.render_landscape(&media, tones, window, cx),
                YmixLayout::PlayerTabs => self.render_columns(&media, false, tones, window, cx),
                YmixLayout::ThreeColumns => self.render_columns(&media, true, tones, window, cx),
            };
            v_flex()
                .size_full()
                .children(self.reconnecting_bar(tones))
                .child(div().flex_1().min_h_0().w_full().child(room))
                .into_any_element()
        };
        let viewing = self.shown && self.started;
        self.tell_view(viewing && self.ranking_drawn.get(), viewing && self.chat_drawn.get());
        self.follow_chat();
        self.chat_was_drawn.set(self.chat_drawn.get());
        let measured = self.width.clone();
        let view = cx.entity().downgrade();
        v_flex()
            .size_full()
            .relative()
            .bg(tones.surface)
            .line_height(relative(NATURAL_LINE))
            .children(bar)
            .child(div().flex_1().min_h_0().w_full().child(body))
            .child(
                canvas(
                    move |bounds, window, _| {
                        let width = f32::from(bounds.size.width);
                        if (measured.replace(width) - width).abs() > 0.5 {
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
    }
}

type OnPick = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// The room list (the JVM `RoomsDialog`): everyone can listen anywhere; votes count in Global and the
/// caller's own country.
pub struct RoomsDialog {
    current: Option<String>,
    /// For the rooms' names, read as drawn: they may come in after the dialog opens.
    voting: YmixVoting,
    on_pick: OnPick,
    rooms: Option<Vec<YmixRoomInfo>>,
    failure: Option<String>,
    focus: FocusList,
    scroll: ScrollHandle,
}

impl RoomsDialog {
    fn open(
        room: Arc<YmixRoom>,
        current: Option<String>,
        voting: YmixVoting,
        log: Logger,
        on_pick: OnPick,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| {
            let load = on_core(cx, async move { room.rooms().await });
            cx.spawn(async move |this, cx| {
                let Some(result) = load.await else { return };
                this.update(cx, |dialog: &mut Self, cx| {
                    match result {
                        Ok(rooms) => dialog.rooms = Some(rooms),
                        Err(error) => {
                            capture_unless_environmental(&log, &error, "ymix: room list failed");
                            dialog.failure = Some(ymix_error_text(&error, false));
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
            let scroll = ScrollHandle::new();
            Self {
                current,
                voting,
                on_pick,
                rooms: None,
                failure: None,
                focus: FocusList::modal(Some(scroll.clone()), cx),
                scroll,
            }
        });
        window.open_dialog(cx, move |dialog, window, _| chrome(dialog, DEFAULT_WIDTH, window).child(view.clone()));
    }

    fn name(&self, room_id: &str) -> String {
        self.voting.room_name(Some(room_id))
    }

    fn row(&self, index: usize, info: &YmixRoomInfo, own_country: bool, tones: Tones, cx: &App) -> AnyElement {
        let current = self.current.as_deref() == Some(info.id.as_str());
        let global = info.id == GLOBAL_ROOM;
        let name = self.name(&info.id);
        let detail: Vec<String> = [
            Some(tf(Str::YmixListening, &[&format_count(info.listeners)])),
            info.now.as_ref().map(|now| now.title.clone()),
        ]
        .into_iter()
        .flatten()
        .collect();
        let detail = detail.join(" · ");
        let marks = [
            own_country.then(|| t(Str::YmixYourCountry).to_owned()),
            current.then(|| t(Str::YmixCurrentRoom).to_owned()),
            (!current && !info.can_vote).then(|| t(Str::YmixListenOnly).to_owned()),
        ];
        let spoken =
            [Some(name.clone())].into_iter().chain(marks).chain([Some(detail.clone())]).flatten().collect::<Vec<_>>();
        let (room_id, on_pick) = (info.id.clone(), self.on_pick.clone());
        let pick = Rc::new(move |window: &mut Window, cx: &mut App| {
            window.close_dialog(cx);
            on_pick(room_id.clone(), window, cx);
        });
        let on_enter = pick.clone();
        let row = div().id(("ymix-room-row", index)).role(Role::Button).aria_label(spoken.join(", "));
        self.focus
            .item(index, row, cx)
            .w_full()
            .flex()
            .items_center()
            .gap_4()
            .px(px(ROW_HORIZONTAL))
            .py_2()
            .cursor_pointer()
            .when(current, |row| row.bg(tones.accent_soft))
            .hover(|style| style.bg(tones.accent_soft))
            .child(
                div()
                    .size(px(40.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(if global { tones.accent } else { tones.field_pill })
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|badge| {
                        if global {
                            badge.child(
                                Icon::new(MaterialIcon::PublicOutlined).size(px(24.)).text_color(tones.on_accent),
                            )
                        } else {
                            badge.text_size(px(13.)).font_bold().text_color(tones.ink_strong).child(info.id.clone())
                        }
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().text_size(px(15.)).font_medium().text_color(tones.ink_strong).child(name))
                            .when(own_country, |line| {
                                line.child(
                                    div()
                                        .rounded(px(4.))
                                        .bg(tones.accent_soft)
                                        .px_1()
                                        .py(px(2.))
                                        .text_size(px(10.))
                                        .font_bold()
                                        .text_color(tones.accent)
                                        .child(t(Str::YmixYourCountry)),
                                )
                            }),
                    )
                    .child(div().truncate().text_size(px(12.)).text_color(tones.ink_soft).child(detail)),
            )
            .map(|row| {
                if current {
                    row.child(Icon::new(MaterialIcon::Check).size(px(24.)).text_color(tones.accent))
                } else if !info.can_vote {
                    row.child(Icon::new(MaterialIcon::HeadphonesOutlined).size(px(18.)).text_color(tones.ink_soft))
                } else {
                    row
                }
            })
            .on_click(move |_, window, cx| pick(window, cx))
            // The dialog binds Enter to closing; a focused row takes it first.
            .on_action(move |_: &Confirm, window, cx| on_enter(window, cx))
            .into_any_element()
    }
}

impl Render for RoomsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let mut list = v_flex().w_full().py_2().child(
            label("ymix-rooms-hint", t(Str::YmixRoomsHint))
                .px(px(ROW_HORIZONTAL))
                .py_2()
                .text_size(px(13.))
                .text_color(tones.ink_soft),
        );
        let mut count = 0;
        match (&self.failure, &self.rooms) {
            (Some(failure), _) => {
                list = list.child(
                    alert("ymix-rooms-failure", failure.clone())
                        .px(px(ROW_HORIZONTAL))
                        .py_2()
                        .text_size(px(14.))
                        .text_color(tones.ink_muted),
                )
            }
            (None, None) => list = list.child(h_flex().w_full().p_6().justify_center().child(Spinner::new())),
            (None, Some(rooms)) => {
                let voting: Vec<&YmixRoomInfo> = rooms.iter().filter(|info| info.can_vote).collect();
                let others: Vec<&YmixRoomInfo> = rooms.iter().filter(|info| !info.can_vote).collect();
                for info in voting {
                    list = list.child(self.row(count, info, info.id != GLOBAL_ROOM, tones, cx));
                    count += 1;
                }
                if !others.is_empty() {
                    list = list.child(
                        heading("ymix-rooms-other", 3, t(Str::YmixRoomsOther))
                            .px(px(ROW_HORIZONTAL))
                            .pt_4()
                            .pb_1()
                            .text_size(px(12.))
                            .font_bold()
                            .text_color(tones.ink_muted),
                    );
                    for info in others {
                        list = list.child(self.row(count, info, false, tones, cx));
                        count += 1;
                    }
                }
            }
        }
        let cancel = press(
            &self.focus,
            count,
            text_button("ymix-rooms-cancel", t(Str::DialogCancel), false, true, cx),
            true,
            |_, window, cx| window.close_dialog(cx),
            cx,
        );
        let column = v_flex()
            .w_full()
            .line_height(relative(NATURAL_LINE))
            .child(title_bar(t(Str::YmixRoomsTitle), cx))
            .child(scroll_body("ymix-rooms", &self.scroll, list, window, cx))
            .child(button_bar(cancel, cx));
        self.focus.container(column, 0..count + 1, cx)
    }
}

/// Out of tickets (the JVM `NoTicketDialog`): when the free ticket is back, counting down.
pub struct NoTicketDialog {
    voting: YmixVoting,
    /// The song the vote ran out of tickets on, and how a tap casts it (the JVM `NoTicketTarget`).
    video_id: String,
    send: SendVote,
    focus: FocusList,
    _tick: Task<()>,
}

type OnStore = Rc<dyn Fn(&mut Window, &mut App)>;

impl NoTicketDialog {
    fn open(voting: YmixVoting, video_id: String, send: SendVote, window: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| Self {
            voting: voting.clone(),
            video_id,
            send,
            focus: FocusList::modal(None, cx),
            _tick: clock_tick(cx),
        });
        *voting.no_ticket.borrow_mut() = Some(view.downgrade());
        window.open_dialog(cx, move |dialog, window, _| {
            let open = voting.no_ticket.clone();
            chrome(dialog, DEFAULT_WIDTH, window).on_close(move |_, _, _| *open.borrow_mut() = None).child(view.clone())
        });
    }

    fn close(voting: &YmixVoting, window: &mut Window, cx: &mut App) {
        *voting.no_ticket.borrow_mut() = None;
        window.close_dialog(cx);
    }
}

impl Render for NoTicketDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let room = self.voting.room.clone();
        let server_now = room.server_now();
        let me = room.state().me.clone();
        let every = minutes_label(room.state().rules.free_ticket_ms);
        let held = me.as_ref().map_or(0, |me| me.tickets(server_now));
        let ready = held > 0;
        let countdown = me.filter(|_| !ready).map(|me| {
            v_flex()
                .items_center()
                .pt_2()
                .gap_2()
                .child(
                    label("ymix-next-free-ticket", t(Str::YmixNextFreeTicket))
                        .text_size(px(13.))
                        .font_medium()
                        .text_color(tones.ink_muted),
                )
                .child(
                    div()
                        .layout_direction(LayoutDirection::Ltr)
                        .text_size(px(44.))
                        .font_bold()
                        .text_color(tones.ink_strong)
                        .child(clock(me.free_ticket_at - server_now)),
                )
        });
        let you_have = ready.then(|| {
            label("ymix-no-ticket-held", plural(Plural::YmixShopYouHave, i64::from(held), &[&format_count(held)]))
                .pt_2()
                .text_center()
                .text_size(px(20.))
                .font_bold()
                .text_color(tones.ink_strong)
        });
        let body = v_flex()
            .w_full()
            .px(px(ROW_HORIZONTAL))
            .py_4()
            .gap_2()
            .items_center()
            .child(
                div()
                    .size(px(64.))
                    .rounded_full()
                    .bg(tones.accent_soft)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(MaterialIcon::ConfirmationNumberOutlined).size(px(30.)).text_color(tones.accent)),
            )
            .child(
                label("ymix-no-ticket-body", tf(Str::YmixNoTicketBody, &[&every]))
                    .text_center()
                    .text_size(px(14.))
                    .text_color(tones.ink_muted),
            )
            .children(countdown)
            .children(you_have)
            .child(
                label("ymix-no-ticket-more", t(Str::YmixNoTicketSupport))
                    .w_full()
                    .rounded(px(12.))
                    .bg(tones.surface_elevated)
                    .p_4()
                    .text_size(px(13.))
                    .text_color(tones.ink),
            );
        let on_store = self.voting.on_store();
        let get = |index: usize, primary: bool, cx: &App| {
            on_store.clone().map(|open| {
                let voting = self.voting.clone();
                let button = text_button("ymix-no-ticket-get", t(Str::YmixStoreGetTickets), primary, true, cx);
                press(
                    &self.focus,
                    index,
                    if primary { button.text_color(tones.accent) } else { button },
                    true,
                    move |_, window, cx| {
                        Self::close(&voting, window, cx);
                        open(window, cx);
                    },
                    cx,
                )
            })
        };
        let (buttons, stops) = if ready {
            let first = usize::from(on_store.is_some());
            let voting = self.voting.clone();
            let cancel = press(
                &self.focus,
                first,
                text_button("ymix-no-ticket-cancel", t(Str::DialogCancel), false, true, cx),
                true,
                move |_, window, cx| Self::close(&voting, window, cx),
                cx,
            );
            let (voting, video_id, send) = (self.voting.clone(), self.video_id.clone(), self.send.clone());
            let vote = press(
                &self.focus,
                first + 1,
                text_button("ymix-no-ticket-vote", t(Str::YmixVote), true, true, cx).text_color(tones.accent),
                true,
                move |_, window, cx| {
                    Self::close(&voting, window, cx);
                    voting.tap(video_id.clone(), send.clone(), window, cx);
                },
                cx,
            );
            let row =
                h_flex().w_full().gap_1().children(get(0, false, cx)).child(div().flex_1()).child(cancel).child(vote);
            (row, first + 2)
        } else {
            let voting = self.voting.clone();
            let wait = press(
                &self.focus,
                0,
                text_button("ymix-no-ticket-wait", t(Str::YmixNoTicketWait), false, true, cx),
                true,
                move |_, window, cx| Self::close(&voting, window, cx),
                cx,
            );
            let get = get(1, true, cx);
            let stops = if get.is_some() { 2 } else { 1 };
            (h_flex().gap_1().child(wait).children(get), stops)
        };
        let title = if ready { t(Str::YmixFreeTicketReady) } else { t(Str::YmixNoTicketTitle) };
        let column = v_flex()
            .w_full()
            .line_height(relative(NATURAL_LINE))
            .child(title_bar(title, cx))
            .child(body)
            .child(button_bar(buttons, cx));
        self.focus.container(column, 0..stops, cx)
    }
}

/// Get more's dialog on desktop (DK-desktop).
const BUY_ON_ANDROID_WIDTH: f32 = 420.;
/// The vote sheet's width (VT-vote; the JVM `VoteSheet`'s dialog).
const VOTE_DIALOG_WIDTH: f32 = 440.;
const VOTE_THUMB: (f32, f32) = (64., 36.);
/// Off the spacing scale: the board's gap between the sheet's blocks.
const VOTE_BLOCK_GAP: f32 = 18.;
const VOTE_STOP_SLIDER: usize = 0;
const VOTE_STOP_CANCEL: usize = 1;
const VOTE_STOP_VOTE: usize = 2;

/// How many tickets go on a song (the JVM `VoteSheet` with a pointer, VT-vote): the song with its rank,
/// votes and how many are the account's, a slider from 1 to the tickets held, and "Vote N tickets".
pub struct VoteDialog {
    room: Arc<YmixRoom>,
    video_id: String,
    title: String,
    submit: OnAmount,
    amount: i32,
    /// The tickets held when the slider was built: its end.
    held: i32,
    slider: Entity<SliderState>,
    focus: FocusList,
    _slider_events: Subscription,
}

impl VoteDialog {
    fn open(room: Arc<YmixRoom>, video_id: String, title: String, submit: OnAmount, window: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| {
            let held = Self::held(&room);
            let (slider, events) = Self::slider(held, 1, cx);
            Self {
                room,
                video_id,
                title,
                submit,
                amount: 1,
                held,
                slider,
                focus: FocusList::modal(None, cx),
                _slider_events: events,
            }
        });
        window.open_dialog(cx, move |dialog, window, _| chrome(dialog, VOTE_DIALOG_WIDTH, window).child(view.clone()));
    }

    /// What the account can vote with now, at least 1.
    fn held(room: &YmixRoom) -> i32 {
        room.state().me.as_ref().map_or(0, |me| me.tickets(room.server_now())).max(1)
    }

    fn slider(held: i32, value: i32, cx: &mut Context<Self>) -> (Entity<SliderState>, Subscription) {
        let slider = cx.new(|_| {
            SliderState::new().min(1.).max(held.max(2) as f32).step(1.).default_value(value.clamp(1, held) as f32)
        });
        let events = cx.subscribe(&slider, |dialog, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            dialog.amount = (value.end().round() as i32).clamp(1, dialog.held);
            cx.notify();
        });
        (slider, events)
    }

    fn vote(&self, window: &mut Window, cx: &mut App) {
        let chosen = self.amount.clamp(1, self.held);
        window.close_dialog(cx);
        (self.submit)(chosen, window, cx);
    }
}

impl Render for VoteDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let held = Self::held(&self.room);
        if held != self.held {
            let (slider, events) = Self::slider(held, self.amount, cx);
            (self.held, self.slider, self._slider_events) = (held, slider, events);
            self.amount = self.amount.clamp(1, held);
        }
        let chosen = self.amount.clamp(1, held);
        let tones = Tones::of(cx);
        let state = self.room.state();
        let rank = state.top.iter().position(|candidate| candidate.video_id == self.video_id);
        let count = rank
            .map(|rank| state.top[rank].score)
            .or_else(|| state.watched.get(&self.video_id).map(|watched| watched.score));
        let mine = state.my_votes.tickets_on(&self.video_id);
        let yours = (mine > 0).then(|| plural(Plural::YmixVoteYours, i64::from(mine), &[&mine]));
        let parts: Vec<String> = [
            rank.map(|rank| tf(Str::YmixRankShort, &[&(rank + 1)])),
            count.map(|count| plural(Plural::YmixVoteCount, i64::from(count), &[&format_count(count)])),
            yours.clone(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let meta = (!parts.is_empty()).then(|| {
            let line = parts.join(" · ");
            let highlight = HighlightStyle {
                font_weight: Some(FontWeight::SEMIBOLD),
                color: Some(tones.accent),
                ..Default::default()
            };
            crate::ymix_badges::highlighted_label(
                "ymix-vote-meta",
                line,
                yours.as_deref().unwrap_or_default(),
                highlight,
            )
            .truncate()
            .text_size(px(12.))
            .text_color(tones.ink_muted)
        });
        let song = h_flex()
            .w_full()
            .gap(px(12.))
            .items_center()
            .child(
                div()
                    .w(px(VOTE_THUMB.0))
                    .h(px(VOTE_THUMB.1))
                    .flex_shrink_0()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .bg(tones.placeholder)
                    .child(
                        async_image_of(Some(art_request_sources(&ymix_thumbnail_url(&self.video_id))))
                            .size_full()
                            .object_fit(ObjectFit::Cover),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        label("ymix-vote-title", self.title.clone())
                            .truncate()
                            .text_size(px(15.))
                            .font_bold()
                            .text_color(tones.ink_strong),
                    )
                    .children(meta),
            );
        let amount = v_flex()
            .w_full()
            .items_center()
            .child(
                label("ymix-vote-amount", format_count(chosen))
                    .text_size(px(52.))
                    .line_height(px(52.))
                    .font_weight(FontWeight::BLACK)
                    .text_color(tones.ink_strong),
            )
            .child(
                label("ymix-vote-held", plural(Plural::YmixVoteSheetAmount, i64::from(chosen), &[&format_count(held)]))
                    .text_center()
                    .text_size(px(13.))
                    .text_color(tones.ink_muted),
            );
        let name = t(Str::YmixVoteMore);
        let slider = (held > 1).then(|| {
            let stop = SliderStop {
                value_text: Some(format_count(chosen).into()),
                step: Some(1.),
                ..SliderStop::new("ymix-vote-slider", name)
            };
            let bar = Slider::new(&self.slider).accessibility_label(name);
            let ends = |text: String| div().text_size(px(12.)).text_color(tones.ink_soft).child(text);
            v_flex()
                .w_full()
                .gap_1()
                .child(self.focus.slider(VOTE_STOP_SLIDER, &self.slider, stop, bar, cx).w_full())
                .child(
                    h_flex()
                        .w_full()
                        .layout_direction(LayoutDirection::Ltr)
                        .justify_between()
                        .child(ends("1".to_owned()))
                        .child(ends(format_count(held))),
                )
        });
        let body = v_flex()
            .w_full()
            .px(px(ROW_HORIZONTAL))
            .py_4()
            .gap(px(VOTE_BLOCK_GAP))
            .child(song)
            .child(amount)
            .children(slider);
        let cancel = press(
            &self.focus,
            VOTE_STOP_CANCEL,
            text_button("ymix-vote-cancel", t(Str::DialogCancel), false, true, cx),
            true,
            |_, window, cx| window.close_dialog(cx),
            cx,
        );
        let view = cx.entity().downgrade();
        let vote = press(
            &self.focus,
            VOTE_STOP_VOTE,
            text_button("ymix-vote-submit", plural(Plural::YmixVoteN, i64::from(chosen), &[&chosen]), true, true, cx)
                .text_color(tones.accent),
            true,
            move |_, window, cx| {
                view.update(cx, |dialog, cx| dialog.vote(window, cx)).ok();
            },
            cx,
        );
        let first = if held > 1 { VOTE_STOP_SLIDER } else { VOTE_STOP_CANCEL };
        let column = v_flex()
            .w_full()
            .line_height(relative(NATURAL_LINE))
            .child(title_bar(name, cx))
            .child(body)
            .child(button_bar(h_flex().gap_1().child(cancel).child(vote), cx));
        self.focus.container(column, first..VOTE_STOP_VOTE + 1, cx)
    }
}

/// Get more where Play can't sell (the JVM `BuyOnAndroidDialog`, DK-desktop): only that purchases
/// happen in the Android app.
pub struct BuyOnAndroidDialog {
    focus: FocusList,
}

impl BuyOnAndroidDialog {
    fn open(window: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| Self { focus: FocusList::modal(None, cx) });
        window
            .open_dialog(cx, move |dialog, window, _| chrome(dialog, BUY_ON_ANDROID_WIDTH, window).child(view.clone()));
    }
}

impl Render for BuyOnAndroidDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let body = h_flex()
            .w_full()
            .px(px(ROW_HORIZONTAL))
            .py_6()
            .gap_3()
            .items_center()
            .child(Icon::new(MaterialIcon::PhoneAndroidOutlined).size(px(24.)).text_color(tones.ink_muted))
            .child(
                label("ymix-buy-on-android", t(Str::YmixBuyOnAndroid))
                    .flex_1()
                    .min_w_0()
                    .text_size(px(15.))
                    .text_color(tones.ink),
            );
        let close = press(
            &self.focus,
            0,
            text_button("ymix-buy-on-android-close", t(Str::CdClose), false, true, cx),
            true,
            |_, window, cx| window.close_dialog(cx),
            cx,
        );
        let column = v_flex()
            .w_full()
            .line_height(relative(NATURAL_LINE))
            .child(title_bar(t(Str::YmixShopSupportTitle), cx))
            .child(body)
            .child(button_bar(close, cx));
        self.focus.container(column, 0..1, cx)
    }
}
