//! A station as its creator sees it (ST-host*.dc.html; the JVM `YmixStationHost.kt`): the whole playlist with each
//! video's flags, Play now for everyone or just for the creator, and the station's Edit, Stop, Go live and Delete.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{Disableable, Icon, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_common::log::Logger;
use ym_i18n::{Plural, Str, plural, t, tf};
use ym_ymix::{
    YmixMyStation, YmixPlaylist, YmixRefusal, YmixRoom, YmixStation, YmixStationOffReason, YmixStationPlaylist,
    YmixStationVideo, YmixStationVideoState, YmixStations,
};

use crate::a11y::{FocusList, label, list_item};
use crate::action_icon::action_icon;
use crate::assets::MaterialIcon;
use crate::elevated_dialog::{
    DEFAULT_WIDTH, ROW_HORIZONTAL, button_bar, chrome, press, title_bar_with, wrapping_text_button,
};
use crate::graph::on_core;
use crate::lazy_rows::LazyRows;
use crate::ymix_brand::station_row_heading;
use crate::ymix_live::{YmixLive, live_first};
use crate::ymix_station_creator_parts::{
    ADD_THUMB_WIDTH, COMPACT_PRIMARY_HEIGHT, ConfirmText, DIALOG_BUTTON_HEIGHT, GoLiveDialog, GoLiveShown, LINE_ICON,
    OnPress, ROUND_BUTTON, ROUND_ICON, StationConfirmDialog, accent_pill, length_and_channel, on_view, outlined_pill,
    pressable, video_flags, video_lines,
};
use crate::ymix_station_editor::{MyStations, no_refusal, station_call, station_error_text};
use crate::ymix_station_parts::{
    CARD_GAP, CHIP_ICON, LIVE_DOT, PlayingRowFollow, SMALL_THUMB_CORNER, THUMB_CORNER, UNAVAILABLE_ALPHA, UpNextMarks,
    UpNextRow, list_message, list_spinner, retry_text_button, up_next_item, wide_video_thumb,
};
use crate::ymix_station_view::{OnTrackPick, StationMenuItems, station_menu_button};
use crate::ymix_stations::YmixStationsView;
use crate::ymix_view::{
    NATURAL_LINE, Tones, YmixVoting, capture_unless_environmental, core, format_count, solid_button,
};

/// A burst of changes (a jump: `now`, then the order) reads the playlist once.
const REFRESH_DELAY: Duration = Duration::from_millis(300);
/// A playlist row's height until measured.
const ROW_ESTIMATE: f32 = 60.;

const STOP_GO_LIVE: usize = 0;
const STOP_EDIT: usize = 1;
const STOP_RETRY: usize = 2;
const STOP_PLAY_NOW: usize = 0;

/// The host's dialogs, one at a time (the JVM `HostDialog`).
#[derive(Clone, PartialEq)]
pub(crate) enum HostDialog {
    Jump(YmixStationVideo),
    GoLive,
    Stop,
    Delete,
}

/// The screen as the host's dialogs read it on every frame (the JVM `StationUi`'s `station` and `listeners`): the
/// station, and how many listen.
pub(crate) type HostScreen = Rc<dyn Fn(&App) -> Option<(YmixStation, i32)>>;

/// The station's host side (the JVM `StationHost`): its playlist as its creator reads it, the dialog open, and the call
/// running; the screen keeps it while it shows.
pub(crate) struct StationHost {
    station_id: String,
    stations: Arc<YmixStations>,
    room: Arc<YmixRoom>,
    live: Entity<YmixLive>,
    /// The account's stations, from My stations' list.
    mine: Entity<MyStations>,
    ui: WeakEntity<YmixStationsView>,
    screen: HostScreen,
    log: Logger,
    playlist: Option<YmixStationPlaylist>,
    failure: Option<String>,
    dialog: Option<HostDialog>,
    busy: bool,
    /// Go live is reading what it takes.
    asking: bool,
    /// The section's signed-in account as last seen while the screen is its creator's: a change reads My stations
    /// again when it holds none (the JVM `HostRefresh`'s `accountId` key).
    account_id: Option<i64>,
    _account: Option<Subscription>,
    focus: FocusList,
    rows_focus: FocusList,
    scroll: ScrollHandle,
    rows: LazyRows,
    follow: PlayingRowFollow,
    _retry: Option<Task<()>>,
    _call: Option<Task<()>>,
}

