//! "Play on TV" on screen (the JVM `RemotePlayUi`): the rail's entry, the picker, the way out, the mode's messages and
//! the played-on TV's volume.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::actions::Confirm;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_i18n::{Str, t, tf};
use ym_image_loader::async_image::async_image_of;
use ym_remote_play::{RemoteCapability, RemoteDevice, RemoteDeviceIdentity, RemoteVersionGap};

use crate::a11y::FocusList;
use crate::action_icon::{action_icon, auto_mirrored};
use crate::assets::MaterialIcon;
use crate::elevated_dialog::{
    DEFAULT_WIDTH, LEAVE_ACTIONS, LeaveAction, ROW_HORIZONTAL, button_bar, chrome, destructive_button, leave_buttons,
    leave_label, press, scroll_body, text_button, title_bar,
};
use crate::queue_source::error_text;
use crate::remote_play_mode::{RemoteDeviceList, RemotePlayMessage, RemotePlayMode, RemotePlayState, RemoteTaken};
use crate::settings_view::HOVER_ALPHA;
use crate::spinner::Spinner;
use crate::ymix_station_creator_parts::MeasuredWidth;
use crate::ymix_view::Tones;
use crate::youtube_thumbnails::art_request_sources;

pub fn update_text(gap: RemoteVersionGap, device: &str) -> String {
    match gap {
        RemoteVersionGap::PeerTooOld => tf(Str::RemotePlayUpdateDevice, &[&device]),
        RemoteVersionGap::ThisTooOld => t(Str::RemotePlayUpdateThis).to_owned(),
    }
}

/// The snackbar's line for `message`.
pub fn message_text(message: &RemotePlayMessage) -> String {
    match message {
        RemotePlayMessage::LocalFile(device) => tf(Str::RemotePlayLocalFileComputer, &[device]),
        RemotePlayMessage::Stations => t(Str::RemotePlayStations).to_owned(),
        RemotePlayMessage::Disconnected(device) => tf(Str::RemotePlayDisconnected, &[device]),
        RemotePlayMessage::Locked(device) => tf(Str::RemotePlayLocked, &[device]),
        RemotePlayMessage::Refused(device) => tf(Str::RemotePlayRefused, &[device]),
        RemotePlayMessage::Update(device, gap) => update_text(*gap, device),
        RemotePlayMessage::Taken(taken) => taken_text(taken),
    }
}

fn taken_text(taken: &RemoteTaken) -> String {
    match (&taken.playing_on, &taken.controller) {
        (Some(playing_on), _) => tf(Str::RemotePlayBusy, &[&taken.device, playing_on]),
        (None, Some(controller)) => tf(Str::RemotePlayTaken, &[&taken.device, controller]),
        (None, None) => tf(Str::RemotePlayTakenOther, &[&taken.device]),
    }
}

/// The device the app plays on while "Play on TV" is on (the JVM `PlayingOn`); `sound` when it takes pitch, the
/// equalizer and the sleep timer.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayingOn {
    pub name: String,
    pub kind: String,
    pub reconnecting: bool,
    pub sound: bool,
}

/// `None` while this computer plays for itself (the JVM `LocalPlayingOn`).
pub fn playing_on(cx: &App) -> Option<PlayingOn> {
    let mode = crate::remote_play_mode::current(cx)?.read(cx);
    let (device, reconnecting) = mode.state().playing_on()?;
    let sound = mode.played_on_has(RemoteCapability::SOUND, cx);
    Some(PlayingOn { name: device.name.clone(), kind: device.kind.clone(), reconnecting, sound })
}

/// Pitch, the equalizer and the sleep timer can be set: this computer plays, or the device played on takes them
/// (the JVM `PlayingOn?.takesSound`).
pub fn takes_sound(cx: &App) -> bool {
    playing_on(cx).is_none_or(|playing_on| playing_on.sound)
}

