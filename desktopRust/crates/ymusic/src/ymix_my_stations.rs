//! My stations (ST-mine*.dc.html; the JVM `MyStationsScreen`): the account's stations on air, off air and never live,
//! and Create station. Signed out, the way to sign in.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Icon, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::*;
use ym_common::log::Logger;
use ym_i18n::{Plural, Str, plural, t, tf};
use ym_ymix::{YmixMyStation, YmixRefusal, YmixStationOffReason, YmixStations};

use crate::a11y::{FocusList, heading, label, list_item};
use crate::action_icon::{action_icon, auto_mirrored};
use crate::assets::MaterialIcon;
use crate::graph::AppGraph;
use crate::spinner::Spinner;
use crate::ymix_station_creator_parts::{
    COMPACT_PRIMARY_HEIGHT, GoLiveDialog, GoLiveShown, LINE_ICON, MINE_SIDE_WIDTH, OUTLINED_PILL_HEIGHT, OnPress,
    PORTRAIT_PRIMARY_WIDTH, PRIMARY_HEIGHT, accent_pill, creator_label, on_view, pressable,
};
use crate::ymix_station_editor::{MIN_LIVE_VIDEOS, MyStations, no_refusal, station_call};
use crate::ymix_station_parts::{
    CARD_GAP, MARGIN_EXPANDED, ROW_THUMB_WIDTH, SMALL_THUMB_CORNER, STATE_ICON, StationListLayout, THUMB_CORNER,
    compact_count, list_message, list_spinner, rail_stable_width, retry_text_button, station_list_layout,
    station_thumb, tabular,
};
use crate::ymix_stations::YmixStationsView;
use crate::ymix_view::{NATURAL_LINE, Tones, YmixVoting, core, format_count};

const BAR_BACK: usize = 0;
const STOP_RETRY: usize = 0;
const STOP_SIGN_IN: usize = 1;
const STOP_CREATE: usize = 2;
const STOP_GO_LIVE: usize = 0;

/// The account's stations sorted into the board's sections (the JVM `MineView`).
struct MineView {
    on_air: Vec<YmixMyStation>,
    off_air: Vec<YmixMyStation>,
    drafts: Vec<YmixMyStation>,
}

impl MineView {
    fn new(items: &[YmixMyStation]) -> Self {
        let draft = |mine: &YmixMyStation| mine.off_reason == Some(YmixStationOffReason::New);
        Self {
            on_air: items.iter().filter(|mine| mine.station.on_air).cloned().collect(),
            off_air: items.iter().filter(|mine| !mine.station.on_air && !draft(mine)).cloned().collect(),
            drafts: items.iter().filter(|mine| !mine.station.on_air && draft(mine)).cloned().collect(),
        }
    }

    fn empty(&self) -> bool {
        self.on_air.is_empty() && self.off_air.is_empty() && self.drafts.is_empty()
    }

    /// The rows in the order they show: on air, off air, drafts.
    fn rows(&self) -> impl Iterator<Item = &YmixMyStation> {
        self.on_air.iter().chain(&self.off_air).chain(&self.drafts)
    }
}