impl StationHost {
    pub(crate) fn new(
        station_id: String,
        (stations, room, live): (Arc<YmixStations>, Arc<YmixRoom>, Entity<YmixLive>),
        (mine, ui): (Entity<MyStations>, WeakEntity<YmixStationsView>),
        screen: HostScreen,
        log: Logger,
    ) -> Self {
        let scroll = ScrollHandle::new();
        Self {
            station_id,
            stations,
            room,
            live,
            mine,
            ui,
            screen,
            log,
            playlist: None,
            failure: None,
            dialog: None,
            busy: false,
            asking: false,
            account_id: None,
            _account: None,
            focus: FocusList::new(None),
            rows_focus: FocusList::new(Some(scroll.clone())),
            rows: LazyRows::new(scroll.clone(), ROW_ESTIMATE),
            follow: PlayingRowFollow::default(),
            scroll,
            _retry: None,
            _call: None,
        }
    }

    /// The account's view of this station, from My stations' list.
    fn mine_of(&self, cx: &App) -> Option<YmixMyStation> {
        self.mine.read(cx).items()?.iter().find(|mine| mine.station.id == self.station_id).cloned()
    }

    fn voting(&self, cx: &App) -> Option<YmixVoting> {
        Some(self.ui.upgrade()?.read(cx).voting().clone())
    }

    /// The screen became its creator's: My stations is read when it holds none, and again so for every account the
    /// section follows after.
    fn hosting_started(&mut self, cx: &mut Context<Self>) {
        self.read_mine(cx);
        if let Some(section) = self.ui.upgrade() {
            self._account = Some(cx.observe(&section, |host: &mut Self, section, cx| {
                let account_id = section.read(cx).account_id();
                if account_id != host.account_id {
                    host.account_id = account_id;
                    host.read_mine(cx);
                }
            }));
        }
    }

    fn hosting_ended(&mut self) {
        self._account = None;
    }

    fn read_mine(&self, cx: &mut App) {
        if self.mine.read(cx).items().is_none() {
            self.mine.update(cx, |mine, cx| mine.refresh(cx));
        }
    }

    /// Ymix took the station off: it can't go live.
    fn off_by_admin(&self, cx: &App) -> bool {
        self.mine_of(cx).is_some_and(|mine| mine.off_reason == Some(YmixStationOffReason::Admin))
    }

    /// Reads the playlist (the JVM `load`); the caller's task owns the read.
    pub(crate) async fn load(host: &WeakEntity<Self>, cx: &mut AsyncApp) {
        let Ok((stations, id)) = host.read_with(cx, |host, _| (host.stations.clone(), host.station_id.clone())) else {
            return;
        };
        let read = cx.update(|cx| on_core(cx, async move { stations.playlist(&id).await }));
        let Some(result) = read.await else { return };
        host.update(cx, |host, cx| {
            match result {
                Ok(playlist) => {
                    host.playlist = Some(playlist);
                    host.failure = None;
                }
                Err(error) => {
                    capture_unless_environmental(&host.log, &error, "ymix: host playlist failed");
                    host.failure = Some(station_error_text(&error));
                }
            }
            cx.notify();
        })
        .ok();
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self._retry = Some(cx.spawn(async move |host, cx| Self::load(&host, cx).await));
    }

    /// The station's editor over the screen, `seed` shown until it loads.
    fn edit(&self, seed: Option<YmixStation>, cx: &mut App) {
        let (ui, id) = (self.ui.clone(), self.station_id.clone());
        cx.defer(move |cx| {
            ui.update(cx, |ui, cx| ui.open_editor(&id, seed, cx)).ok();
        });
    }

