//! The persistent mini-player bar: what's playing, transport controls, seek and volume.

use std::rc::Rc;

use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::slider::Slider;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_i18n::{Str, t, tf};
use ym_image_loader::async_image::async_image_of;

use crate::a11y::{FocusList, SliderStop};
use crate::action_icon::{HIT, action_icon, auto_mirrored, sized_action_icon};
use crate::assets::MaterialIcon;
use crate::playback::{PlaybackState, QueueItem};
use crate::player_transport::PlayerTransport;
use crate::queue_nav::LoopMode;
use crate::routed_player::{PlayerView, RoutedPlayer};
use crate::spinner::Spinner;
use crate::youtube_thumbnails::art_request_sources;

/// The user asked to open (or close) Now Playing.
pub struct ToggleNowPlaying;

pub struct MiniPlayer {
    player: Entity<RoutedPlayer>,
    seek: Entity<SliderState>,
    volume: Entity<SliderState>,
    dragging_seek: bool,
    /// The volume bar is under the pointer: it shows where it is dragged, not the reported volume (the JVM
    /// `SlimSeekBar`'s `dragging`).
    dragging_volume: bool,
    /// Where a seek-bar drag points; the clock shows it while dragging (the JVM scrubMs).
    scrub_ms: Option<i64>,
    /// What the bar last drew from playback.
    shown: Option<Shown>,
    /// Arrow keys move between the bar's controls.
    focus: FocusList,
    _subscriptions: Vec<Subscription>,
}

/// What the bar shows from playback, at the resolution it shows it: the time to the second, the
/// seek bar moving with it. Each redraw of the bar redraws the shell around it, so a progress tick
/// that changes none of this draws nothing.
#[derive(PartialEq)]
struct Shown {
    item: Option<QueueItem>,
    state: PlaybackState,
    play_when_ready: bool,
    second: i64,
    duration_ms: i64,
    buffered_second: i64,
    live: bool,
    seekable: bool,
    skip_segments: Vec<(i64, i64)>,
    has_next: bool,
    loop_mode: LoopMode,
    shuffle: bool,
    sleep_second: Option<u64>,
    sleep_after_current: bool,
    volume: f32,
    tuned: bool,
}

impl Shown {
    fn of(player: PlayerView, cx: &App) -> Self {
        let effects = player.effects();
        Self {
            item: player.current().cloned(),
            state: player.state().clone(),
            play_when_ready: player.play_when_ready(),
            second: crate::ymix_live::live_shown(player.position_ms(), player.duration_ms(), cx).0 / 1000,
            duration_ms: player.duration_ms(),
            buffered_second: player.buffered_ms() / 1000,
            live: player.live(),
            seekable: player.seekable(),
            skip_segments: player.skip_segments().to_vec(),
            has_next: player.has_next(),
            loop_mode: player.loop_mode(),
            shuffle: player.shuffle(),
            sleep_second: player.sleep_remaining().map(|left| left.as_secs()),
            sleep_after_current: player.sleep_after_current(),
            volume: player.volume(),
            tuned: (effects.speed, effects.pitch) != (1.0, 1.0),
        }
    }
}

impl EventEmitter<ToggleNowPlaying> for MiniPlayer {}