/// My stations' page: made while it shows, with the Go live dialog it opens.
pub(crate) struct MyStationsView {
    mine: Entity<MyStations>,
    /// The section, for the pages a row or Create station opens (the JVM `YmixStationsUi`).
    ui: WeakEntity<YmixStationsView>,
    stations: Arc<YmixStations>,
    voting: YmixVoting,
    log: Logger,
    /// The section's signed-in account ([`YmixStationsView::account_id`]) the stations were last read for.
    account_id: Option<i64>,
    /// The station the Go live dialog is open for.
    go_live: Option<String>,
    /// The station whose Go live is reading what it takes.
    asking: Option<String>,
    busy: bool,
    /// The area under the bar as last laid out, for the layout.
    size: Rc<Cell<(f32, f32)>>,
    bar_focus: FocusList,
    focus: FocusList,
    rows_focus: FocusList,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl MyStationsView {
    pub(crate) fn new(
        mine: Entity<MyStations>,
        ui: WeakEntity<YmixStationsView>,
        stations: Arc<YmixStations>,
        voting: YmixVoting,
        account_id: Option<i64>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let log = cx.global::<AppGraph>().log.fork("ymix-my-stations");
        let mut subscriptions = vec![cx.observe(&mine, |_, _, cx| cx.notify())];
        if let Some(section) = ui.upgrade() {
            subscriptions.push(cx.observe(&section, |view: &mut Self, section, cx| {
                let account_id = section.read(cx).account_id();
                if account_id != view.account_id {
                    view.account_id = account_id;
                    view.load(cx);
                    cx.notify();
                }
            }));
        }
        let viewport = window.viewport_size();
        let scroll = ScrollHandle::new();
        let mut view = Self {
            mine: mine.clone(),
            ui,
            stations,
            voting,
            log,
            account_id,
            go_live: None,
            asking: None,
            busy: false,
            size: Rc::new(Cell::new((f32::from(viewport.width), f32::from(viewport.height)))),
            bar_focus: FocusList::new(None),
            focus: FocusList::new(None),
            rows_focus: FocusList::new(Some(scroll.clone())),
            scroll,
            _subscriptions: subscriptions,
        };
        view.load(cx);
        view
    }

    /// The account's stations read again while signed in.
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.account_id.is_some() {
            self.mine.update(cx, |mine, cx| mine.refresh(cx));
        }
    }

