//! The station screens' own parts (ST-*.dc.html; the JVM `YmixStationParts`): their sizes, badges, lines,
//! pictures and numbers, and how the station lists lay out.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Icon, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_i18n::{Str, t, tf};
use ym_image_loader::async_image::async_image_of;
use ym_ymix::{YmixPlay, YmixStation, YmixTrack};

use crate::a11y::announced;
use crate::assets::MaterialIcon;
use crate::feed::feed_width;
use crate::lazy_rows::LazyRows;
use crate::spinner::Spinner;
use crate::ymix_brand::{CAPS_INK_MIDDLE, chip_text_with_middle};
use crate::ymix_live::ymix_thumbnail_url;
use crate::ymix_station_creator_parts::{OnPress, length_and_channel};
use crate::ymix_view::{Tones, format_count};
use crate::youtube_thumbnails::art_request_sources;

pub(crate) const CARD_CORNER: f32 = 16.;
pub(crate) const THUMB_CORNER: f32 = 12.;
pub(crate) const SMALL_THUMB_CORNER: f32 = 8.;
/// A station's own picture on phone lists: the playing video's thumbnail cropped square.
pub(crate) const PHONE_THUMB: f32 = 76.;
/// A station's picture on wide lists, 16:9.
pub(crate) const WIDE_THUMB_WIDTH: f32 = 160.;
pub(crate) const COMPACT_WIDE_THUMB_WIDTH: f32 = 136.;
/// A video row's 16:9 thumbnail in Up next.
pub(crate) const ROW_THUMB_WIDTH: f32 = 56.;
pub(crate) const WIDE_ROW_THUMB_WIDTH: f32 = 64.;
const BADGE_HEIGHT: f32 = 16.;
pub(crate) const BADGE_CORNER: f32 = 4.;
const STAT_ICON: f32 = 13.;
pub(crate) const NOTE_ICON: f32 = 12.;
pub(crate) const CHIP_HEIGHT: f32 = 32.;
pub(crate) const CHIP_ICON: f32 = 16.;
pub(crate) const SEARCH_FIELD_HEIGHT: f32 = 40.;
pub(crate) const FAB_HEIGHT: f32 = 44.;
pub(crate) const FAB_ICON: f32 = 20.;
pub(crate) const LIKE_HEIGHT: f32 = 36.;
pub(crate) const MENU_HIT: f32 = 40.;
pub(crate) const MENU_SPINNER: f32 = 18.;
pub(crate) const ACCOUNT_AVATAR: f32 = 32.;
pub(crate) const STATE_ICON: f32 = 34.;
pub(crate) const PANEL_CORNER: f32 = 18.;
/// Off the spacing scale: the boards' gap between a card's picture and its text.
pub(crate) const CARD_GAP: f32 = 12.;
/// Off the spacing scale: the boards' inset of a station card's picture from its edge.
pub(crate) const CARD_PADDING: f32 = 10.;
pub(crate) const BAR_SEARCH_MAX_WIDTH: f32 = 460.;
pub(crate) const LIVE_DOT: f32 = 8.;
/// Lists split into two columns from this width; the station screen's columns need it with the rail expanded.
const TWO_COLUMNS_FROM: f32 = 600.;
/// The station screen's window widths: the player column beside the tabs, then three columns.
const PLAYER_TABS_FROM: f32 = 890.;
/// A window wider than tall takes the player column beside the tabs from this narrower width.
const PLAYER_TABS_LANDSCAPE_FROM: f32 = 710.;
const THREE_COLUMNS_FROM: f32 = 1500.;
/// A window wider than tall and lower than this lays out as a phone in landscape: the player column needs more.
const LANDSCAPE_BELOW_HEIGHT: f32 = 600.;
/// The square radio art: the phone's card, the player column's, and from `RADIO_ART_LARGE_FROM` the large one.
pub(crate) const RADIO_ART_PHONE: f32 = 136.;
pub(crate) const RADIO_ART: f32 = 240.;
pub(crate) const RADIO_ART_LARGE: f32 = 280.;
pub(crate) const RADIO_ART_LARGE_FROM: f32 = 1400.;
pub(crate) const RADIO_CORNER: f32 = 22.;
/// The radio art's elevation (the JVM `StationMetrics.ArtShadow`).
pub(crate) const ART_SHADOW: f32 = 24.;
pub(crate) const RADIO_PROGRESS_HEIGHT: f32 = 5.;
pub(crate) const PLAYER_COLUMN_WIDTH: f32 = 440.;
pub(crate) const PLAYER_COLUMN_SHARE: f32 = 0.45;
pub(crate) const PANEL_TABS_WIDTH: f32 = 300.;
/// Landscape: the player side's share of the width (the rest is Up next | Chat), and its art's smallest size.
pub(crate) const LANDSCAPE_PLAYER_SHARE: f32 = 0.4;
pub(crate) const RADIO_ART_LANDSCAPE_MIN: f32 = 88.;
/// Landscape's player side narrower than this drops the radio card's art.
pub(crate) const LANDSCAPE_ART_FROM: f32 = 345.;
/// Landscape's player side from this height shows the player column (art over title) instead of the radio card.
pub(crate) const LANDSCAPE_COLUMN_FROM: f32 = 360.;
/// The least chat a phone shows under the radio card on opening the chat tab; with less, the card collapses.
pub(crate) const PORTRAIT_CHAT_MIN_SHOWN: f32 = 240.;
pub(crate) const CANT_PLAY_DIM: f32 = 0.85;
/// `DesignSpacing.MarginExpanded`.
pub(crate) const MARGIN_EXPANDED: f32 = 24.;
/// A video the playlist can't play: its thumbnail dimmed.
pub(crate) const UNAVAILABLE_ALPHA: f32 = 0.45;
/// A reader's scroll of Up next keeps it from following the playing row this long.
const FOLLOW_AFTER_SCROLL: Duration = Duration::from_secs(5);
/// Opening scrolls again while rows measured on the way move the playing row, at most this often.
const OPEN_PASSES: u8 = 4;