impl MiniPlayer {
    pub fn new(player: Entity<RoutedPlayer>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let seek = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001));
        let initial_volume = player.read(cx).view(cx).volume();
        let volume = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.01).default_value(initial_volume));
        let subscriptions = vec![
            cx.observe_in(&player, window, |mini, player, window, cx| {
                let player = player.read(cx).view(cx);
                let shown = Shown::of(player, cx);
                if mini.shown.as_ref() == Some(&shown) {
                    return;
                }
                if !mini.dragging_seek {
                    let fraction = crate::ymix_live::live_fraction(player.position_ms(), player.duration_ms(), cx);
                    mini.seek.update(cx, |slider, cx| slider.set_value(fraction, window, cx));
                }
                if !mini.dragging_volume && mini.volume.read(cx).value().end() != shown.volume {
                    let volume = shown.volume;
                    mini.volume.update(cx, |slider, cx| slider.set_value(volume, window, cx));
                }
                mini.shown = Some(shown);
                cx.notify();
            }),
            cx.subscribe(&seek, |player, _, event: &SliderEvent, cx| match event {
                // A redraw moves the skip marks' gap with the dragged thumb.
                SliderEvent::Change(value) => {
                    player.dragging_seek = true;
                    let duration = player.player.read(cx).view(cx).duration_ms();
                    player.scrub_ms = Some(crate::ymix_live::live_seek_position(value.end(), duration, cx));
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    player.dragging_seek = false;
                    player.scrub_ms = None;
                    let duration = player.player.read(cx).view(cx).duration_ms();
                    let target = crate::ymix_live::live_seek_position(value.end(), duration, cx);
                    PlayerTransport::of(&player.player).seek_to(target, cx);
                }
            }),
            cx.subscribe_in(&volume, window, |mini, bar, event: &SliderEvent, window, cx| {
                let level = match event {
                    SliderEvent::Change(value) => {
                        mini.dragging_volume = true;
                        value.end()
                    }
                    SliderEvent::Release(value) => {
                        mini.dragging_volume = false;
                        value.end()
                    }
                };
                mini.player.update(cx, |player, cx| player.set_volume(level, cx));
                let reported = mini.player.read(cx).view(cx).volume();
                if !mini.dragging_volume && bar.read(cx).value().end() != reported {
                    bar.update(cx, |slider, cx| slider.set_value(reported, window, cx));
                }
            }),
        ];
        let mut subscriptions = subscriptions;
        subscriptions.push(crate::ymix_live::observe_lock(cx));
        subscriptions.extend(crate::remote_play_mode::observe(cx));
        Self {
            player,
            seek,
            volume,
            dragging_seek: false,
            dragging_volume: false,
            scrub_ms: None,
            shown: None,
            focus: FocusList::new(None),
            _subscriptions: subscriptions,
        }
    }
}

const STOP_INFO: usize = 0;
const STOP_SHUFFLE: usize = 1;
const STOP_PREVIOUS: usize = 2;
const STOP_PLAY: usize = 3;
const STOP_NEXT: usize = 4;
const STOP_REPEAT: usize = 5;
const STOP_EQUALIZER: usize = 6;
const STOP_SPEED: usize = 7;
const STOP_SLEEP: usize = 8;
const STOP_SEEK: usize = 9;
const STOP_VOLUME: usize = 10;
const STOP_LIVE: usize = 11;
/// One arrow press on the bar's seek slider and volume (the JVM `SEEK_KEY_STEP_MS`).
const SEEK_STEP_MS: i64 = 5_000;
const VOLUME_STEP: f32 = 0.05;

impl MiniPlayer {
    fn sleep_button(&self, remaining: Option<std::time::Duration>, after_current: bool, cx: &mut Context<Self>) -> Div {
        let tooltip = match remaining {
            Some(left) => tf(Str::SleepPausingIn, &[&clock(left.as_millis() as i64)]),
            None if after_current => t(Str::SleepPausingAfterTrack).to_owned(),
            None => t(Str::CdSleepTimer).to_owned(),
        };
        let armed = remaining.is_some() || after_current;
        self.focus.button(
            STOP_SLEEP,
            action_icon("sleep-timer", MaterialIcon::SleepTimer, t(Str::CdSleepTimer))
                .toggled(armed)
                .when(armed, |button| button.text_color(cx.theme().primary))
                .tooltip(tooltip)
                .on_click(cx.listener(|player, _, window, cx| {
                    crate::sleep_timer::SleepTimerDialog::open(player.player.clone(), window, cx)
                })),
            cx,
        )
    }
}