/// "Playing on <name>" in the artist line's place of a mini player (the JVM `PlayingOnLine`), `size` px.
pub fn playing_on_line(playing_on: &PlayingOn, size: f32, cx: &App) -> Div {
    let text = if playing_on.reconnecting {
        t(Str::RemotePlayConnecting).to_owned()
    } else {
        tf(Str::RemotePlayPlayingOn, &[&playing_on.name])
    };
    div().text_size(px(size)).font_semibold().text_color(cx.theme().primary).truncate().child(text)
}

const COVER_SCRIM: f32 = 0.62;
const COVER_SOFT_INK: u32 = 0xDADADA;
const COVER_ICON: f32 = 36.;

/// The picture's place in Now Playing while another device plays (the JVM `RemotePlayCover`): the cover, dimmed,
/// under which device it is. Where the video overlay can show its transport row takes the centre, and the labels sit
/// in the upper half (`labels_above`).
pub fn remote_play_cover(playing_on: &PlayingOn, art_url: Option<&str>, labels_above: bool, cx: &App) -> Div {
    let art = art_url.map(|url| {
        async_image_of(Some(art_request_sources(url))).absolute().inset_0().size_full().object_fit(ObjectFit::Cover)
    });
    let place = match (playing_on.reconnecting, playing_on.kind.as_str()) {
        (true, _) => Some(Str::RemotePlayConnecting),
        (_, RemoteDeviceIdentity::KIND_DESKTOP) => Some(Str::RemotePlayVideoOnDesktop),
        (_, RemoteDeviceIdentity::KIND_TV) => Some(Str::RemotePlayVideoOnTv),
        _ => None,
    };
    let labels = v_flex()
        .px(px(24.))
        .gap(px(4.))
        .items_center()
        .child(Icon::new(remote_device_icon(&playing_on.kind)).size(px(COVER_ICON)).text_color(white()))
        .child(
            div()
                .text_size(px(15.))
                .font_bold()
                .text_color(white())
                .text_center()
                .line_clamp(2)
                .child(tf(Str::RemotePlayPlayingOn, &[&playing_on.name])),
        )
        .when_some(place, |labels, place| {
            labels.child(
                div().text_size(px(12.)).text_color(rgb(COVER_SOFT_INK)).text_center().truncate().child(t(place)),
            )
        });
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(Tones::of(cx).placeholder)
        .children(art)
        .child(div().absolute().inset_0().bg(black().opacity(COVER_SCRIM)))
        .child(v_flex().absolute().inset_0().items_center().map(|layer| {
            if labels_above {
                layer.child(div().flex_1().flex().items_center().justify_center().child(labels)).child(div().flex_1())
            } else {
                layer.justify_center().child(labels)
            }
        }))
}

/// The side menu's "Play on TV": `device` names the device played on.
pub struct PlayOnTvEntry {
    pub device: Option<String>,
}

/// The entry while there is something to pick (the JVM `rememberPlayOnTvEntry`): the account has a TV this computer
/// plays on, or one is being played on. `None` otherwise.
pub fn play_on_tv_entry(cx: &App) -> Option<PlayOnTvEntry> {
    let mode = crate::remote_play_mode::current(cx)?;
    let mode = mode.read(cx);
    let listed = matches!(mode.devices(), RemoteDeviceList::Loaded(devices) if !devices.is_empty());
    if !listed && *mode.state() == RemotePlayState::Off {
        return None;
    }
    Some(PlayOnTvEntry { device: mode.state().playing_on().map(|(device, _)| device.name.clone()) })
}

/// How long the TV's volume shows after a volume key.
pub const VOLUME_SHOWN: Duration = Duration::from_secs(2);
const VOLUME_ICON: f32 = 18.;
const VOLUME_BAR: f32 = 120.;

/// The played-on TV's own volume as it reports it (the JVM `RemoteVolume`); `None` while none is played on.
pub fn remote_volume(mode: &Entity<RemotePlayMode>, cx: &App) -> Option<Div> {
    let remote = mode.read(cx).played_on()?.read(cx);
    let kind = remote.device.as_ref().map_or(RemoteDeviceIdentity::KIND_TV, |device| device.kind.as_str());
    Some(volume_pill(kind, remote.config.volume, cx))
}