    /// Runs `call` as the host's one call at a time, `busy` meanwhile (the JVM `act`).
    fn act<F>(&mut self, window: &mut Window, cx: &mut Context<Self>, call: F)
    where
        F: AsyncFnOnce(&WeakEntity<Self>, &mut AsyncWindowContext) + 'static,
    {
        if self.busy {
            return;
        }
        self.busy = true;
        cx.notify();
        self._call = Some(cx.spawn_in(window, async move |host, cx| {
            call(&host, cx).await;
            host.update(cx, |host, cx| {
                host.busy = false;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Closes the host's dialog, when one is open.
    fn close_dialog(host: &WeakEntity<Self>, window: &mut Window, cx: &mut App) {
        let open = host.update(cx, |host, _| host.dialog.take().is_some()).unwrap_or(false);
        if open {
            window.close_dialog(cx);
        }
    }

    fn jump(&mut self, video: YmixStationVideo, window: &mut Window, cx: &mut Context<Self>) {
        let (stations, id, log) = (self.stations.clone(), self.station_id.clone(), self.log.clone());
        self.act(window, cx, async move |host, cx| {
            let video_id = video.track.video_id;
            let Some(result) = core(cx, async move { stations.jump(&id, &video_id).await }).await else { return };
            if station_call(result, &log, "station jump", no_refusal, cx).is_none() {
                return;
            }
            cx.update(|window, cx| Self::close_dialog(host, window, cx)).ok();
            Self::load(host, cx).await;
        });
    }

    /// `video` plays for the creator alone, out of sync; the station plays on for everyone else.
    fn just_for_me(&mut self, video: &YmixStationVideo, window: &mut Window, cx: &mut Context<Self>) {
        self.room.join(&self.station_id);
        self.live.update(cx, |live, cx| live.play_own(&video.track, cx));
        if self.dialog.take().is_some() {
            window.close_dialog(cx);
        }
    }

    /// Go live? once what it takes is read (`asking` meanwhile), or the ticket store when the account lacks the ticket
    /// it takes.
    pub(crate) fn ask_go_live(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(voting) = self.voting(cx) else { return };
        let (mine, id, log) = (self.mine.clone(), self.station_id.clone(), self.log.clone());
        self.act(window, cx, async move |host, cx| {
            let set_asking = |asking: bool, cx: &mut AsyncWindowContext| {
                host.update(cx, |host, cx| {
                    host.asking = asking;
                    cx.notify();
                })
                .ok();
            };
            set_asking(true, cx);
            let result = voting.can_ask_go_live(&mine, Some(id), cx).await;
            set_asking(false, cx);
            let Some(result) = result else { return };
            if station_call(result, &log, "station live cost", no_refusal, cx) == Some(true) {
                cx.update(|window, cx| {
                    host.update(cx, |host, cx| host.ask(HostDialog::GoLive, window, cx)).ok();
                })
                .ok();
            }
        });
    }

    fn go_live(&mut self, station: YmixStation, window: &mut Window, cx: &mut Context<Self>) {
        let Some(voting) = self.voting(cx) else { return };
        let (stations, id, log, mine) =
            (self.stations.clone(), self.station_id.clone(), self.log.clone(), self.mine.clone());
        let title = station.title.clone();
        self.act(window, cx, async move |host, cx| {
            let refused = {
                let host = host.clone();
                move |refusal: &YmixRefusal, window: &mut Window, cx: &mut App| {
                    let refused = voting.go_live_refused(refusal, window, cx);
                    if refused {
                        Self::close_dialog(&host, window, cx);
                    }
                    refused
                }
            };
            let Some(result) = core(cx, async move { stations.go_live(&id).await }).await else { return };
            let Some(live) = station_call(result, &log, "station go live", refused, cx) else { return };
            cx.update(|window, cx| {
                mine.update(cx, |mine, cx| mine.on_air_changed(live, cx));
                Self::close_dialog(host, window, cx);
                window.push_notification(tf(Str::YmixOnAirNow, &[&title]), cx);
            })
            .ok();
        });
    }

    fn stop(&mut self, title: String, window: &mut Window, cx: &mut Context<Self>) {
        let (stations, id, log, mine) =
            (self.stations.clone(), self.station_id.clone(), self.log.clone(), self.mine.clone());
        self.act(window, cx, async move |host, cx| {
            let Some(result) = core(cx, async move { stations.stop(&id).await }).await else { return };
            let Some(stopped) = station_call(result, &log, "station stop", no_refusal, cx) else { return };
            cx.update(|window, cx| {
                mine.update(cx, |mine, cx| mine.on_air_changed(stopped, cx));
                Self::close_dialog(host, window, cx);
                window.push_notification(tf(Str::YmixStopped, &[&title]), cx);
            })
            .ok();
        });
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (stations, id, log) = (self.stations.clone(), self.station_id.clone(), self.log.clone());
        let (mine, ui) = (self.mine.clone(), self.ui.clone());
        self.act(window, cx, async move |host, cx| {
            let deleting = id.clone();
            let Some(result) = core(cx, async move { stations.delete(&deleting).await }).await else { return };
            if station_call(result, &log, "station delete", no_refusal, cx).is_none() {
                return;
            }
            cx.update(|window, cx| {
                Self::close_dialog(host, window, cx);
                window.push_notification(t(Str::YmixDeleted), cx);
                mine.update(cx, |mine, cx| mine.drop(&id, cx));
                ui.update(cx, |ui, cx| ui.close_station(&id, cx)).ok();
            })
            .ok();
        });
    }

    /// Opens `dialog`, the one at a time (the JVM `HostDialogs`); none before the screen knows its station.
    pub(crate) fn ask(&mut self, dialog: HostDialog, window: &mut Window, cx: &mut Context<Self>) {
        let Some((station, _)) = (self.screen)(cx) else { return };
        if self.dialog.take().is_some() {
            window.close_dialog(cx);
        }
        let host = cx.weak_entity();
        let dismiss: OnPress = {
            let (host, open) = (host.clone(), dialog.clone());
            Rc::new(move |_, cx| {
                host.update(cx, |host, _| {
                    if host.dialog.as_ref() == Some(&open) {
                        host.dialog = None;
                    }
                })
                .ok();
            })
        };
        let busy: Rc<dyn Fn(&App) -> bool> = {
            let host = host.clone();
            Rc::new(move |cx| host.upgrade().is_some_and(|host| host.read(cx).busy))
        };
        let entity = cx.entity();
        let title = station.title.clone();
        self.dialog = Some(dialog.clone());
        match dialog {
            HostDialog::Jump(video) => {
                let confirm = {
                    let video = video.clone();
                    on_view(cx, move |host: &mut Self, window, cx| host.jump(video.clone(), window, cx))
                };
                let just_for_me = {
                    let video = video.clone();
                    on_view(cx, move |host: &mut Self, window, cx| host.just_for_me(&video, window, cx))
                };
                JumpDialog::open(video, &entity, &self.room, (confirm, just_for_me), dismiss, window, cx);
            }
            HostDialog::GoLive => {
                let source = {
                    let host = host.clone();
                    Rc::new(move |cx: &App| {
                        let host = host.upgrade()?;
                        let host = host.read(cx);
                        let (station, _) = (host.screen)(cx)?;
                        Some(GoLiveShown {
                            title: station.title,
                            live_cost: host.mine_of(cx).map_or(0, |mine| mine.live_cost),
                            tickets: host.room.me().map(|me| me.paid_tickets),
                            busy: host.busy,
                        })
                    })
                };
                let confirm = {
                    let station = station.clone();
                    on_view(cx, move |host: &mut Self, window, cx| host.go_live(station.clone(), window, cx))
                };
                let (mine, room) = (self.mine.clone(), self.room.clone());
                let watch = move |cx: &mut Context<GoLiveDialog>| {
                    crate::ymusic_account_dialog::follow(room.subscribe_me(), cx, |_, _, cx| cx.notify());
                    vec![cx.observe(&entity, |_, _, cx| cx.notify()), cx.observe(&mine, |_, _, cx| cx.notify())]
                };
                GoLiveDialog::open(source, confirm, dismiss, watch, window, cx);
            }
            HostDialog::Stop => {
                let text = ConfirmText {
                    title: t(Str::YmixStopTitle).to_owned(),
                    body: tf(Str::YmixStopBody, &[&title]),
                    bold: title.clone(),
                    confirm: t(Str::YmixStop).to_owned(),
                    cancel: t(Str::DialogCancel).to_owned(),
                };
                let confirm = on_view(cx, move |host: &mut Self, window, cx| host.stop(title.clone(), window, cx));
                let watch =
                    move |cx: &mut Context<StationConfirmDialog>| vec![cx.observe(&entity, |_, _, cx| cx.notify())];
                StationConfirmDialog::open(text, busy, confirm, dismiss, watch, window, cx);
            }
            HostDialog::Delete => {
                let text = ConfirmText {
                    title: t(Str::YmixDeleteTitle).to_owned(),
                    body: tf(Str::YmixDeleteBody, &[&title]),
                    bold: title,
                    confirm: t(Str::YmixDelete).to_owned(),
                    cancel: t(Str::DialogCancel).to_owned(),
                };
                let confirm = on_view(cx, |host: &mut Self, window, cx| host.delete(window, cx));
                let watch =
                    move |cx: &mut Context<StationConfirmDialog>| vec![cx.observe(&entity, |_, _, cx| cx.notify())];
                StationConfirmDialog::open(text, busy, confirm, dismiss, watch, window, cx);
            }
        }
    }
}

/// What the playlist is read again on (the JVM `HostRefresh`'s key): the play on now, the live playlist, the
/// station's ver.
pub(crate) type HostKey = (Option<i64>, Option<Arc<YmixPlaylist>>, Option<i64>);

/// The playlist read again whenever the play on now or the live playlist changes, and My stations read once per
/// account for the station's state (the JVM `HostRefresh`), while the screen is its creator's.
#[derive(Default)]
pub(crate) struct HostRefresh {
    key: Option<HostKey>,
    _job: Option<Task<()>>,
}

impl HostRefresh {
    /// `key` while the screen is its creator's, else `None`.
    pub(crate) fn update(&mut self, host: &Entity<StationHost>, key: Option<HostKey>, cx: &mut App) {
        let Some(key) = key else {
            if self.key.take().is_some() {
                host.update(cx, |host, _| host.hosting_ended());
            }
            self._job = None;
            return;
        };
        if self.key.is_none() {
            host.update(cx, |host, cx| host.hosting_started(cx));
        }
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.key = Some(key);
        let wait = host.read(cx).playlist.is_some();
        let host = host.downgrade();
        self._job = Some(cx.spawn(async move |cx| {
            if wait {
                cx.background_executor().timer(REFRESH_DELAY).await;
            }
            StationHost::load(&host, cx).await;
        }));
    }
}

/// "● Your station · on air" under the title in the host's bar (the JVM `HostBarLine`).
pub(crate) fn host_bar_line(on_air: bool, tones: Tones) -> Div {
    let text = t(if on_air { Str::YmixYourStationOnAir } else { Str::YmixYourStationOffAir });
    h_flex()
        .gap(px(6.))
        .items_center()
        .child(div().flex_shrink_0().size(px(LIVE_DOT - 2.)).rounded_full().bg(if on_air {
            tones.accent
        } else {
            tones.ink_faint
        }))
        .child(
            label("ymix-host-bar-line", text)
                .min_w_0()
                .truncate()
                .text_size(px(12.))
                .font_bold()
                .text_color(if on_air { tones.accent_ink } else { tones.ink_muted }),
        )
}

impl StationHost {
    /// The host's ⋮: Edit station, Stop station or Go live, Save as YouTube playlist and Download, Delete station (the
    /// JVM `HostMenu`); the bar's `index`th stop of `focus`.
    pub(crate) fn menu(
        host: &Entity<Self>,
        station: Option<&YmixStation>,
        menu: Option<StationMenuItems>,
        focus: (&FocusList, usize),
        tones: Tones,
        cx: &App,
    ) -> Div {
        let on_air = station.is_some_and(|station| station.on_air);
        let can_go_live = !host.read(cx).off_by_admin(cx);
        let (host, seed, refusal) = (host.downgrade(), station.cloned(), tones.refusal_ink);
        let ask = move |host: &WeakEntity<Self>, dialog: HostDialog| {
            let host = host.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                host.update(cx, |host, cx| host.ask(dialog.clone(), window, cx)).ok();
            }
        };
        let items = menu.clone();
        let entries = move |mut menu: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
            let (edit_host, edit_seed) = (host.clone(), seed.clone());
            menu = menu.item(PopupMenuItem::new(t(Str::YmixEditStation)).on_click(move |_, _, cx| {
                edit_host.update(cx, |host, cx| host.edit(edit_seed.clone(), cx)).ok();
            }));
            if on_air {
                menu = menu.item(PopupMenuItem::new(t(Str::YmixStopStation)).on_click(ask(&host, HostDialog::Stop)));
            } else if can_go_live {
                let host = host.clone();
                menu = menu.item(PopupMenuItem::new(t(Str::YmixGoLive)).on_click(move |_, window, cx| {
                    host.update(cx, |host, cx| host.ask_go_live(window, cx)).ok();
                }));
            }
            if let Some(items) = &items {
                menu = items.entries(menu);
            }
            let delete = move |_: &mut Window, _: &mut App| div().text_color(refusal).child(t(Str::YmixDeleteStation));
            menu.item(PopupMenuItem::element(delete).on_click(ask(&host, HostDialog::Delete)))
        };
        station_menu_button("ymix-host-more", menu.as_ref(), focus, entries, tones, cx)
    }

    /// An outlined Edit pill opening the editor, the host's `STOP_EDIT`.
    fn edit_pill(host: &Entity<Self>, station: Option<&YmixStation>, tones: Tones, cx: &App) -> impl IntoElement {
        let pill = outlined_pill("ymix-host-edit", t(Str::YmixEdit), Some(MaterialIcon::Edit), true, false, tones);
        let (weak, seed) = (host.downgrade(), station.cloned());
        let on_press: OnPress = Rc::new(move |_, cx| {
            weak.update(cx, |host, cx| host.edit(seed.clone(), cx)).ok();
        });
        pressable(host.read(cx).focus.item(STOP_EDIT, pill, cx), true, on_press)
    }

    /// Up next's scroll container, which phone portrait's collapsing card hands the rest of a scroll to.
    pub(crate) fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// How long it stays on air, and Edit: a strip under the radio card on a phone, a `card` under the player column
    /// (the JVM `HostStrip`).
    pub(crate) fn strip(host: &Entity<Self>, station: Option<&YmixStation>, card: bool, tones: Tones, cx: &App) -> Div {
        h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .when(card, |row| row.rounded(px(THUMB_CORNER)).bg(tones.settings_card).pl_4().pr(px(12.)).py(px(10.)))
            .child(
                Icon::new(MaterialIcon::SensorsOutlined).flex_shrink_0().size(px(LINE_ICON)).text_color(tones.ink_soft),
            )
            .child(
                label("ymix-host-on-air-until", t(Str::YmixHostOnAirUntil))
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .text_color(tones.ink_soft),
            )
            .child(Self::edit_pill(host, station, tones, cx))
    }

    /// Off air, its creator's way back: Go live (unless ymix took it off) and Edit (the JVM `HostOffAirActions`).
    pub(crate) fn off_air_actions(host: &Entity<Self>, station: Option<&YmixStation>, tones: Tones, cx: &App) -> Div {
        let this = host.read(cx);
        let go_live = (!this.off_by_admin(cx)).then(|| {
            let pill = accent_pill(
                "ymix-host-go-live",
                t(Str::YmixGoLive),
                Some(MaterialIcon::SensorsOutlined),
                true,
                this.asking,
                COMPACT_PRIMARY_HEIGHT,
                tones,
            );
            let weak = host.downgrade();
            let on_press: OnPress = Rc::new(move |window, cx| {
                weak.update(cx, |host, cx| host.ask_go_live(window, cx)).ok();
            });
            pressable(this.focus.item(STOP_GO_LIVE, pill, cx), !this.asking, on_press)
        });
        h_flex()
            .pt_2()
            .gap(px(10.))
            .items_start()
            .children(go_live)
            .child(div().pt_1().child(Self::edit_pill(host, station, tones, cx)))
    }

    /// Up next as the host sees it (the JVM `HostUpNextList`): every video of the playlist with its flags, clicked to
    /// play just for them (`on_pick`), and Play now for everyone while the station is `on_air`; opening on the song
    /// playing and following it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn up_next_list(
        host: &Entity<Self>,
        marks: UpNextMarks,
        on_air: bool,
        on_pick: OnTrackPick,
        thumb_width: f32,
        tones: Tones,
        window: &Window,
        cx: &App,
    ) -> Div {
        let this = host.read(cx);
        let list = div().flex_1().min_h_0().w_full();
        let Some(playlist) = &this.playlist else {
            return match &this.failure {
                Some(failure) => {
                    let weak = host.downgrade();
                    let retry = retry_text_button("ymix-host-retry", tones).on_click(move |_, _, cx| {
                        weak.update(cx, |host, cx| host.retry(cx)).ok();
                    });
                    let retry = this.focus.button(STOP_RETRY, retry, cx);
                    list.child(list_message("ymix-host-failure", failure.clone(), Some(retry), tones))
                }
                None => list.flex().items_center().justify_center().child(list_spinner(tones)),
            };
        };
        let videos = live_first(&playlist.videos, marks.live, marks.next, |video| video.track.video_id.as_str());
        let starts_live = videos.first().is_some_and(|video| Some(video.track.video_id.as_str()) == marks.live);
        let not_music = videos.iter().any(|video| video.state == YmixStationVideoState::NotMusic);
        let song = marks.playing.or(marks.live);
        let playing = videos.iter().position(|video| Some(video.track.video_id.as_str()) == song);
        let stops = this.rows_focus.list_stops(0..videos.len(), window, cx);
        let weak = host.downgrade();
        let built = this.rows.render(videos.len(), 0., stops.kept(), window, |index| {
            let row = this.row(&weak, index, videos[index], (marks, on_air), &on_pick, thumb_width, tones, cx);
            v_flex().w_full().children(station_row_heading(index, starts_live, cx)).child(row).into_any_element()
        });
        list.child(
            stops
                .wrap(
                    div().id("ymix-host-up-next").size_full().overflow_y_scroll().track_scroll(&this.scroll).py_1(),
                    Some(t(Str::YmixTabUpNext).into()),
                    cx,
                )
                .when(not_music, |list| list.child(div().px_2().child(not_music_note(tones))))
                .child(built)
                .child(this.follow.tracker(&this.rows, &this.scroll, playing, song)),
        )
    }

    /// A video of the playlist with its flags, clicked to play just for the creator, and the round Play now unless it
    /// is the one on already, enabled while the station is on air (the JVM `HostRow`).
    #[allow(clippy::too_many_arguments)]
    fn row(
        &self,
        host: &WeakEntity<Self>,
        index: usize,
        video: &YmixStationVideo,
        (marks, on_air): (UpNextMarks, bool),
        on_pick: &OnTrackPick,
        thumb_width: f32,
        tones: Tones,
        cx: &App,
    ) -> AnyElement {
        let track = &video.track;
        let playable = video.state.playable();
        let enabled = on_air && playable;
        let ink = tones.ink_strong;
        let fill = tones.field_pill;
        let jump = (marks.live != Some(track.video_id.as_str())).then(|| {
            let (host, video) = (host.clone(), video.clone());
            let jump = solid_button(
                ("ymix-host-play-now", index),
                (fill, ink, fill.blend(ink.opacity(0.06)), fill.blend(ink.opacity(0.1))),
                cx,
            )
            .rounded_full()
            .size(px(ROUND_BUTTON))
            .disabled(!enabled)
            .when(!enabled, |button| button.opacity(UNAVAILABLE_ALPHA))
            .accessibility_label(tf(Str::YmixCdPlayNow, &[&track.title]))
            .child(Icon::new(MaterialIcon::SkipNext).size(px(ROUND_ICON)).text_color(ink))
            .on_click(move |_, window, cx| {
                host.update(cx, |host, cx| host.ask(HostDialog::Jump(video.clone()), window, cx)).ok();
            });
            self.rows_focus.trailing_stop(index, STOP_PLAY_NOW, jump, cx).into_any_element()
        });
        let on_pick = playable.then(|| {
            let (on_pick, track) = (on_pick.clone(), track.clone());
            let on_press: OnPress = Rc::new(move |_, cx| on_pick(&track, cx));
            on_press
        });
        let row = UpNextRow {
            track,
            unavailable: !playable,
            below: video_flags(video.state, &video.blocked_in, tones, cx)
                .map(|flags| div().pt(px(2.)).flex().child(flags)),
            trailing: jump,
            on_pick,
        };
        let item = up_next_item(("ymix-host-row", index), row, marks, thumb_width, tones, cx);
        self.rows_focus.item(index, list_item(item, index), cx).into_any_element()
    }
}

/// Why the creator sees videos flagged not music (FP-not-music*.dc.html; the JVM `NotMusicNote`): listeners never get
/// them.
fn not_music_note(tones: Tones) -> Div {
    h_flex()
        .w_full()
        .px_2()
        .py_1()
        .gap_2()
        .items_center()
        .child(Icon::new(MaterialIcon::InfoOutlined).size(px(CHIP_ICON - 2.)).text_color(tones.ink_soft))
        .child(label("ymix-host-not-music", t(Str::YmixNotMusicNote)).text_size(px(12.)).text_color(tones.ink_soft))
}

const JUMP_CLOSE: usize = 0;
const JUMP_JUST_FOR_ME: usize = 1;
const JUMP_CONFIRM: usize = 2;

/// Play now for everyone? (ST-jump*.dc.html; the JVM `JumpDialog`): the video, who hears it, and that the order
/// carries on from it; or just for me.
struct JumpDialog {
    video: YmixStationVideo,
    host: WeakEntity<StationHost>,
    on_confirm: OnPress,
    on_just_for_me: OnPress,
    on_dismiss: OnPress,
    focus: FocusList,
    _subscriptions: Vec<Subscription>,
}

impl JumpDialog {
    fn open(
        video: YmixStationVideo,
        host: &Entity<StationHost>,
        room: &Arc<YmixRoom>,
        (on_confirm, on_just_for_me): (OnPress, OnPress),
        on_dismiss: OnPress,
        window: &mut Window,
        cx: &mut App,
    ) {
        let weak = host.downgrade();
        let view = cx.new(|cx| {
            crate::ymusic_account_dialog::follow(room.subscribe(), cx, |_, _, cx| cx.notify());
            Self {
                video,
                host: weak.clone(),
                on_confirm,
                on_just_for_me,
                on_dismiss: on_dismiss.clone(),
                focus: FocusList::modal(None, cx),
                _subscriptions: vec![cx.observe(host, |_, _, cx| cx.notify())],
            }
        });
        window.open_dialog(cx, move |dialog, window, cx| {
            let busy = weak.upgrade().is_some_and(|host| host.read(cx).busy);
            let dismiss = on_dismiss.clone();
            chrome(dialog, DEFAULT_WIDTH, window)
                .overlay_closable(!busy)
                .keyboard(!busy)
                .on_close(move |_, window, cx| dismiss(window, cx))
                .child(view.clone())
        });
    }
}

impl Render for JumpDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let Some(host) = self.host.upgrade() else { return div().into_any_element() };
        let host = host.read(cx);
        let busy = host.busy;
        let listeners = (host.screen)(cx).map_or(0, |(_, listeners)| listeners);
        let track = &self.video.track;
        let close = {
            let dismiss = self.on_dismiss.clone();
            action_icon("ymix-jump-close", MaterialIcon::Close, t(Str::CdClose)).on_click(move |_, window, cx| {
                if !busy {
                    window.close_dialog(cx);
                    dismiss(window, cx);
                }
            })
        };
        let close = self.focus.button(JUMP_CLOSE, close, cx);
        let just_for_me = self.on_just_for_me.clone();
        // It shrinks, Play now doesn't: a long label wraps instead of cutting Play now short.
        let just_for_me = press(
            &self.focus,
            JUMP_JUST_FOR_ME,
            wrapping_text_button("ymix-jump-just-for-me", t(Str::YmixJustForMe), !busy, cx),
            !busy,
            move |_, window, cx| just_for_me(window, cx),
            cx,
        )
        .flex_shrink(1.)
        .min_w_0();
        let pill = accent_pill("ymix-jump-confirm", t(Str::YmixPlayNow), None, true, busy, DIALOG_BUTTON_HEIGHT, tones);
        let confirm = pressable(self.focus.item(JUMP_CONFIRM, pill, cx), !busy, self.on_confirm.clone());
        let body = v_flex()
            .w_full()
            .px(px(ROW_HORIZONTAL))
            .py_4()
            .gap_4()
            .child(
                h_flex()
                    .gap(px(CARD_GAP))
                    .items_center()
                    .child(wide_video_thumb(Some(&track.video_id), ADD_THUMB_WIDTH, SMALL_THUMB_CORNER, tones))
                    .child(video_lines(
                        &track.title,
                        length_and_channel(&track.channel, Some(track.duration_ms)),
                        tones.ink_strong,
                        None,
                        tones,
                    )),
            )
            .child(
                label(
                    "ymix-jump-body",
                    plural(Plural::YmixJumpBody, i64::from(listeners), &[&format_count(listeners)]),
                )
                .text_size(px(15.))
                .line_height(px(21.))
                .text_color(tones.ink),
            );
        let column = v_flex()
            .w_full()
            .line_height(relative(NATURAL_LINE))
            .child(title_bar_with(t(Str::YmixJumpTitle), Some(close), cx))
            .child(body)
            .child(button_bar(
                h_flex().min_w_0().gap_2().items_center().py(px(4.)).child(just_for_me).child(confirm),
                cx,
            ));
        self.focus.container(column, 0..JUMP_CONFIRM + 1, cx).into_any_element()
    }
}