/// The boards' amber: a play that can't play here, a video blocked in some countries, the tickets warning.
pub(crate) fn cant_play_ink(cx: &App) -> Hsla {
    rgb(if cx.theme().mode.is_dark() { 0xF5C451 } else { 0x8A5A00 }).into()
}

pub(crate) fn cant_play_soft(cx: &App) -> Hsla {
    rgb(if cx.theme().mode.is_dark() { 0x3A2F12 } else { 0xFFF1CC }).into()
}

pub(crate) fn cant_play_note_ink(cx: &App) -> Hsla {
    rgb(if cx.theme().mode.is_dark() { 0xF3E3B5 } else { 0x5C3D00 }).into()
}

pub(crate) fn cant_play_on_picture() -> Hsla {
    rgb(0xF5C451).into()
}

/// A country as a two-letter badge, never a flag.
pub(crate) fn country_badge(code: &str, tones: Tones, cx: &App) -> Div {
    h_flex()
        .flex_shrink_0()
        .h(px(BADGE_HEIGHT))
        .rounded(px(BADGE_CORNER))
        .bg(tones.field_pill)
        .px_1()
        .items_center()
        .justify_center()
        .child(
            chip_text_with_middle(code.to_owned(), 10., CAPS_INK_MIDDLE, cx)
                .font_extrabold()
                .text_color(tones.ink_muted),
        )
}

/// "by Linh" with the station's country badge.
pub(crate) fn creator_line(station: &YmixStation, font_size: f32, tones: Tones, cx: &App) -> Div {
    h_flex()
        .min_w_0()
        .gap(px(6.))
        .items_center()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(font_size))
                .text_color(tones.ink_soft)
                .child(tf(Str::YmixStationBy, &[&station.creator.nickname])),
        )
        .when_some(station.country.as_deref(), |line, country| line.child(country_badge(country, tones, cx)))
}