/// The JVM `RemoteVolumePill`.
pub fn volume_pill(kind: &str, volume: f32, cx: &App) -> Div {
    let tones = Tones::of(cx);
    let volume = volume.clamp(0., 1.);
    h_flex()
        .bg(tones.surface_elevated)
        .rounded(px(24.))
        .px(px(16.))
        .py(px(8.))
        .gap(px(8.))
        .items_center()
        .child(Icon::new(remote_device_icon(kind)).size(px(VOLUME_ICON)).text_color(tones.accent))
        .child(
            div()
                .w(px(VOLUME_BAR))
                .h(px(4.))
                .rounded_full()
                .bg(tones.outline)
                .child(div().h_full().rounded_full().bg(tones.accent).w(px(VOLUME_BAR * volume))),
        )
        .child(
            div().text_size(px(12.)).font_semibold().text_color(tones.ink).child(format!("{}", (volume * 100.) as i32)),
        )
}

/// The picker's list refresh while it is open and signed in.
const PICKER_REFRESH: Duration = Duration::from_secs(10);
/// A connection still going after this shows the slow hint.
const SLOW_HINT_AFTER: Duration = Duration::from_secs(3);
const PICKER_SPINNER: f32 = 28.;
const ROW_SPINNER: f32 = 18.;
/// The offline help's start: the row's text column.
const PICKER_TEXT_START: f32 = 64.;
/// A text button's label sits inside its own padding: pulled back by it, it starts on the text's edge.
const TEXT_BUTTON_INSET: f32 = 12.;