pub fn clock(ms: i64) -> String {
    let seconds = ms.max(0) / 1000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// A duration as the JVM app shows it: `--:--` until it is known.
pub fn duration_clock(ms: i64) -> String {
    if ms > 0 { clock(ms) } else { "--:--".to_owned() }
}

/// Within this of the live head a live stream counts as at it (the JVM app's `LIVE_HEAD_MS`).
const LIVE_HEAD_MS: i64 = 2_000;

/// The play-head captions as the JVM app's `Progress` words them: a live stream shows how far
/// behind the head it is (nothing at the head) and LIVE in place of the duration.
pub struct PlayClock {
    pub live: bool,
    pub at_live_head: bool,
    pub elapsed: Option<String>,
    pub total: String,
    /// The seek bar's spoken value.
    pub spoken: String,
}

impl PlayClock {
    pub fn new(position: i64, duration: i64, live: bool) -> Self {
        let at_live_head = live && duration.max(0) - position <= LIVE_HEAD_MS;
        let behind = clock((duration - position).max(0));
        let elapsed = if at_live_head {
            None
        } else if live {
            Some(format!("-{behind}"))
        } else if duration > 0 || position > 0 {
            Some(clock(position))
        } else {
            None
        };
        let total = if live { t(Str::BadgeLive).to_owned() } else { duration_clock(duration) };
        let spoken = if at_live_head {
            t(Str::BadgeLive).to_owned()
        } else if live {
            tf(Str::A11yBehindLive, &[&behind])
        } else {
            format!("{} / {}", clock(position), duration_clock(duration))
        };
        Self { live, at_live_head, elapsed, total, spoken }
    }

    /// The duration caption's color: the accent on LIVE at the head.
    pub fn total_color(&self, accent: Hsla, otherwise: Hsla) -> Hsla {
        if self.at_live_head { accent } else { otherwise }
    }

    /// LIVE as a button jumping to the head, when the stream can seek there; None otherwise.
    pub fn live_button(&self, id: &'static str, seekable: bool, player: &Entity<RoutedPlayer>) -> Option<Button> {
        if !self.live || !seekable {
            return None;
        }
        let player = player.clone();
        Some(Button::new(id).ghost().label(self.total.clone()).on_click(move |_, _, cx| {
            player.update(cx, |player, cx| {
                let head = player.view(cx).duration_ms().max(0);
                player.seek(head, cx)
            })
        }))
    }
}

/// The JVM `lockedAlpha`: a toggle's accent dimmed while live mode locks it; a disabled button keeps
/// the color its caller sets.
pub(crate) fn locked_alpha(color: Hsla, locked: bool) -> Hsla {
    if locked { color.opacity(0.38) } else { color }
}

/// The ymix tag in a seek bar's duration slot on the live song (the JVM `DurationLabel` while `liveTagShown`): out of
/// sync it is grey and a click syncs, highlighted in `hover`. It takes the same room either way, so the seek bar keeps
/// its length.
pub(crate) fn live_duration_tag(size: f32, hover: Hsla, (focus, stop): (&FocusList, usize), cx: &App) -> Div {
    let tag = crate::ymix_brand::live_tag(size, cx);
    let slot = div().flex_shrink_0().pl_2();
    let Some(live) = crate::ymix_live::live_sync(cx) else { return slot.child(tag) };
    let region = div().id("live-duration-tag").role(Role::Button).aria_label(t(Str::YmixSyncWithEveryone));
    slot.child(
        focus
            .item(stop, region, cx)
            .mx(px(-8.))
            .my(px(-4.))
            .px_2()
            .py_1()
            .rounded_full()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                live.sync(cx);
            })
            .child(tag),
    )
}

/// The track info takes this share of the bar once that beats `BAR_INFO_MIN`.
const BAR_INFO_SHARE: f32 = 0.3;
const BAR_INFO_MIN: f32 = 300.;
const BAR_SEEK_MAX: f32 = 560.;
const BAR_VOLUME_WIDTH: f32 = 120.;
/// Below this the side controls drop out; Now Playing still has them.
const BAR_SIDE_MIN: f32 = 900.;
/// The sleep timer joins the side controls from this width.
const BAR_SLEEP_MIN: f32 = 1100.;
const BAR_PLAY: f32 = 36.;
const BAR_SMALL_ICON: f32 = 20.;
const BAR_SMALL_HIT: f32 = 36.;