/// A video's thumbnail, cropped to a `width` × `height` box.
pub(crate) fn video_thumb(video_id: Option<&str>, (width, height): (f32, f32), corner: f32, tones: Tones) -> Div {
    div()
        .flex_shrink_0()
        .w(px(width))
        .h(px(height))
        .rounded(px(corner))
        .overflow_hidden()
        .bg(tones.placeholder)
        .when_some(video_id, |thumb, video_id| {
            thumb.child(
                async_image_of(Some(art_request_sources(&ymix_thumbnail_url(video_id))))
                    .size_full()
                    .rounded(px(corner))
                    .object_fit(ObjectFit::Cover),
            )
        })
}

/// A 16:9 [`video_thumb`] `width` wide.
pub(crate) fn wide_video_thumb(video_id: Option<&str>, width: f32, corner: f32, tones: Tones) -> Div {
    video_thumb(video_id, (width, width * 9. / 16.), corner, tones)
}

/// A station's picture: its playing video's thumbnail, cropped to the box.
pub(crate) fn station_thumb(station: &YmixStation, side: f32, corner: f32, tones: Tones) -> Div {
    video_thumb(station.now.as_ref().map(|now| now.video_id.as_str()), (side, side), corner, tones)
}

/// "♫ Snowman · WYS": what a station plays now.
pub(crate) fn now_playing_line(play: &YmixPlay, font_size: f32, tones: Tones) -> Div {
    h_flex()
        .min_w_0()
        .gap_1()
        .items_center()
        .text_size(px(font_size))
        .child(Icon::new(MaterialIcon::MusicNoteOutlined).size(px(NOTE_ICON)).text_color(tones.accent_ink))
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(StyledText::new(now_playing_text(play)).with_highlights(now_playing_highlights(play, tones))),
        )
}

fn now_playing_text(play: &YmixPlay) -> String {
    if play.channel.is_empty() { play.title.clone() } else { format!("{} · {}", play.title, play.channel) }
}

fn now_playing_highlights(play: &YmixPlay, tones: Tones) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let title = play.title.len();
    let mut highlights = vec![(0..title, HighlightStyle { color: Some(tones.ink), ..Default::default() })];
    if !play.channel.is_empty() {
        highlights.push((
            title..now_playing_text(play).len(),
            HighlightStyle { color: Some(tones.ink_soft), ..Default::default() },
        ));
    }
    highlights
}

/// A station's numbers with the boards' icons: people listening now, people who ever listened, likes. Read as one
/// line; a `None` one is left out.
pub(crate) fn station_stats(
    id: impl Into<ElementId>,
    listening: Option<i32>,
    listened: Option<i32>,
    likes: Option<i32>,
    font_size: f32,
    tones: Tones,
) -> Stateful<Div> {
    let listening_text = listening.map(|listening| tf(Str::YmixListening, &[&format_count(listening)]));
    let listened_text = listened.map(|listened| tf(Str::YmixStationListened, &[&compact_count(listened)]));
    let likes_text = likes.map(|likes| tf(Str::YmixStationLikes, &[&compact_count(likes)]));
    let spoken = [listening_text, listened_text, likes_text].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let stat = |icon: MaterialIcon, text: String, strong: bool| {
        h_flex().gap_1().items_center().child(Icon::new(icon).size(px(STAT_ICON)).text_color(tones.ink_soft)).child(
            div()
                .whitespace_nowrap()
                .text_size(px(font_size))
                .when(strong, |text| text.font_bold())
                .text_color(if strong { tones.ink_strong } else { tones.ink_soft })
                .font_features(tabular())
                .child(text),
        )
    };
    h_flex()
        .id(id)
        .role(Role::Label)
        .aria_value(spoken)
        .gap_4()
        .items_center()
        .children(listening.map(|listening| stat(MaterialIcon::HeadphonesOutlined, format_count(listening), true)))
        .children(listened.map(|listened| stat(MaterialIcon::PeopleOutlined, compact_count(listened), false)))
        .children(likes.map(|likes| stat(MaterialIcon::FavoriteBorderOutlined, compact_count(likes), false)))
}