/// A kind this build does not know is a device like any other, under a plain icon and no kind line.
pub fn remote_device_icon(kind: &str) -> MaterialIcon {
    match kind {
        RemoteDeviceIdentity::KIND_DESKTOP => MaterialIcon::ComputerOutlined,
        RemoteDeviceIdentity::KIND_TV => MaterialIcon::TvOutlined,
        _ => MaterialIcon::DevicesOutlined,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeviceStatus {
    Idle,
    Connecting,
    Connected,
    Failed,
    Offline,
    Update,
}

/// The device picker (the JVM `RemotePlayPicker`): the account's TVs, this computer playing on TVs only; the one
/// played on can be left from here.
pub struct RemotePlayPicker {
    mode: Entity<RemotePlayMode>,
    focus: FocusList,
    scroll: ScrollHandle,
    /// The offline devices whose help shows.
    help_shown: HashSet<i64>,
    /// The device being connected to and whether its connection has taken long.
    slow: (Option<i64>, bool),
    _slow: Option<Task<()>>,
    _refresh: Option<Task<()>>,
    _mode: Subscription,
}

impl RemotePlayPicker {
    pub fn open(mode: Entity<RemotePlayMode>, window: &mut Window, cx: &mut App) {
        mode.update(cx, |mode, cx| {
            mode.picker_open = true;
            cx.notify();
        });
        let view = cx.new(|cx| Self::new(mode.clone(), cx));
        window.open_dialog(cx, move |dialog, window, _| {
            let closed = mode.clone();
            chrome(dialog, DEFAULT_WIDTH, window)
                .on_close(move |_, _, cx| {
                    closed.update(cx, |mode, cx| {
                        mode.picker_open = false;
                        cx.notify();
                    })
                })
                .child(view.clone())
        });
    }

    /// A dialog's `on_close` runs for Escape and the backdrop only, not for `close_dialog`.
    fn close(mode: &Entity<RemotePlayMode>, window: &mut Window, cx: &mut App) {
        window.close_dialog(cx);
        mode.update(cx, |mode, cx| {
            mode.picker_open = false;
            cx.notify();
        });
    }

    fn new(mode: Entity<RemotePlayMode>, cx: &mut Context<Self>) -> Self {
        let mut picker = Self {
            _mode: cx.observe(&mode, |picker, _, cx| picker.mode_changed(cx)),
            mode,
            focus: FocusList::modal(None, cx),
            scroll: ScrollHandle::new(),
            help_shown: HashSet::new(),
            slow: (None, false),
            _slow: None,
            _refresh: None,
        };
        picker.mode_changed(cx);
        picker
    }

    fn mode_changed(&mut self, cx: &mut Context<Self>) {
        let mode = self.mode.read(cx);
        let signed_in = mode.signed_in();
        let connecting = match mode.state() {
            RemotePlayState::Connecting(device) => Some(device.id),
            _ => None,
        };
        if signed_in != self._refresh.is_some() {
            self._refresh = signed_in.then(|| {
                cx.spawn(async move |picker, cx| {
                    loop {
                        let refreshed = picker.update(cx, |picker, cx| {
                            picker.mode.update(cx, |mode, cx| mode.refresh(cx));
                        });
                        if refreshed.is_err() {
                            return;
                        }
                        cx.background_executor().timer(PICKER_REFRESH).await;
                    }
                })
            });
        }
        if connecting != self.slow.0 {
            self.slow = (connecting, false);
            self._slow = connecting.map(|_| {
                cx.spawn(async move |picker, cx| {
                    cx.background_executor().timer(SLOW_HINT_AFTER).await;
                    picker
                        .update(cx, |picker, cx| {
                            picker.slow.1 = true;
                            cx.notify();
                        })
                        .ok();
                })
            });
        }
        cx.notify();
    }

    fn sign_in(window: &mut Window, cx: &mut App) {
        let Some(ymix) = crate::ymix_services::current(cx) else { return };
        crate::ymusic_account_dialog::YmusicAccountDialog::open(ymix.accounts.clone(), None, true, window, cx);
    }

    fn note(
        text: String,
        hint: Option<&'static str>,
        action: Option<impl IntoElement>,
        tones: Tones,
    ) -> impl IntoElement {
        v_flex()
            .w_full()
            .px(px(ROW_HORIZONTAL))
            .py(px(16.))
            .gap(px(8.))
            .child(div().text_size(px(15.)).line_height(px(21.)).text_color(tones.ink).child(text))
            .when_some(hint, |note, hint| {
                note.child(div().text_size(px(13.)).line_height(px(18.)).text_color(tones.ink_secondary).child(hint))
            })
            .when_some(action, |note, action| note.child(div().ml(px(-TEXT_BUTTON_INSET)).child(action)))
    }

    #[allow(clippy::too_many_arguments)]
    fn device_row(
        &self,
        device: &RemoteDevice,
        status: DeviceStatus,
        failure_code: Option<&str>,
        gap: Option<RemoteVersionGap>,
        taken: Option<&RemoteTaken>,
        next: &mut usize,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let offline = status == DeviceStatus::Offline;
        let accent = matches!(status, DeviceStatus::Connected | DeviceStatus::Connecting);
        let icon_tint = match status {
            DeviceStatus::Connected => tones.accent,
            DeviceStatus::Offline => tones.ink_faint,
            _ => tones.ink_muted,
        };
        let line = match status {
            DeviceStatus::Connecting => Some(t(Str::RemotePlayConnecting).to_owned()),
            DeviceStatus::Connected => Some(t(Str::RemotePlayConnected).to_owned()),
            DeviceStatus::Failed => Some(match (taken, failure_code) {
                (Some(taken), _) => taken_text(taken),
                (None, Some(code)) => error_text(code),
                (None, None) => t(Str::RemotePlayCantConnect).to_owned(),
            }),
            DeviceStatus::Offline => Some(t(Str::RemotePlayOffline).to_owned()),
            DeviceStatus::Update => gap.map(|gap| update_text(gap, &device.name)),
            DeviceStatus::Idle => match device.kind.as_str() {
                RemoteDeviceIdentity::KIND_DESKTOP => Some(t(Str::RemotePlayKindDesktop).to_owned()),
                RemoteDeviceIdentity::KIND_TV => Some(t(Str::RemotePlayKindTv).to_owned()),
                _ => None,
            },
        };
        let line_ink = if accent {
            tones.accent
        } else if matches!(status, DeviceStatus::Failed | DeviceStatus::Update) {
            tones.refusal_ink
        } else if offline {
            tones.ink_faint
        } else {
            tones.ink_secondary
        };
        let spoken = std::iter::once(device.name.clone()).chain(line.clone()).collect::<Vec<_>>().join(", ");
        let help_index = offline.then(|| {
            *next += 1;
            *next - 1
        });
        let trailing = match status {
            DeviceStatus::Connecting => Some(
                div()
                    .mr(px(8.))
                    .size(px(ROW_SPINNER))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(tones.accent)
                    .child(Spinner::new().with_size(px(ROW_SPINNER)))
                    .into_any_element(),
            ),
            DeviceStatus::Offline => {
                let id = device.id;
                let button = action_icon(
                    ("remote-device-help", id as u64),
                    auto_mirrored(MaterialIcon::HelpOutlineOutlined),
                    t(Str::RemotePlayOfflineWhy),
                )
                .text_color(tones.ink_secondary)
                .on_click(cx.listener(move |picker, _, _, cx| {
                    if !picker.help_shown.remove(&id) {
                        picker.help_shown.insert(id);
                    }
                    cx.notify();
                }));
                help_index.map(|index| self.focus.button(index, button, cx).into_any_element())
            }
            _ => None,
        };
        let content = h_flex()
            .w_full()
            .pl(px(ROW_HORIZONTAL))
            .pr(px(16.))
            .py(px(8.))
            .gap(px(16.))
            .items_center()
            .child(Icon::new(remote_device_icon(&device.kind)).size(px(24.)).flex_shrink_0().text_color(icon_tint))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_semibold()
                            .text_color(if offline { tones.ink_faint } else { tones.ink })
                            .truncate()
                            .child(device.name.clone()),
                    )
                    .when_some(line, |column, line| {
                        column.child(div().text_size(px(13.)).line_height(px(18.)).text_color(line_ink).child(line))
                    }),
            )
            .children(trailing);
        let row = if matches!(status, DeviceStatus::Idle | DeviceStatus::Failed) {
            let index = *next;
            *next += 1;
            let (mode, picked) = (self.mode.clone(), device.clone());
            let connect = Rc::new(move |window: &mut Window, cx: &mut App| {
                let device = picked.clone();
                let played_on = mode.read(cx).state().playing_on().map(|(played_on, _)| played_on.clone());
                match played_on {
                    Some(played_on) if played_on.id != device.id => {
                        DisconnectDialog::open(played_on.name, Some(device), mode.clone(), window, cx)
                    }
                    _ => mode.update(cx, |mode, cx| mode.connect(device, false, cx)),
                }
            });
            let on_enter = connect.clone();
            let row = div()
                .id(("remote-device", device.id as u64))
                .role(Role::Button)
                .aria_label(spoken)
                .w_full()
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().primary.opacity(HOVER_ALPHA)))
                .child(content)
                .on_click(move |_, window, cx| connect(window, cx))
                .on_action(move |_: &Confirm, window, cx| on_enter(window, cx));
            self.focus.item(index, row, cx).into_any_element()
        } else {
            div()
                .id(("remote-device", device.id as u64))
                .role(Role::Group)
                .aria_label(spoken)
                .child(content)
                .into_any_element()
        };
        let help = (offline && self.help_shown.contains(&device.id)).then(|| {
            div()
                .w_full()
                .pl(px(PICKER_TEXT_START))
                .pr(px(ROW_HORIZONTAL))
                .pb(px(8.))
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(tones.ink_secondary)
                .child(t(Str::RemotePlayOfflineHelp))
        });
        v_flex().w_full().child(row).children(help).into_any_element()
    }
}