impl MiniPlayer {
    fn now_playing_label(item: &QueueItem) -> String {
        [Some(t(Str::A11yNowPlaying).to_owned()), Some(item.title.clone()), item.artist.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The followed station's title, else the artist, or the failure in its place.
    fn subtitle(item: &QueueItem, state: &PlaybackState, cx: &App) -> Option<(String, Hsla)> {
        let theme = cx.theme();
        if let Some(station) = crate::ymix_live::live_station(cx) {
            return Some((station.title, theme.muted_foreground));
        }
        match state {
            PlaybackState::Error(failure) => Some((failure.text(), theme.danger)),
            _ => item.artist.clone().map(|artist| (artist, theme.muted_foreground)),
        }
    }

    fn cover(item: &QueueItem, corner_radius: f32, cx: &App) -> Div {
        let art = item.display_thumbnail_url().map(|url| {
            async_image_of(Some(art_request_sources(&url)))
                .size_full()
                .rounded(px(corner_radius))
                .object_fit(ObjectFit::Cover)
        });
        div().overflow_hidden().rounded(px(corner_radius)).bg(cx.theme().secondary).flex_shrink_0().children(art)
    }

    fn play_label(playing: bool) -> &'static str {
        t(if playing { Str::CdPause } else { Str::CdPlay })
    }

    /// The bar's filled play circle.
    fn play_circle(&self, playing: bool, loading: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let circle = div().id("play-pause").role(Role::Button).aria_label(Self::play_label(playing));
        self.focus
            .item(STOP_PLAY, circle, cx)
            .size(px(BAR_PLAY))
            .flex_shrink_0()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(theme.foreground)
            .text_color(theme.background)
            .child(if loading {
                Spinner::new().small().into_any_element()
            } else {
                Icon::new(if playing { MaterialIcon::Pause } else { MaterialIcon::PlayArrow })
                    .size(px(BAR_SMALL_ICON))
                    .into_any_element()
            })
            .on_click(cx.listener(|player, _, _, cx| {
                cx.stop_propagation();
                player.player.update(cx, |player, cx| player.toggle(cx));
            }))
    }

    /// Rail windows: a full-width bar under the rail and the content. What is playing on the left
    /// (opens Now Playing), transport over the seek bar in the middle, sound · speed · sleep · volume
    /// on the right; a click on the bar's background opens Now Playing too.
    fn render_bar(&mut self, item: QueueItem, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let player = self.player.read(cx).view(cx);
        let theme = cx.theme().clone();
        let state = player.state().clone();
        let duration = player.duration_ms();
        let (shown_position, shown_duration) =
            crate::ymix_live::live_shown(self.scrub_ms.unwrap_or(player.position_ms()), duration, cx);
        let play_clock = PlayClock::new(shown_position, shown_duration, player.live());
        let live_locked = crate::ymix_live::live_locked(cx);
        let following = crate::ymix_live::live_following(cx);
        let play_clock_fraction = shown_position as f32 / shown_duration.max(1) as f32;
        let seekable = player.seekable();
        let buffered = crate::ymix_live::live_fraction(player.buffered_ms(), duration, cx);
        let (loop_mode, shuffle) = (player.loop_mode(), player.shuffle());
        let sleep_remaining = player.sleep_remaining();
        let sleep_after_current = player.sleep_after_current();
        let volume = player.volume();
        let effects = player.effects();
        let tuned = (effects.speed, effects.pitch) != (1.0, 1.0);
        let (playing, loading) = (player.is_playing(), player.is_buffering_or_loading());
        let subtitle = Self::subtitle(&item, &state, cx);
        let playing_on = crate::remote_play_ui::playing_on(cx);
        let side = width >= BAR_SIDE_MIN;
        // Neither the equalizer nor the sleep timer reaches another device.
        let sleep = width >= BAR_SLEEP_MIN && playing_on.is_none();
        let info_width = (width * BAR_INFO_SHARE).max(BAR_INFO_MIN);
        let repeat_label = t(match loop_mode {
            LoopMode::None => Str::CdRepeatOff,
            LoopMode::All => Str::CdRepeatAll,
            LoopMode::One => Str::CdRepeatOne,
        });
        let info = h_flex().id("now-playing-toggle").role(Role::Button).aria_label(Self::now_playing_label(&item));
        let info = self
            .focus
            .item(STOP_INFO, info, cx)
            .w(px(info_width))
            .flex_shrink_0()
            .gap_2()
            .min_w_0()
            .rounded(px(4.))
            .cursor_pointer()
            .on_click(cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(ToggleNowPlaying);
            }))
            .child(Self::cover(&item, 4., cx).size(px(48.)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().font_semibold().truncate().child(item.title.clone()))
                    .child(match &playing_on {
                        Some(playing_on) => crate::remote_play_ui::playing_on_line(playing_on, 12., cx),
                        None => {
                            // On the live song the seek bar's end carries the ymix tag.
                            let tag = !crate::ymix_live::live_tag_shown(Some(&item), cx);
                            let (line, color) =
                                subtitle.map_or((None, theme.muted_foreground), |(line, color)| (Some(line), color));
                            crate::ymix_view::player_artist_line(line, 12., color, tag, cx)
                        }
                    }),
            );
        let transport = v_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .layout_direction(LayoutDirection::Ltr)
                    .child(
                        self.focus.button(
                            STOP_SHUFFLE,
                            sized_action_icon(
                                "shuffle",
                                MaterialIcon::Shuffle,
                                t(Str::CdShuffle),
                                BAR_SMALL_ICON,
                                BAR_SMALL_HIT,
                            )
                            .toggled(shuffle)
                            .when(shuffle, |button| button.text_color(locked_alpha(cx.theme().primary, following)))
                            .disabled(following)
                            .on_click(cx.listener(move |player, _, _, cx| {
                                player.player.update(cx, |player, cx| player.set_shuffle(!shuffle, cx))
                            })),
                            cx,
                        ),
                    )
                    .child(
                        self.focus.button(
                            STOP_PREVIOUS,
                            action_icon("previous", MaterialIcon::SkipPrevious, t(Str::CdPrevious))
                                .disabled(live_locked)
                                .on_click(
                                    cx.listener(|player, _, _, cx| PlayerTransport::of(&player.player).skip_prev(cx)),
                                ),
                            cx,
                        ),
                    )
                    .child(self.play_circle(playing, loading, cx))
                    .child(self.focus.button(
                        STOP_NEXT,
                        action_icon("next", MaterialIcon::SkipNext, t(Str::CdNext)).disabled(live_locked).on_click(
                            cx.listener(|player, _, _, cx| PlayerTransport::of(&player.player).skip_next(cx)),
                        ),
                        cx,
                    ))
                    .child(
                        self.focus.button(
                            STOP_REPEAT,
                            sized_action_icon(
                                "repeat",
                                if loop_mode == LoopMode::One { MaterialIcon::RepeatOne } else { MaterialIcon::Repeat },
                                repeat_label,
                                BAR_SMALL_ICON,
                                BAR_SMALL_HIT,
                            )
                            .toggled(loop_mode != LoopMode::None)
                            .when(loop_mode != LoopMode::None, |button| {
                                button.text_color(locked_alpha(cx.theme().primary, following))
                            })
                            .disabled(following)
                            .on_click(cx.listener(move |player, _, _, cx| {
                                player.player.update(cx, |player, cx| player.set_loop_mode(loop_mode.cycled(), cx))
                            })),
                            cx,
                        ),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .max_w(px(BAR_SEEK_MAX))
                    .layout_direction(LayoutDirection::Ltr)
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(theme.muted_foreground)
                            .child(play_clock.elapsed.clone().unwrap_or_default()),
                    )
                    .child({
                        let player = self.player.clone();
                        let stop = SliderStop {
                            value_text: Some(play_clock.spoken.clone().into()),
                            on_step: Some(Rc::new(move |delta, _, cx| {
                                PlayerTransport::of(&player).seek_by(delta as i64 * SEEK_STEP_MS, cx)
                            })),
                            ..SliderStop::new("bar-seek", t(Str::A11yPlaybackPosition))
                        };
                        let slider = if live_locked {
                            crate::ymix_view::live_progress(play_clock_fraction, theme.border, cx)
                        } else {
                            div()
                                .relative()
                                .child(crate::playback::buffered_band(buffered, theme.primary))
                                .child(
                                    Slider::new(&self.seek)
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
                        };
                        self.focus.slider(STOP_SEEK, &self.seek, stop, slider, cx).flex_1()
                    })
                    .child({
                        let color = play_clock.total_color(theme.primary, theme.muted_foreground);
                        match play_clock.live_button("bar-live", seekable, &self.player) {
                            _ if crate::ymix_live::live_tag_shown(Some(&item), cx) => live_duration_tag(
                                12.,
                                theme.primary.opacity(crate::settings_view::HOVER_ALPHA),
                                (&self.focus, STOP_LIVE),
                                cx,
                            )
                            .into_any_element(),
                            Some(button) => self
                                .focus
                                .button(
                                    STOP_LIVE,
                                    button
                                        .h_auto()
                                        .mx(px(-8.))
                                        .my(px(-4.))
                                        .px_2()
                                        .py_1()
                                        .rounded_full()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(color),
                                    cx,
                                )
                                .into_any_element(),
                            None => div()
                                .text_xs()
                                .font_semibold()
                                .text_color(color)
                                .child(play_clock.total.clone())
                                .into_any_element(),
                        }
                    }),
            );
        let side_controls = side.then(|| {
            h_flex()
                .flex_shrink_0()
                .items_center()
                .when(playing_on.is_none(), |row| {
                    row.child(
                        self.focus.button(
                            STOP_EQUALIZER,
                            sized_action_icon("equalizer", MaterialIcon::Tune, t(Str::SoundEq), BAR_SMALL_ICON, HIT)
                                .on_click(cx.listener(|player, _, window, cx| {
                                    crate::equalizer::EqualizerDialog::open(player.player.clone(), window, cx)
                                })),
                            cx,
                        ),
                    )
                })
                .when(!following, |row| {
                    row.child(
                        self.focus.button(
                            STOP_SPEED,
                            sized_action_icon(
                                "speed-pitch",
                                MaterialIcon::SpeedOutlined,
                                t(Str::MenuSpeedPitch),
                                BAR_SMALL_ICON,
                                HIT,
                            )
                            .toggled(tuned)
                            .when(tuned, |button| button.text_color(cx.theme().primary))
                            .on_click(cx.listener(|player, _, window, cx| {
                                crate::speed_pitch::SpeedPitchDialog::open(player.player.clone(), window, cx)
                            })),
                            cx,
                        ),
                    )
                })
                .when(sleep, |row| row.child(self.sleep_button(sleep_remaining, sleep_after_current, cx)))
                .child(
                    div().px_1().child(
                        auto_mirrored(if volume <= 0. {
                            MaterialIcon::VolumeOff
                        } else if volume < 0.5 {
                            MaterialIcon::VolumeDown
                        } else {
                            MaterialIcon::VolumeUp
                        })
                        .size(px(BAR_SMALL_ICON))
                        .text_color(theme.muted_foreground),
                    ),
                )
                .child({
                    let label = tf(Str::SoundVolume, &[&((volume * 100.0) as i32)]);
                    let (player, bar) = (self.player.clone(), self.volume.clone());
                    // Keys set the volume themselves: a stepped slider sends no release to end a drag.
                    let stop = SliderStop {
                        step: Some(VOLUME_STEP),
                        on_step: Some(Rc::new(move |delta, _, cx| {
                            let level = (bar.read(cx).value().end() + delta * VOLUME_STEP).clamp(0., 1.);
                            player.update(cx, |player, cx| player.set_volume(level, cx));
                        })),
                        ..SliderStop::new("bar-volume", label.clone())
                    };
                    let slider = Slider::new(&self.volume).accessibility_label(label);
                    self.focus.slider(STOP_VOLUME, &self.volume, stop, slider, cx).w(px(BAR_VOLUME_WIDTH))
                })
        });
        h_flex()
            .id("player-bar")
            .w_full()
            .gap_4()
            .px_4()
            .py_2()
            .items_center()
            .border_t_1()
            .border_color(theme.border)
            .bg(crate::shell::chrome_tone(cx))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ToggleNowPlaying)))
            .child(info)
            .child(transport)
            .children(side_controls)
            .into_any_element()
    }

    /// Drawer windows: the phone mini player. The 16:9 cover, then a thin progress line over the
    /// title with play/pause and next; a click anywhere else opens Now Playing.
    fn render_phone(&mut self, item: QueueItem, cx: &mut Context<Self>) -> AnyElement {
        let player = self.player.read(cx).view(cx);
        let theme = cx.theme().clone();
        let state = player.state().clone();
        let (position, duration) = crate::ymix_live::live_shown(player.position_ms(), player.duration_ms(), cx);
        let fraction = if duration > 0 { (position as f32 / duration as f32).clamp(0., 1.) } else { 0. };
        let (playing, loading) = (player.is_playing(), player.is_buffering_or_loading());
        let station = crate::ymix_live::live_station(cx);
        let playing_on = crate::remote_play_ui::playing_on(cx);
        let subtitle = match Self::subtitle(&item, &state, cx) {
            _ if let Some(playing_on) = &playing_on => crate::remote_play_ui::playing_on_line(playing_on, 12., cx),
            _ if let Some(station) = &station => {
                crate::ymix_view::player_artist_line(Some(station.title.clone()), 12., theme.muted_foreground, true, cx)
            }
            Some((line, color)) if matches!(state, PlaybackState::Error(_)) => {
                div().text_xs().text_color(color).truncate().child(line)
            }
            _ => crate::ymix_view::player_artist_line(item.artist.clone(), 12., theme.muted_foreground, false, cx),
        };
        let progress_color = theme.primary;
        let toggle = h_flex().id("now-playing-toggle").role(Role::Button).aria_label(Self::now_playing_label(&item));
        self.focus
            .item(STOP_INFO, toggle, cx)
            .w_full()
            .h(px(56.))
            .border_t_1()
            .border_color(theme.border)
            .cursor_pointer()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(ToggleNowPlaying)))
            .child(
                Self::cover(&item, 0., cx)
                    .relative()
                    .h_full()
                    .aspect_ratio(16. / 9.)
                    .when(crate::ymix_live::live_following(cx) && station.is_none(), |cover| {
                        cover.child(div().absolute().top_1().left_1().child(crate::ymix_brand::thumb_tag()))
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .bg(crate::shell::chrome_tone(cx))
                    .child(
                        div()
                            .w_full()
                            .h(px(4.))
                            .bg(theme.border)
                            .child(div().h_full().w(relative(fraction)).bg(progress_color)),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .pl_3()
                            .pr_2()
                            .items_center()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_sm().font_semibold().truncate().child(item.title.clone()))
                                    .child(subtitle),
                            )
                            .child(if loading {
                                div()
                                    .size(px(HIT))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Spinner::new())
                                    .into_any_element()
                            } else {
                                self.focus
                                    .button(
                                        STOP_PLAY,
                                        action_icon(
                                            "play-pause",
                                            if playing { MaterialIcon::Pause } else { MaterialIcon::PlayArrow },
                                            Self::play_label(playing),
                                        )
                                        .on_click(cx.listener(
                                            |player, _, _, cx| player.player.update(cx, |player, cx| player.toggle(cx)),
                                        )),
                                        cx,
                                    )
                                    .into_any_element()
                            })
                            .child(
                                self.focus.button(
                                    STOP_NEXT,
                                    action_icon("next", MaterialIcon::SkipNext, t(Str::CdNext))
                                        .disabled(crate::ymix_live::live_locked(cx))
                                        .on_click(cx.listener(|player, _, _, cx| {
                                            PlayerTransport::of(&player.player).skip_next(cx)
                                        })),
                                    cx,
                                ),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl Render for MiniPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(item) = self.player.read(cx).view(cx).current().cloned() else { return div().into_any_element() };
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        if width >= 750. && height >= 480. { self.render_bar(item, width, cx) } else { self.render_phone(item, cx) }
    }
}