/// Digits of one width, as the boards' `tnum` numbers.
pub(crate) fn tabular() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// A station card's ground: the settings card fill with a hairline.
pub(crate) fn station_card_ground<E: Styled>(element: E, tones: Tones) -> E {
    element.rounded(px(CARD_CORNER)).bg(tones.settings_card).border_1().border_color(tones.divider)
}

/// A count as the station lists show it: 940, 2.1k, 48k, 312k, 1.2M (a decimal below 100 of the unit, cut, not
/// rounded up).
pub(crate) fn compact_count(count: i32) -> String {
    let scaled = |value: f64, unit: &str| {
        let text = if value < 100. {
            let tenths = (value * 10.) as i64;
            if tenths % 10 == 0 { (tenths / 10).to_string() } else { format!("{}.{}", tenths / 10, tenths % 10) }
        } else {
            (value as i64).to_string()
        };
        text + unit
    };
    match count {
        ..1_000 => count.to_string(),
        1_000..1_000_000 => scaled(f64::from(count) / 1_000., "k"),
        _ => scaled(f64::from(count) / 1_000_000., "M"),
    }
}

/// How the station list lays out: a phone's one column, or a tablet's two (ST-list-tablet-*.dc.html).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StationListLayout {
    Phone,
    TabletPortrait,
    TabletLandscape,
}

/// How the station screen lays out (F-*.dc.html; the JVM `StationLayout`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StationLayout {
    Portrait,
    Landscape,
    PlayerTabs,
    ThreeColumns,
}

/// The station screen's layout for a screen measured `width` wide (0 until it is), by the window's size; the column
/// layouts only with `TWO_COLUMNS_FROM` of the screen left with the rail expanded (the JVM `stationLayout`).
pub(crate) fn station_layout(width: f32, window: &Window) -> StationLayout {
    let viewport = window.viewport_size();
    let (window_width, window_height) = (f32::from(viewport.width), f32::from(viewport.height));
    let width = if width > 0. { width } else { window_width };
    let columns = rail_stable_width(width, window) >= TWO_COLUMNS_FROM;
    if window_width > window_height && window_height < LANDSCAPE_BELOW_HEIGHT {
        StationLayout::Landscape
    } else if !columns {
        StationLayout::Portrait
    } else if window_width >= THREE_COLUMNS_FROM {
        StationLayout::ThreeColumns
    } else if window_width >= PLAYER_TABS_FROM
        || (window_width > window_height && window_width >= PLAYER_TABS_LANDSCAPE_FROM)
    {
        StationLayout::PlayerTabs
    } else {
        StationLayout::Portrait
    }
}

/// A screen's measured `width` as if the rail were expanded, so toggling the rail never changes its layout (the JVM
/// `railStableWidth`).
pub(crate) fn rail_stable_width(width: f32, window: &Window) -> f32 {
    width.min(feed_width(window))
}

/// The station list's layout for a screen `width` × `height`.
pub(crate) fn station_list_layout(width: f32, height: f32) -> StationListLayout {
    if width < TWO_COLUMNS_FROM {
        StationListLayout::Phone
    } else if width > height {
        StationListLayout::TabletLandscape
    } else {
        StationListLayout::TabletPortrait
    }
}

pub(crate) fn list_spinner(tones: Tones) -> Div {
    div().text_color(tones.accent).child(Spinner::new().large())
}