impl Render for RemotePlayPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let mode = self.mode.read(cx);
        let (state, listing, signed_in) = (mode.state().clone(), mode.devices().clone(), mode.signed_in());
        let failure = mode.failure().cloned();
        let on = state.playing_on().map(|(device, reconnecting)| (device.clone(), reconnecting));
        let connecting = match &state {
            RemotePlayState::Connecting(device) => Some(device.clone()),
            _ => None,
        };
        let title = match &on {
            Some((device, _)) => tf(Str::RemotePlayPlayingOn, &[&device.name]),
            None => t(Str::RemotePlayTitle).to_owned(),
        };
        let mut next = 0;
        // The device played on or asked for stays on show while a list that lacks it loads or fails.
        let current = on.as_ref().map(|(device, _)| device.clone()).or_else(|| connecting.clone());
        let body = v_flex().w_full().py(px(8.));
        let body = match &listing {
            _ if !signed_in => {
                let index = next;
                next += 1;
                let button = press(
                    &self.focus,
                    index,
                    text_button("remote-play-sign-in", t(Str::YmixSignIn), true, true, cx),
                    true,
                    |_, window, cx| Self::sign_in(window, cx),
                    cx,
                );
                body.child(Self::note(t(Str::RemotePlaySignInFirst).to_owned(), None, Some(button), tones))
            }
            RemoteDeviceList::Failed(code) if current.is_none() => {
                let index = next;
                next += 1;
                let mode = self.mode.clone();
                let button = press(
                    &self.focus,
                    index,
                    text_button("remote-play-retry", t(Str::Retry), true, true, cx),
                    true,
                    move |_, _, cx| mode.update(cx, |mode, cx| mode.refresh(cx)),
                    cx,
                );
                body.child(Self::note(error_text(code), None, Some(button), tones))
            }
            RemoteDeviceList::Loading if current.is_none() => body.child(
                h_flex()
                    .w_full()
                    .p(px(24.))
                    .justify_center()
                    .text_color(tones.accent)
                    .child(Spinner::new().with_size(px(PICKER_SPINNER))),
            ),
            _ => {
                let listed = match &listing {
                    RemoteDeviceList::Loaded(devices) => devices.clone(),
                    _ => Vec::new(),
                };
                let devices: Vec<RemoteDevice> = match current {
                    Some(current) if !listed.iter().any(|device| device.id == current.id) => {
                        std::iter::once(current).chain(listed).collect()
                    }
                    _ => listed,
                };
                let mut body = body;
                if devices.is_empty() {
                    body = body.child(Self::note(
                        t(Str::RemotePlayEmptyTv).to_owned(),
                        Some(t(Str::RemotePlayEmptyTvHint)),
                        None::<Div>,
                        tones,
                    ));
                }
                for device in &devices {
                    let failed = failure.as_ref().filter(|failure| failure.device_id == device.id);
                    let gap = device.version_gap().or_else(|| failed.and_then(|failed| failed.gap));
                    let status = match &on {
                        Some((played, reconnecting)) if played.id == device.id => {
                            if *reconnecting {
                                DeviceStatus::Connecting
                            } else {
                                DeviceStatus::Connected
                            }
                        }
                        _ if connecting.as_ref().is_some_and(|connecting| connecting.id == device.id) => {
                            DeviceStatus::Connecting
                        }
                        _ if !device.online => DeviceStatus::Offline,
                        _ if gap.is_some() => DeviceStatus::Update,
                        _ if failed.is_some() => DeviceStatus::Failed,
                        _ => DeviceStatus::Idle,
                    };
                    let code = failed.and_then(|failed| failed.code.as_deref());
                    let taken = failed.and_then(|failed| failed.taken.as_ref());
                    body = body.child(self.device_row(device, status, code, gap, taken, &mut next, tones, cx));
                }
                body.when(self.slow.1, |body| {
                    body.child(
                        div()
                            .w_full()
                            .px(px(ROW_HORIZONTAL))
                            .py(px(8.))
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .text_color(tones.ink_secondary)
                            .child(t(Str::RemotePlaySlowHint)),
                    )
                })
            }
        };
        let disconnect = on.as_ref().map(|(device, _)| {
            let index = next;
            next += 1;
            let (mode, name) = (self.mode.clone(), device.name.clone());
            press(
                &self.focus,
                index,
                destructive_button("remote-play-disconnect", t(Str::RemotePlayDisconnect), true, cx),
                true,
                move |_, window, cx| DisconnectDialog::open(name.clone(), None, mode.clone(), window, cx),
                cx,
            )
        });
        let close_index = next;
        let closed = self.mode.clone();
        let close = press(
            &self.focus,
            close_index,
            text_button("remote-play-close", t(Str::CdClose), false, true, cx),
            true,
            move |_, window, cx| Self::close(&closed, window, cx),
            cx,
        );
        let buttons = h_flex().w_full().items_center().children(disconnect).child(div().flex_1()).child(close);
        let column = v_flex()
            .w_full()
            .child(title_bar(title, cx))
            .child(scroll_body("remote-play-devices", &self.scroll, body, window, cx))
            .child(button_bar(buttons, cx));
        self.focus.container(column, 0..close_index + 1, cx)
    }
}