    /// F5: the stations read again.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.mine.update(cx, |mine, cx| mine.refresh(cx));
    }

    fn layout(&self) -> StationListLayout {
        let (width, height) = self.size.get();
        station_list_layout(width, height)
    }

    /// Runs `act` on the section, after the update `cx` is in.
    fn in_ui(&self, cx: &mut App, act: impl FnOnce(&mut YmixStationsView, &mut Context<YmixStationsView>) + 'static) {
        let ui = self.ui.clone();
        cx.defer(move |cx| {
            ui.update(cx, act).ok();
        });
    }

    fn open(&self, mine: &YmixMyStation, cx: &mut App) {
        let (id, seed) = (mine.station.id.clone(), mine.station.clone());
        self.in_ui(cx, move |ui, cx| ui.open_station(&id, Some(seed), cx));
    }

    fn edit(&self, mine: &YmixMyStation, cx: &mut App) {
        let (id, seed) = (mine.station.id.clone(), mine.station.clone());
        self.in_ui(cx, move |ui, cx| ui.open_editor(&id, Some(seed), cx));
    }

    fn create(&self, cx: &mut App) {
        self.in_ui(cx, |ui, cx| ui.create(cx));
    }

    /// A row's Go live: what going live takes is read again, then Go live? ([`YmixVoting::can_ask_go_live`]).
    fn on_go_live(&mut self, station_id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.asking.is_some() {
            return;
        }
        self.asking = Some(station_id.clone());
        cx.notify();
        let (mine, voting, log) = (self.mine.clone(), self.voting.clone(), self.log.clone());
        cx.spawn_in(window, async move |view, cx| {
            if let Some(result) = voting.can_ask_go_live(&mine, Some(station_id.clone()), cx).await
                && station_call(result, &log, "station live cost", no_refusal, cx) == Some(true)
            {
                cx.update(|window, cx| {
                    view.update(cx, |view, cx| view.ask_go_live(station_id, window, cx)).ok();
                })
                .ok();
            }
            view.update(cx, |view, cx| {
                view.asking = None;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Closes `view`'s Go live dialog, when it is open.
    fn close_dialog(view: &WeakEntity<Self>, window: &mut Window, cx: &mut App) {
        let open = view.update(cx, |view, _| view.go_live.take().is_some()).unwrap_or(false);
        if open {
            window.close_dialog(cx);
        }
    }

    /// Go live? for `station_id`, while My stations holds it.
    fn ask_go_live(&mut self, station_id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.go_live.take().is_some() {
            window.close_dialog(cx);
        }
        let view = cx.weak_entity();
        let source = {
            let view = view.clone();
            Rc::new(move |cx: &App| {
                let shown = view.upgrade()?;
                let shown = shown.read(cx);
                let station = shown.going_live(cx)?;
                Some(GoLiveShown {
                    title: station.station.title.clone(),
                    live_cost: station.live_cost,
                    tickets: shown.voting.room().me().map(|me| me.paid_tickets),
                    busy: shown.busy,
                })
            })
        };
        let confirm = on_view(cx, |view: &mut Self, window, cx| view.go_live(window, cx));
        let dismiss: OnPress = {
            let view = view.clone();
            Rc::new(move |_, cx| {
                view.update(cx, |view, cx| {
                    view.go_live = None;
                    cx.notify();
                })
                .ok();
            })
        };
        let (entity, mine, room) = (cx.entity(), self.mine.clone(), self.voting.room().clone());
        let watch = move |cx: &mut Context<GoLiveDialog>| {
            crate::ymusic_account_dialog::follow(room.subscribe_me(), cx, |_, _, cx| cx.notify());
            vec![cx.observe(&entity, |_, _, cx| cx.notify()), cx.observe(&mine, |_, _, cx| cx.notify())]
        };
        self.go_live = Some(station_id);
        GoLiveDialog::open(source, confirm, dismiss, watch, window, cx);
    }

    /// The station the Go live dialog is open for, while My stations holds it.
    fn going_live<'a>(&self, cx: &'a App) -> Option<&'a YmixMyStation> {
        let id = self.go_live.as_deref()?;
        self.mine.read(cx).items()?.iter().find(|mine| mine.station.id == id)
    }

    fn go_live(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(station) = self.going_live(cx).cloned() else { return };
        self.busy = true;
        cx.notify();
        let (stations, log, mine, voting) =
            (self.stations.clone(), self.log.clone(), self.mine.clone(), self.voting.clone());
        let (id, title) = (station.station.id.clone(), station.station.title.clone());
        cx.spawn_in(window, async move |view, cx| {
            let refused = {
                let view = view.clone();
                move |refusal: &YmixRefusal, window: &mut Window, cx: &mut App| {
                    let refused = voting.go_live_refused(refusal, window, cx);
                    if refused {
                        Self::close_dialog(&view, window, cx);
                    }
                    refused
                }
            };
            if let Some(result) = core(cx, async move { stations.go_live(&id).await }).await
                && let Some(live) = station_call(result, &log, "station go live", refused, cx)
            {
                cx.update(|window, cx| {
                    mine.update(cx, |mine, cx| mine.on_air_changed(live, cx));
                    Self::close_dialog(&view, window, cx);
                    window.push_notification(tf(Str::YmixOnAirNow, &[&title]), cx);
                })
                .ok();
            }
            view.update(cx, |view, cx| {
                view.busy = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl MyStationsView {
    fn bar(&self, tones: Tones, cx: &mut Context<Self>) -> Div {
        let back = action_icon("ymix-mine-back", auto_mirrored(MaterialIcon::ArrowBack), t(Str::CdBack)).on_click(
            cx.listener(|view, _, _, cx| {
                view.in_ui(cx, |ui, cx| {
                    ui.back(cx);
                })
            }),
        );
        crate::shell::top_bar(cx).child(self.bar_focus.button(BAR_BACK, back, cx)).child(
            heading("ymix-mine-title", 1, t(Str::YmixMyStations))
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(17.))
                .font_bold()
                .text_color(tones.ink),
        )
    }

    /// Signed out: what the page is for and Sign in (the JVM `SignedOutMine`).
    fn signed_out(&self, tones: Tones, cx: &mut Context<Self>) -> Div {
        let pill =
            accent_pill("ymix-mine-sign-in", t(Str::YmixSignIn), None, true, false, COMPACT_PRIMARY_HEIGHT, tones);
        let on_press = on_view(cx, |view: &mut Self, window, cx| view.voting.show_account(window, cx));
        v_flex()
            .size_full()
            .p_6()
            .gap_4()
            .items_center()
            .justify_center()
            .child(Icon::new(MaterialIcon::SensorsOutlined).size(px(STATE_ICON)).text_color(tones.ink_faint))
            .child(
                label("ymix-mine-signed-out", t(Str::YmixMineSignedOut))
                    .text_center()
                    .text_size(px(15.))
                    .text_color(tones.ink_muted),
            )
            .child(pressable(self.focus.item(STOP_SIGN_IN, pill, cx), true, on_press))
    }

    /// Create station, the accent pill, sized by `sized`.
    fn create_pill(
        &self,
        sized: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pill = accent_pill(
            "ymix-mine-create",
            t(Str::YmixCreateStation),
            Some(MaterialIcon::Add),
            true,
            false,
            PRIMARY_HEIGHT,
            tones,
        );
        let on_press = on_view(cx, |view: &mut Self, _, cx| view.create(cx));
        pressable(self.focus.item(STOP_CREATE, sized(pill), cx), true, on_press)
    }

    /// The sections' headings and rows, or what an account without stations can do (the JVM `stationSections`).
    fn sections(&self, view: &MineView, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if view.empty() {
            return div().child(
                label("ymix-mine-empty", t(Str::YmixMineEmpty)).py_6().text_size(px(15.)).text_color(tones.ink_muted),
            );
        }
        let count = view.rows().count();
        let stops = self.rows_focus.list_stops(0..count, window, cx);
        let mut column = div().id("ymix-mine-rows").w_full().flex().flex_col();
        let mut top = true;
        let mut index = 0;
        let sections = [
            ("on", Str::YmixOnAirHeading, &view.on_air),
            ("off", Str::YmixOffAirHeading, &view.off_air),
            ("draft", Str::YmixDraftsHeading, &view.drafts),
        ];
        for (key, title, rows) in sections {
            if rows.is_empty() {
                continue;
            }
            let pad = if std::mem::replace(&mut top, false) { 8. } else { 24. };
            column = column.child(
                creator_label(SharedString::from(format!("ymix-mine-heading-{key}")), t(title), tones)
                    .pt(px(pad))
                    .pb_2(),
            );
            for station in rows.iter() {
                column = column.child(self.row(index, station, tones, cx));
                index += 1;
            }
        }
        div().w_full().child(stops.wrap(column, Some(t(Str::YmixMyStations).into()), cx))
    }

    /// A row of My stations: the station's picture, title and its line, then what it ends in (the JVM `MineRow` and
    /// its `OnAirRow`, `OffAirRow`, `DraftRow`).
    fn row(&self, index: usize, mine: &YmixMyStation, tones: Tones, cx: &mut Context<Self>) -> AnyElement {
        let draft = !mine.station.on_air && mine.off_reason == Some(YmixStationOffReason::New);
        let (line, end): (String, Option<AnyElement>) = if mine.station.on_air {
            let arrow = Icon::new(auto_mirrored(MaterialIcon::KeyboardArrowRight))
                .size(px(LINE_ICON + 4.))
                .text_color(tones.ink_muted);
            (on_air_line(mine), Some(arrow.into_any_element()))
        } else if draft {
            let edit = {
                let mine = mine.clone();
                self.row_pill(index, ("ymix-mine-edit", index), t(Str::YmixEdit), MaterialIcon::Edit, false, tones, cx)
                    .on_click(cx.listener(move |view, _, _, cx| {
                        cx.stop_propagation();
                        view.edit(&mine, cx);
                    }))
            };
            (draft_line(mine), Some(edit.into_any_element()))
        } else {
            let go_live = (mine.off_reason != Some(YmixStationOffReason::Admin)).then(|| {
                let id = mine.station.id.clone();
                let busy = self.asking.as_deref() == Some(id.as_str());
                self.row_pill(
                    index,
                    ("ymix-mine-go-live", index),
                    t(Str::YmixGoLive),
                    MaterialIcon::SensorsOutlined,
                    busy,
                    tones,
                    cx,
                )
                .on_click(cx.listener(move |view, _, window, cx| {
                    cx.stop_propagation();
                    if !busy {
                        view.on_go_live(id.clone(), window, cx);
                    }
                }))
                .into_any_element()
            });
            (off_air_line(mine), go_live)
        };
        let title = mine.station.title.clone();
        let station = mine.clone();
        let row = list_item(h_flex().id(("ymix-mine-row", index)), index)
            .aria_label(format!("{title}, {line}"))
            .w_full()
            .rounded(px(THUMB_CORNER))
            .py_2()
            .px_1()
            .gap(px(CARD_GAP))
            .items_center()
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| {
                if draft {
                    view.edit(&station, cx);
                } else {
                    view.open(&station, cx);
                }
            }))
            .child(station_thumb(&mine.station, ROW_THUMB_WIDTH, SMALL_THUMB_CORNER, tones))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(div().truncate().text_size(px(16.)).font_bold().text_color(tones.ink_strong).child(title))
                    .child(
                        div()
                            .line_clamp(2)
                            .text_size(px(13.))
                            .text_color(tones.ink_soft)
                            .font_features(tabular())
                            .child(line),
                    ),
            )
            .children(end);
        self.rows_focus.item(index, row, cx).into_any_element()
    }

    /// A row's outlined pill (Go live, Edit), the row's one control; spinning in place of its icon while `busy`.
    #[allow(clippy::too_many_arguments)]
    fn row_pill(
        &self,
        index: usize,
        id: impl Into<ElementId>,
        text: &str,
        icon: MaterialIcon,
        busy: bool,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> Button {
        let lead = if busy {
            div().text_color(tones.accent).child(Spinner::new().small()).into_any_element()
        } else {
            Icon::new(icon).size(px(LINE_ICON - 2.)).text_color(tones.ink_strong).into_any_element()
        };
        let button = Button::new(id)
            .ghost()
            .rounded_full()
            .flex_shrink_0()
            .h(px(OUTLINED_PILL_HEIGHT))
            .px(px(14.))
            .border_1()
            .border_color(tones.outline)
            .accessibility_label(text.to_owned())
            .child(
                h_flex().gap(px(6.)).items_center().child(lead).child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(14.))
                        .font_bold()
                        .text_color(tones.ink_strong)
                        .child(text.to_owned()),
                ),
            );
        self.rows_focus.trailing_stop(index, STOP_GO_LIVE, button, cx)
    }

    /// Phone (ST-mine.dc.html): one list, Create station fixed at the foot.
    fn phone(&self, view: &MineView, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let list = v_flex().w_full().px_4().pt_2().pb_4().child(self.sections(view, tones, window, cx));
        let footer = v_flex()
            .w_full()
            .px_4()
            .pt_3()
            .pb_4()
            .gap_2()
            .items_center()
            .child(self.create_pill(|pill| pill.w_full(), tones, cx))
            .child(ticket_note(tones).text_center());
        v_flex().size_full().child(self.scrolled("ymix-mine-scroll", list)).child(Self::foot(footer, tones))
    }

    /// Tablet landscape (ST-mine-tablet-landscape.dc.html): Create station on the left, the stations on the right.
    fn landscape(&self, view: &MineView, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let side = v_flex()
            .w(px(MINE_SIDE_WIDTH))
            .flex_shrink_0()
            .gap_4()
            .child(self.create_pill(|pill| pill.w_full(), tones, cx))
            .child(ticket_note(tones));
        let list = div().w_full().pb(px(MARGIN_EXPANDED)).child(self.sections(view, tones, window, cx));
        h_flex()
            .size_full()
            .items_start()
            .px(px(MARGIN_EXPANDED))
            .pt_2()
            .gap_6()
            .child(side)
            .child(div().flex_1().min_w_0().h_full().flex().flex_col().child(self.scrolled("ymix-mine-scroll", list)))
    }

    /// Tablet portrait (ST-mine-tablet-portrait.dc.html): the stations, Create station at the foot.
    fn portrait(&self, view: &MineView, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let list =
            v_flex().w_full().px(px(MARGIN_EXPANDED)).pt_2().pb_4().child(self.sections(view, tones, window, cx));
        let footer = h_flex()
            .w_full()
            .px(px(MARGIN_EXPANDED))
            .pt_3()
            .pb_4()
            .gap_6()
            .items_center()
            .child(div().flex_1().min_w_0().child(ticket_note(tones)))
            .child(self.create_pill(|pill| pill.w(px(PORTRAIT_PRIMARY_WIDTH)), tones, cx));
        v_flex().size_full().child(self.scrolled("ymix-mine-scroll", list)).child(Self::foot(footer, tones))
    }

    fn scrolled(&self, id: &'static str, content: impl IntoElement) -> Stateful<Div> {
        div().id(id).flex_1().min_h_0().w_full().overflow_y_scroll().track_scroll(&self.scroll).child(content)
    }

    /// The fixed foot under a divider.
    fn foot(content: Div, tones: Tones) -> Div {
        v_flex().w_full().bg(tones.surface_dim).child(div().h(px(1.)).w_full().bg(tones.divider)).child(content)
    }
}

/// "512 listening · 12.3k listened".
fn on_air_line(mine: &YmixMyStation) -> String {
    format!(
        "{} · {}",
        tf(Str::YmixListening, &[&format_count(mine.station.listeners)]),
        tf(Str::YmixStationListened, &[&compact_count(mine.station.listened)])
    )
}

/// What going live takes, by Create station (the JVM `TicketNote`).
fn ticket_note(tones: Tones) -> Stateful<Div> {
    label("ymix-mine-ticket-note", t(Str::YmixStationLiveRule)).text_size(px(12.)).text_color(tones.ink_soft)
}

/// Why it is off air, and the likes it keeps.
fn off_air_line(mine: &YmixMyStation) -> String {
    let why = match mine.off_reason {
        Some(YmixStationOffReason::Stopped) => t(Str::YmixOffStopped).to_owned(),
        Some(YmixStationOffReason::Admin) => t(Str::YmixOffAdmin).to_owned(),
        Some(YmixStationOffReason::Unplayable) => t(Str::YmixOffUnplayable).to_owned(),
        Some(YmixStationOffReason::Idle) => t(Str::YmixOffIdle).to_owned(),
        _ => t(Str::YmixOffAir).to_owned(),
    };
    let likes = mine.station.likes;
    let likes = (likes > 0).then(|| plural(Plural::YmixLikesKept, i64::from(likes), &[&compact_count(likes)]));
    [Some(why), likes].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// "12 of 15 videos · add 3 more to go live", or that it is ready.
fn draft_line(mine: &YmixMyStation) -> String {
    let min = MIN_LIVE_VIDEOS as i64;
    let count = i64::from(mine.video_count);
    let need = min - count;
    if need > 0 {
        format!("{} · {}", tf(Str::YmixVideosOf, &[&count, &min]), plural(Plural::YmixAddMoreToGoLive, need, &[&need]))
    } else {
        format!("{} · {}", plural(Plural::YmixVideoCount, count, &[&count]), t(Str::YmixReadyToGoLive))
    }
}

impl Render for MyStationsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let bar = self.bar(tones, cx);
        let mine = self.mine.read(cx);
        let (items, failure) = (mine.items().map(<[_]>::to_vec), mine.failure().map(str::to_owned));
        let content: AnyElement = if self.account_id.is_none() {
            self.signed_out(tones, cx).into_any_element()
        } else if items.is_none()
            && let Some(failure) = failure
        {
            let retry = retry_text_button("ymix-mine-retry", tones).on_click(cx.listener(|view, _, _, cx| {
                view.refresh(cx);
            }));
            list_message("ymix-mine-failure", failure, Some(self.focus.button(STOP_RETRY, retry, cx)), tones)
                .into_any_element()
        } else if let Some(items) = items {
            let view = MineView::new(&items);
            match self.layout() {
                StationListLayout::Phone => self.phone(&view, tones, window, cx),
                StationListLayout::TabletLandscape => self.landscape(&view, tones, window, cx),
                StationListLayout::TabletPortrait => self.portrait(&view, tones, window, cx),
            }
            .into_any_element()
        } else {
            div().size_full().flex().items_center().justify_center().child(list_spinner(tones)).into_any_element()
        };
        let measured = self.size.clone();
        let view = cx.entity().downgrade();
        v_flex().size_full().bg(tones.surface).line_height(relative(NATURAL_LINE)).child(bar).child(
            div().relative().flex_1().min_h_0().w_full().child(content).child(
                canvas(
                    move |bounds, window, _| {
                        let size =
                            (rail_stable_width(f32::from(bounds.size.width), window), f32::from(bounds.size.height));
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