/// A list's whole page saying why it is empty, with `retry` (a [`retry_text_button`]) when given.
pub(crate) fn list_message(id: impl Into<ElementId>, text: String, retry: Option<Div>, tones: Tones) -> Div {
    v_flex()
        .size_full()
        .p_6()
        .gap_1()
        .items_center()
        .justify_center()
        .child(announced(id, text).text_center().text_size(px(14.)).text_color(tones.ink_muted))
        .children(retry)
}

/// The text button saying Retry.
pub(crate) fn retry_text_button(id: impl Into<ElementId>, tones: Tones) -> Button {
    Button::new(id).ghost().rounded_full().px_3().text_size(px(14.)).text_color(tones.accent_ink).label(t(Str::Retry))
}

/// What Up next's rows mark (the JVM `StationUi`'s `playingVideoId`, `liveVideoId`, `nextVideoId` and `cantPlay`):
/// the song the player is on when it plays the station, the one on for everyone and the one after it, and that the
/// player can't play the live one here.
#[derive(Clone, Copy)]
pub(crate) struct UpNextMarks<'a> {
    pub(crate) playing: Option<&'a str>,
    pub(crate) live: Option<&'a str>,
    pub(crate) next: Option<&'a str>,
    pub(crate) cant_play: bool,
}

/// One row of Up next (the JVM `UpNextItem`) before it is drawn: `track`, `below` its lines, and at its end
/// `trailing` unless it is the live song; `unavailable` dims its thumbnail, `on_pick` none takes no click.
pub(crate) struct UpNextRow<'a> {
    pub(crate) track: &'a YmixTrack,
    pub(crate) unavailable: bool,
    pub(crate) below: Option<Div>,
    pub(crate) trailing: Option<AnyElement>,
    pub(crate) on_pick: Option<OnPress>,
}

impl<'a> UpNextRow<'a> {
    /// A listener's row: nothing after its lines.
    pub(crate) fn new(track: &'a YmixTrack, on_pick: OnPress) -> Self {
        Self { track, unavailable: false, below: None, trailing: None, on_pick: Some(on_pick) }
    }
}