/// Leaving the device (the JVM `DisconnectDialog`): Keep playing at the start, then Cancel and Stop music, which also
/// empties its queue, at the end. `next` is the device picked to play on after it (the JVM `Leaving.next`), if any.
struct DisconnectDialog {
    device: String,
    next: Option<RemoteDevice>,
    mode: Entity<RemotePlayMode>,
    focus: FocusList,
    room: MeasuredWidth,
}

impl DisconnectDialog {
    fn open(
        device: String,
        next: Option<RemoteDevice>,
        mode: Entity<RemotePlayMode>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view =
            cx.new(|cx| Self { device, next, mode, focus: FocusList::modal(None, cx), room: MeasuredWidth::default() });
        window.open_dialog(cx, move |dialog, window, _| chrome(dialog, DEFAULT_WIDTH, window).child(view.clone()));
    }

    /// Closes this dialog, then goes on to `next` with the picker still open, or else closes the picker and leaves.
    fn answer(
        mode: &Entity<RemotePlayMode>,
        next: Option<RemoteDevice>,
        stop_playback: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.close_dialog(cx);
        let Some(next) = next else {
            window.close_dialog(cx);
            mode.update(cx, |mode, cx| {
                mode.picker_open = false;
                mode.leave(stop_playback, cx);
            });
            return;
        };
        mode.update(cx, |mode, cx| mode.connect(next, stop_playback, cx));
    }
}

impl Render for DisconnectDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let (keep, stop) = (self.mode.clone(), self.mode.clone());
        let (keep_next, stop_next) = (self.next.clone(), self.next.clone());
        let actions = [
            LeaveAction {
                id: "remote-play-keep",
                label: leave_label(t(Str::RemotePlayKeepPlaying)),
                ink: tones.ink_secondary,
                enabled: true,
                start: true,
                busy: false,
                on_press: Rc::new(move |window, cx| {
                    DisconnectDialog::answer(&keep, keep_next.clone(), false, window, cx)
                }),
            },
            LeaveAction {
                id: "remote-play-cancel",
                label: leave_label(t(Str::DialogCancel)),
                ink: tones.ink_secondary,
                enabled: true,
                start: false,
                busy: false,
                on_press: Rc::new(|window, cx| window.close_dialog(cx)),
            },
            LeaveAction {
                id: "remote-play-stop",
                label: leave_label(t(Str::RemotePlayStopMusic)),
                ink: tones.accent,
                enabled: true,
                start: false,
                busy: false,
                on_press: Rc::new(move |window, cx| {
                    DisconnectDialog::answer(&stop, stop_next.clone(), true, window, cx)
                }),
            },
        ];
        let body = div()
            .w_full()
            .px(px(ROW_HORIZONTAL))
            .py(px(16.))
            .text_size(px(15.))
            .line_height(px(21.))
            .text_color(tones.ink)
            .child(t(Str::RemotePlayDisconnectBody));
        let buttons = leave_buttons(actions, &self.focus, &self.room, cx.weak_entity(), tones, window, cx);
        let column = v_flex()
            .w_full()
            .child(title_bar(tf(Str::RemotePlayDisconnectTitle, &[&self.device]), cx))
            .child(body)
            .child(button_bar(buttons, cx));
        self.focus.container(column, 0..LEAVE_ACTIONS, cx)
    }
}