/// A track of the station's playlist, looking as a row of the player's queue does: its length before its channel,
/// the song the player is on in accent. The one on for everyone is amber when it can't play here, and takes no
/// click.
pub(crate) fn up_next_item(
    id: impl Into<ElementId>,
    row: UpNextRow,
    marks: UpNextMarks,
    thumb_width: f32,
    tones: Tones,
    cx: &App,
) -> Stateful<Div> {
    let track = row.track;
    let subtitle = length_and_channel(&track.channel, Some(track.duration_ms));
    let current = marks.playing == Some(track.video_id.as_str());
    let live = marks.live == Some(track.video_id.as_str());
    let cant_play = live && marks.cant_play;
    let ground = if cant_play { Some(cant_play_soft(cx)) } else { current.then(|| tones.accent.opacity(0.1)) };
    let line = if cant_play {
        Some(div().font_bold().text_color(cant_play_ink(cx)).child(t(Str::YmixCantPlayHere)))
    } else {
        (!subtitle.is_empty()).then(|| div().text_color(tones.ink_soft).child(subtitle.clone()))
    };
    let spoken = [
        current.then(|| t(Str::A11yNowPlaying).to_owned()),
        Some(track.title.clone()),
        Some(if cant_play { t(Str::YmixCantPlayHere).to_owned() } else { subtitle }),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(", ");
    h_flex()
        .id(id)
        .role(Role::ListItem)
        .aria_label(spoken)
        .w_full()
        .px_4()
        .py(px(6.))
        .gap(px(CARD_GAP))
        .items_center()
        .when_some(ground, |item, ground| item.bg(ground))
        .when_some(row.on_pick.filter(|_| !cant_play), |item, on_pick| {
            let hover = cx.theme().primary.opacity(crate::settings_view::HOVER_ALPHA);
            let hover = ground.map_or(hover, |ground| ground.blend(hover));
            item.aria_description(t(Str::CdPlay))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(move |_, window, cx| on_pick(window, cx))
        })
        .child(
            div()
                .flex_shrink_0()
                .when(row.unavailable, |thumb| thumb.opacity(UNAVAILABLE_ALPHA))
                .child(wide_video_thumb(Some(&track.video_id), thumb_width, SMALL_THUMB_CORNER, tones)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(px(15.))
                        .font_semibold()
                        .text_color(if current { tones.accent } else { tones.ink_strong })
                        .child(track.title.clone()),
                )
                .children(line.map(|line| line.min_w_0().truncate().text_size(px(13.))))
                .children(row.below),
        )
        .when(!live, |item| item.children(row.trailing))
}

/// Up next's scroll position (the JVM `UpNextListState` and `FollowPlayingRow`): it opens with the playing row one
/// row from the top, then keeps that row in view as the song changes, unless the reader scrolled within
/// `FOLLOW_AFTER_SCROLL`. A station's list turns over under a song that plays on, so it follows the song, not the
/// row's index.
#[derive(Clone, Default)]
pub(crate) struct PlayingRowFollow(Rc<FollowState>);

#[derive(Default)]
struct FollowState {
    opened: Cell<bool>,
    open_passes: Cell<u8>,
    scheduled: Cell<bool>,
    /// The playing row and its song as the song last changed.
    playing: Cell<Option<usize>>,
    song: RefCell<Option<String>>,
    /// The scroll offset as the list last left it, and when the reader last moved it.
    offset: Cell<Option<Point<Pixels>>>,
    scrolled_at: Cell<Option<Instant>>,
}

impl PlayingRowFollow {
    /// Goes in `rows`' scroll container after them, `playing` the row playing `song`: once they are laid out it
    /// scrolls on the next frame, as a scrollbar does, and notifies the view holding the container.
    pub(crate) fn tracker(
        &self,
        rows: &LazyRows,
        scroll: &ScrollHandle,
        playing: Option<usize>,
        song: Option<&str>,
    ) -> impl IntoElement {
        let (state, rows, scroll) = (self.0.clone(), rows.clone(), scroll.clone());
        let song = song.map(str::to_owned);
        canvas(
            move |_, window, _| {
                if state.scheduled.get() {
                    return;
                }
                let offset = scroll.offset();
                if state.offset.get().is_some_and(|seen| seen != offset) {
                    state.scrolled_at.set(Some(Instant::now()));
                }
                state.offset.set(Some(offset));
                let song_changed = *state.song.borrow() != song;
                let before = state.playing.get();
                if song_changed {
                    state.song.replace(song.clone());
                    state.playing.set(playing);
                }
                let (Some(playing), Some(visible)) = (playing, rows.visible_rows(window)) else { return };
                let opening = !state.opened.get();
                let target = if opening {
                    Some(playing.saturating_sub(1))
                } else {
                    let scrolled = state.scrolled_at.get().is_some_and(|at| at.elapsed() < FOLLOW_AFTER_SCROLL);
                    let (first, last) = (visible.start, visible.end.saturating_sub(1));
                    let off = playing >= last || playing < first || playing >= (first + last) / 2 + 3;
                    let moved = song_changed && before.is_some();
                    (moved && !scrolled && !visible.is_empty() && off)
                        .then(|| playing.saturating_sub((last - first) / 2))
                };
                let Some(target) = target else { return };
                state.scheduled.set(true);
                let view = window.current_view();
                let (state, rows, scroll) = (state.clone(), rows.clone(), scroll.clone());
                window.on_next_frame(move |window, cx| {
                    state.scheduled.set(false);
                    let before = scroll.offset();
                    rows.scroll_to_row(target, window);
                    state.offset.set(Some(scroll.offset()));
                    if opening {
                        let passes = state.open_passes.get() + 1;
                        state.open_passes.set(passes);
                        state.opened.set(scroll.offset() == before || passes >= OPEN_PASSES);
                    }
                    cx.notify(view);
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }
}
