//! Create or edit a station (ST-create*.dc.html; the JVM `StationEditorScreen`): title, country and playlist, then Go
//! live, or Save while it is on air. The edits are a working copy ([`StationEditor`]) until saved; leaving with unsaved
//! ones asks first. Add videos is a page on a phone and a dialog on a tablet (ST-add*.dc.html).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{Disableable, Icon, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Map;
use ym_common::log::Logger;
use ym_i18n::{Plural, Str, plural, t, tf};
use ym_ymix::{YmixError, YmixRefusal, YmixStationOffReason};
use ym_ymusic_account::YmusicAccounts;

use crate::a11y::{FocusList, heading, label, list_item};
use crate::action_icon::{HIT, action_icon, auto_mirrored, chip, sized_action_icon};
use crate::assets::MaterialIcon;
use crate::elevated_dialog::{DEFAULT_WIDTH, ROW_HORIZONTAL, bar_button, button_bar, chrome, press, title_bar};
use crate::graph::AppGraph;
use crate::lazy_rows::LazyRows;
use crate::playlist_download::videos_loaded_chip;
use crate::reorder::{Reorder, ReorderEvent, lift};
use crate::spinner::{BusyButton, Spinner};
use crate::ymix_station_add_videos::{AddMode, AddVideosState, AddVideosView};
use crate::ymix_station_convert::{StationDraft, StationOrigin, StationVideos};
use crate::ymix_station_creator_parts::{
    ButtonLabel, ConfirmText, CountryPickerDialog, FIELD_CORNER, FIELD_HEIGHT, GoLiveDialog, GoLiveShown,
    LANDSCAPE_FORM_SHARE, LINE_ICON, MeasuredWidth, NOTE_ICON_DROP, OnPress, PORTRAIT_DRAFT_WIDTH,
    PORTRAIT_PRIMARY_WIDTH, PRIMARY_HEIGHT, PairButton, ROUND_BUTTON, ROW_THUMB_WIDTH, StationConfirmDialog,
    accent_pill, accent_pill_at, accent_pill_chrome, accent_pill_label, bold_part, button_pair, creator_label,
    dismissed, length_and_channel, length_label, on_view, outlined_pill_at, outlined_pill_chrome, outlined_pill_label,
    pressable, shared_widths, video_flags, video_lines,
};
use crate::ymix_station_editor::{
    DraftVideo, MAX_TITLE, MAX_VIDEOS, MIN_LIVE_VIDEOS, MyStations, StationEditor, code_point_count, no_refusal,
    station_call,
};
use crate::ymix_station_parts::{
    CARD_CORNER, CARD_GAP, CARD_PADDING, CHIP_ICON, MARGIN_EXPANDED, PANEL_CORNER, SMALL_THUMB_CORNER,
    StationListLayout, cant_play_ink, cant_play_note_ink, cant_play_soft, country_badge, list_message, list_spinner,
    rail_stable_width, retry_text_button, station_list_layout, tabular, wide_video_thumb,
};
use crate::ymix_stations::YmixStationsView;
use crate::ymix_view::{NATURAL_LINE, Tones, YmixVoting, say, weighted};

/// The editor's dialogs that its calls close again (the JVM `EditorDialog`, whose `Country` closes itself on a pick).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EditorDialog {
    GoLive,
    Stop,
    Delete,
    Discard,
}

/// The footer's button: Go live while the station is off air (or new), Save while it is on air; beside it, Save draft
/// (`draft`) while a new station is too short to go live (the JVM `EditorPrimary`).
struct EditorPrimary {
    label: &'static str,
    enabled: bool,
    on_air: bool,
    draft: Option<DraftSave>,
    /// The bought tickets going live takes; `None` while not known.
    live_cost: Option<i32>,
    /// The editor's call is on its way.
    busy: bool,
}

/// Save draft for a new station that needs `need` more videos to go live (the JVM `DraftSave`).
struct DraftSave {
    need: usize,
    enabled: bool,
}

impl EditorPrimary {
    fn icon(&self) -> Option<MaterialIcon> {
        (!self.on_air).then_some(MaterialIcon::SensorsOutlined)
    }
}

/// Over Go live: what going live takes, `live_cost` bought tickets or nothing; nothing shown while it isn't known (the
/// JVM `GoingLiveNote`).
fn going_live_note(live_cost: Option<i32>, tones: Tones) -> Option<Div> {
    let paid = live_cost? > 0;
    let (icon, text) = if paid {
        (MaterialIcon::ConfirmationNumberOutlined, Str::YmixGoingLiveTicket)
    } else {
        (MaterialIcon::SensorsOutlined, Str::YmixGoingLiveFree)
    };
    Some(
        h_flex()
            .gap_2()
            .items_center()
            .child(Icon::new(icon).size(px(LINE_ICON - 2.)).text_color(tones.ink_soft))
            .child(label("ymix-editor-going-live", t(text)).min_w_0().text_size(px(13.)).text_color(tones.ink_soft)),
    )
}

fn editor_primary(editor: &StationEditor, live_cost: Option<i32>) -> EditorPrimary {
    let mine = editor.mine();
    let on_air = mine.is_some_and(|mine| mine.station.on_air);
    if on_air {
        return EditorPrimary {
            label: t(Str::DialogSave),
            enabled: editor.dirty() && editor.can_save(),
            on_air: true,
            draft: None,
            live_cost: None,
            busy: editor.busy(),
        };
    }
    let ready = editor.title_valid() && editor.playable_count() >= MIN_LIVE_VIDEOS && !editor.busy();
    EditorPrimary {
        label: t(Str::YmixGoLive),
        enabled: ready && mine.and_then(|mine| mine.off_reason) != Some(YmixStationOffReason::Admin),
        on_air: false,
        draft: editor
            .draft_only()
            .then(|| DraftSave { need: MIN_LIVE_VIDEOS - editor.playable_count(), enabled: editor.can_save() }),
        live_cost,
        busy: editor.busy(),
    }
}

/// A new station's Made from note, with its `chips`, and, while it is too short to go live, the draft rule (the JVM
/// `MadeNotes`).
fn made_notes(editor: &StationEditor, chips: Option<Div>, tones: Tones, cx: &App) -> Vec<Div> {
    let made = editor.made().map(|draft| made_from_note(draft, chips, tones));
    let rule = editor.draft_only().then(|| draft_rule(editor, cx));
    made.into_iter().chain(rule).collect()
}

/// Where a new station's videos came from, how many it took in that order, and what was left out. From a YouTube
/// playlist, `chips` (`StationEditorView::read_chips`) under the first line (the JVM `MadeFromNote`).
fn made_from_note(draft: &StationDraft, chips: Option<Div>, tones: Tones) -> Div {
    let from = match &draft.origin {
        StationOrigin::Playlist(name) => name.clone(),
        StationOrigin::Queue => t(Str::YmixMadeFromQueue).to_owned(),
    };
    let taken = draft.videos.videos.len();
    let order = match draft.origin {
        StationOrigin::Playlist(_) => plural(Plural::YmixMadePlaylistOrder, taken as i64, &[&taken]),
        StationOrigin::Queue => plural(Plural::YmixMadeQueueOrder, taken as i64, &[&taken]),
    };
    let made_from = tf(Str::YmixMadeFrom, &[&from]);
    let left_out = left_out_text(&draft.videos).map(|parts| {
        let line = tf(Str::YmixLeftOut, &[&parts]);
        note_line("ymix-editor-left-out", MaterialIcon::RemoveCircleOutlineOutlined, tones.ink_muted, line, tones)
    });
    v_flex()
        .w_full()
        .rounded(px(CARD_CORNER - 2.))
        .bg(tones.surface_dim)
        .border_1()
        .border_color(tones.divider)
        .px(px(14.))
        .py(px(CARD_GAP))
        .gap(px(6.))
        .child(
            div()
                .id("ymix-editor-made-from")
                .role(Role::Label)
                .aria_value(SharedString::from(made_from.clone()))
                .text_size(px(13.))
                .text_color(tones.ink_soft)
                .child(bold_part(made_from, &from, tones)),
        )
        .children(chips)
        .child(note_line("ymix-editor-made-order", MaterialIcon::Check, tones.accent_ink, order, tones))
        .children(left_out)
}

fn note_line(id: &'static str, icon: MaterialIcon, tint: Hsla, text: String, tones: Tones) -> Div {
    h_flex()
        .gap_2()
        .items_start()
        .child(Icon::new(icon).mt(px(NOTE_ICON_DROP)).size(px(CHIP_ICON)).text_color(tint))
        .child(label(id, text).min_w_0().text_size(px(13.)).line_height(px(18.)).text_color(tones.ink))
}

/// "2 live streams, and 440 videos past the 200 limit": what a new station left out, `None` when nothing (the JVM
/// `leftOutText`).
fn left_out_text(videos: &StationVideos) -> Option<String> {
    let count = |count: usize| count as i64;
    let parts: Vec<String> = [
        (videos.live > 0).then(|| plural(Plural::YmixLeftOutLive, count(videos.live), &[&videos.live])),
        (videos.past_limit > 0).then(|| {
            plural(Plural::YmixLeftOutPastLimit, count(videos.past_limit), &[&videos.past_limit, &MAX_VIDEOS])
        }),
        (videos.not_youtube > 0)
            .then(|| plural(Plural::YmixLeftOutNotYoutube, count(videos.not_youtube), &[&videos.not_youtube])),
    ]
    .into_iter()
    .flatten()
    .collect();
    match parts.as_slice() {
        [] => None,
        [only] => Some(only.clone()),
        [first, second] => Some(tf(Str::YmixListTwo, &[first, second])),
        [first, second, third, ..] => Some(tf(Str::YmixListThree, &[first, second, third])),
    }
}

/// A new station under 15 videos goes live once it has them; until then it saves as a draft (the JVM `DraftRule`).
fn draft_rule(editor: &StationEditor, cx: &App) -> Div {
    let need = MIN_LIVE_VIDEOS - editor.playable_count();
    let text = plural(Plural::YmixDraftRule, need as i64, &[&MIN_LIVE_VIDEOS, &need]);
    h_flex()
        .w_full()
        .items_start()
        .rounded(px(CARD_CORNER - 2.))
        .bg(cant_play_soft(cx))
        .px(px(14.))
        .py(px(CARD_GAP))
        .gap(px(CARD_PADDING))
        .child(
            Icon::new(MaterialIcon::InfoOutlined)
                .mt(px(NOTE_ICON_DROP))
                .size(px(LINE_ICON))
                .text_color(cant_play_ink(cx)),
        )
        .child(
            label("ymix-editor-draft-rule", text)
                .flex_1()
                .min_w_0()
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(cant_play_note_ink(cx)),
        )
}

/// The caller's country, read when the picker opens.
pub(crate) type Yours = Rc<dyn Fn(&App) -> Option<String>>;

const BAR_BACK: usize = 0;
const BAR_SAVE: usize = 1;
const BAR_MORE: usize = 2;
const FORM_TITLE: usize = 0;
const FORM_COUNTRY: usize = 1;
const FORM_ADD: usize = 2;
const FORM_SHUFFLE: usize = 3;
const FORM_PRIMARY: usize = 4;
const FORM_RETRY: usize = 5;
const FORM_DRAFT: usize = 6;
const FORM_LOAD_MORE: usize = 7;
const ROW_ESTIMATE: f32 = 52.;
/// Tablet portrait: the title field's width to the country field's.
const PORTRAIT_TITLE_SHARE: f32 = 1.6;

/// A station's editor page: one per [`StationEditor`], made while its page shows.
pub(crate) struct StationEditorView {
    editor: Entity<StationEditor>,
    /// The section, for the page changes a call ends in (the JVM `YmixStationsUi`).
    ui: WeakEntity<YmixStationsView>,
    mine: Entity<MyStations>,
    voting: YmixVoting,
    /// The caller's country, first in the country picker.
    yours: Yours,
    /// The section's signed-in account ([`YmixStationsView::account_id`]) as last seen.
    account_id: Option<i64>,
    log: Logger,
    adder: Entity<AddVideosState>,
    adding: bool,
    /// Phone: Add videos as the page, while `adding`.
    add_page: Option<Entity<AddVideosView>>,
    /// Tablets: the Add videos dialog is open.
    add_dialog_open: bool,
    dialog: Option<EditorDialog>,
    title_input: Entity<InputState>,
    window: AnyWindowHandle,
    /// The area under the bar as last laid out, for the layout.
    size: Rc<Cell<(f32, f32)>>,
    bar_focus: FocusList,
    focus: FocusList,
    rows_focus: FocusList,
    scroll: ScrollHandle,
    rows: LazyRows,
    reorder: Reorder,
    /// The playlist heading's width, for Add videos and Shuffle.
    header_room: MeasuredWidth,
    /// Save draft and Go live's width on a phone and in landscape.
    draft_room: MeasuredWidth,
    _subscriptions: Vec<Subscription>,
}

impl StationEditorView {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        editor: Entity<StationEditor>,
        ui: WeakEntity<YmixStationsView>,
        mine: Entity<MyStations>,
        (accounts, account_id): (Arc<YmusicAccounts>, Option<i64>),
        voting: YmixVoting,
        yours: Yours,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let graph_log = cx.global::<AppGraph>().log.clone();
        let log = match editor.read(cx).station_id() {
            Some(id) => {
                let mut props = Map::new();
                props.insert("station".into(), id.into());
                graph_log.fork_with("ymix-station-editor", props)
            }
            None => graph_log.fork("ymix-station-editor"),
        };
        crate::ymusic_account_dialog::follow(accounts.subscribe(), cx, |_: &mut Self, _, cx| cx.notify());
        let title = editor.read(cx).title().to_owned();
        let title_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t(Str::YmixStationTitlePlaceholder)).default_value(title)
        });
        let adder = cx.new(|cx| AddVideosState::new(editor.clone(), log.clone(), window, cx));
        let mut subscriptions = vec![
            cx.subscribe_in(&title_input, window, |view, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let typed = input.read(cx).value().to_string();
                    let kept = view.editor.update(cx, |editor, cx| editor.type_title(&typed, cx).to_owned());
                    if kept != typed {
                        input.update(cx, |input, cx| input.set_value(kept, window, cx));
                    }
                }
            }),
            cx.observe_in(&editor, window, |view, editor, window, cx| {
                let title = editor.read(cx).title().to_owned();
                if view.title_input.read(cx).value() != title.as_str() {
                    view.title_input.update(cx, |input, cx| input.set_value(title, window, cx));
                }
                cx.notify();
            }),
            cx.observe(&mine, |_, _, cx| cx.notify()),
        ];
        if let Some(section) = ui.upgrade() {
            subscriptions.push(cx.observe(&section, |view: &mut Self, section, cx| {
                let account_id = section.read(cx).account_id();
                if account_id != view.account_id {
                    view.account_id = account_id;
                    view.read_new_live_cost(cx);
                }
            }));
        }
        let viewport = window.viewport_size();
        let scroll = ScrollHandle::new();
        let view = Self {
            editor,
            ui,
            mine,
            voting,
            yours,
            account_id,
            log,
            adder,
            adding: false,
            add_page: None,
            add_dialog_open: false,
            dialog: None,
            title_input,
            window: window.window_handle(),
            size: Rc::new(Cell::new((f32::from(viewport.width), f32::from(viewport.height)))),
            bar_focus: FocusList::new(None),
            focus: FocusList::new(None),
            rows_focus: FocusList::new(Some(scroll.clone())),
            rows: LazyRows::new(scroll.clone(), ROW_ESTIMATE),
            reorder: Reorder::new(scroll.clone()),
            scroll,
            header_room: MeasuredWidth::default(),
            draft_room: MeasuredWidth::default(),
            _subscriptions: subscriptions,
        };
        view.read_new_live_cost(cx);
        view
    }

    pub(crate) fn editor(&self) -> &Entity<StationEditor> {
        &self.editor
    }

    /// A new station's Go live says what it takes once My stations read it for the signed-in account.
    fn read_new_live_cost(&self, cx: &mut App) {
        if self.account_id.is_some() && self.editor.read(cx).is_new() && self.mine.read(cx).new_live_cost().is_none() {
            self.mine.update(cx, |mine, cx| mine.refresh(cx));
        }
    }

    /// The bought tickets going live takes for this station now; `None` while not known.
    fn live_cost(&self, cx: &App) -> Option<i32> {
        let editor = self.editor.read(cx);
        self.mine.read(cx).live_cost(editor.station_id()).or_else(|| editor.mine().map(|mine| mine.live_cost))
    }

    fn layout(&self) -> StationListLayout {
        let (width, height) = self.size.get();
        station_list_layout(width, height)
    }

    /// Esc: an open playlist of Add videos closes, then Add videos, then unsaved edits ask first; true when it did.
    pub(crate) fn back(&mut self, cx: &mut Context<Self>) -> bool {
        if self.adding {
            if self.layout() == StationListLayout::Phone && self.adder.update(cx, |adder, cx| adder.close_playlist(cx))
            {
                return true;
            }
            self.end_adding(cx);
            return true;
        }
        if self.editor.read(cx).dirty() {
            self.in_window(cx, |view, window, cx| view.ask(EditorDialog::Discard, window, cx));
            return true;
        }
        false
    }

    /// Runs `act` with the window, after the update `cx` is in.
    fn in_window(
        &self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let (handle, view) = (self.window, cx.entity().downgrade());
        cx.defer(move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    view.update(cx, |view, cx| act(view, window, cx)).ok();
                })
                .ok();
        });
    }

    fn end_adding(&mut self, cx: &mut Context<Self>) {
        self.adding = false;
        if std::mem::take(&mut self.add_dialog_open) {
            self.in_window(cx, |_, window, cx| window.close_dialog(cx));
        }
        cx.notify();
    }

    /// The back arrow: unsaved edits ask first.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.read(cx).dirty() {
            self.ask(EditorDialog::Discard, window, cx);
        } else {
            self.close_page(cx);
        }
    }

    /// The page goes, after the update `cx` is in: the section drops this view with it.
    fn close_page(&self, cx: &mut App) {
        let (ui, editor) = (self.ui.clone(), self.editor.clone());
        cx.defer(move |cx| {
            ui.update(cx, |ui, cx| ui.close_editor(&editor, cx)).ok();
        });
    }

    /// Signed in to the ymusic account, else the account opens.
    fn signed_in(&self, window: &mut Window, cx: &mut App) -> bool {
        let signed_in = self.voting.signed_in();
        if !signed_in {
            self.voting.show_account(window, cx);
        }
        signed_in
    }

    /// Closes `view`'s dialog, when one of its own is open.
    fn close_dialog(view: &WeakEntity<Self>, window: &mut Window, cx: &mut App) {
        let open = view.update(cx, |view, _| view.dialog.take().is_some()).unwrap_or(false);
        if open {
            window.close_dialog(cx);
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.signed_in(window, cx) {
            return;
        }
        let (editor, log, mine, ui) = (self.editor.clone(), self.log.clone(), self.mine.clone(), self.ui.clone());
        let view = cx.weak_entity();
        StationEditor::run(&self.editor.clone(), window, cx, async move |cx| {
            let Some(result) = StationEditor::save(&editor, cx).await else { return };
            if station_call(result, &log, "station save", no_refusal, cx).is_none() {
                return;
            }
            cx.update(|window, cx| Self::close_dialog(&view, window, cx)).ok();
            say(cx, t(Str::YmixStationSaved).to_owned());
            cx.update(|_, cx| {
                mine.update(cx, |mine, cx| mine.refresh(cx));
                ui.update(cx, |ui, cx| ui.close_editor(&editor, cx)).ok();
            })
            .ok();
        });
    }

    /// Reads what going live takes now, saves what isn't, then asks Go live?. A station that takes a ticket the account
    /// doesn't hold opens the ticket store instead ([`YmixVoting::can_ask_go_live`]), and nothing is saved.
    fn ask_go_live(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.signed_in(window, cx) {
            return;
        }
        let (editor, log, mine, voting) =
            (self.editor.clone(), self.log.clone(), self.mine.clone(), self.voting.clone());
        let view = cx.weak_entity();
        StationEditor::run(&self.editor.clone(), window, cx, async move |cx| {
            let station_id = editor.read_with(cx, |editor, _| editor.station_id().map(str::to_owned));
            let Some(result) = voting.can_ask_go_live(&mine, station_id, cx).await else { return };
            if station_call(result, &log, "station live cost", no_refusal, cx) != Some(true) {
                return;
            }
            if editor.read_with(cx, |editor, _| editor.is_new() || editor.dirty() || editor.mine().is_none()) {
                let Some(result) = StationEditor::save(&editor, cx).await else { return };
                let saved = result.and_then(|()| match editor.read_with(cx, |editor, _| editor.mine().is_some()) {
                    true => Ok(()),
                    false => Err(YmixError::Precondition("the station is not among the account's stations")),
                });
                if station_call(saved, &log, "station save", no_refusal, cx).is_none() {
                    return;
                }
                cx.update(|_, cx| mine.update(cx, |mine, cx| mine.refresh(cx))).ok();
            }
            cx.update(|window, cx| {
                view.update(cx, |view, cx| view.ask(EditorDialog::GoLive, window, cx)).ok();
            })
            .ok();
        });
    }

    fn go_live(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.editor.read(cx).trimmed_title().to_owned();
        let (editor, log, mine, ui) = (self.editor.clone(), self.log.clone(), self.mine.clone(), self.ui.clone());
        let (view, voting) = (cx.weak_entity(), self.voting.clone());
        StationEditor::run(&self.editor.clone(), window, cx, async move |cx| {
            let out_of_tickets = {
                let view = view.clone();
                move |refusal: &YmixRefusal, window: &mut Window, cx: &mut App| {
                    let refused = voting.go_live_refused(refusal, window, cx);
                    if refused {
                        Self::close_dialog(&view, window, cx);
                    }
                    refused
                }
            };
            let Some(result) = StationEditor::go_live(&editor, cx).await else { return };
            let Some(live) = station_call(result, &log, "station go live", out_of_tickets, cx) else { return };
            cx.update(|window, cx| {
                Self::close_dialog(&view, window, cx);
                let (station_id, seed) = (live.station.id.clone(), live.station.clone());
                mine.update(cx, |mine, cx| mine.on_air_changed(live, cx));
                window.push_notification(tf(Str::YmixOnAirNow, &[&title]), cx);
                ui.update(cx, |ui, cx| ui.replace_with_station(&editor, &station_id, Some(seed), cx)).ok();
            })
            .ok();
        });
    }

    fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.editor.read(cx).trimmed_title().to_owned();
        let (editor, log, mine, view) = (self.editor.clone(), self.log.clone(), self.mine.clone(), cx.weak_entity());
        StationEditor::run(&self.editor.clone(), window, cx, async move |cx| {
            let Some(result) = StationEditor::stop(&editor, cx).await else { return };
            let Some(stopped) = station_call(result, &log, "station stop", no_refusal, cx) else { return };
            cx.update(|window, cx| {
                mine.update(cx, |mine, cx| mine.on_air_changed(stopped, cx));
                Self::close_dialog(&view, window, cx);
                window.push_notification(tf(Str::YmixStopped, &[&title]), cx);
            })
            .ok();
        });
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let station_id = self.editor.read(cx).station_id().map(str::to_owned);
        let (editor, log, mine, ui) = (self.editor.clone(), self.log.clone(), self.mine.clone(), self.ui.clone());
        let view = cx.weak_entity();
        StationEditor::run(&self.editor.clone(), window, cx, async move |cx| {
            let Some(result) = StationEditor::delete(&editor, cx).await else { return };
            if station_call(result, &log, "station delete", no_refusal, cx).is_none() {
                return;
            }
            cx.update(|window, cx| {
                Self::close_dialog(&view, window, cx);
                match &station_id {
                    Some(id) => {
                        mine.update(cx, |mine, cx| mine.drop(id, cx));
                        ui.update(cx, |ui, cx| ui.close_station(id, cx)).ok();
                    }
                    None => {
                        ui.update(cx, |ui, cx| ui.close_editor(&editor, cx)).ok();
                    }
                }
                window.push_notification(t(Str::YmixDeleted), cx);
            })
            .ok();
        });
    }

    /// The next page of the playlist a new station was made from, beside the editor's other calls (the JVM
    /// `EditorActions.loadMore`).
    fn load_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (editor, log) = (self.editor.clone(), self.log.clone());
        window
            .spawn(cx, async move |cx| {
                let Some(Err(error)) = StationEditor::load_more(&editor, cx).await else { return };
                error.log(&log, "ymix: station load more failed");
                say(cx, error.text());
            })
            .detach();
    }

    /// Opens `dialog`, the one at a time.
    fn ask(&mut self, dialog: EditorDialog, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.take().is_some() {
            window.close_dialog(cx);
        }
        let view = cx.weak_entity();
        let dismiss: OnPress = {
            let view = view.clone();
            Rc::new(move |_, cx| {
                view.update(cx, |view, _| {
                    if view.dialog == Some(dialog) {
                        view.dialog = None;
                    }
                })
                .ok();
            })
        };
        let editor = self.editor.clone();
        let busy: Rc<dyn Fn(&App) -> bool> = {
            let editor = editor.clone();
            Rc::new(move |cx| editor.read(cx).busy())
        };
        let watch_editor = |cx: &mut Context<StationConfirmDialog>| vec![cx.observe(&editor, |_, _, cx| cx.notify())];
        let title = editor.read(cx).trimmed_title().to_owned();
        match dialog {
            EditorDialog::GoLive => {
                if editor.read(cx).mine().is_none() {
                    return;
                }
                let source = {
                    let view = view.clone();
                    Rc::new(move |cx: &App| {
                        let view = view.upgrade()?;
                        let view = view.read(cx);
                        let shown = view.editor.read(cx);
                        Some(GoLiveShown {
                            title: shown.trimmed_title().to_owned(),
                            live_cost: view.live_cost(cx).unwrap_or(0),
                            tickets: view.voting.room().me().map(|me| me.paid_tickets),
                            busy: shown.busy(),
                        })
                    })
                };
                let confirm = on_view(cx, |view: &mut Self, window, cx| view.go_live(window, cx));
                let (mine, room) = (self.mine.clone(), self.voting.room().clone());
                let watch = move |cx: &mut Context<GoLiveDialog>| {
                    crate::ymusic_account_dialog::follow(room.subscribe_me(), cx, |_, _, cx| cx.notify());
                    vec![cx.observe(&editor, |_, _, cx| cx.notify()), cx.observe(&mine, |_, _, cx| cx.notify())]
                };
                self.dialog = Some(dialog);
                GoLiveDialog::open(source, confirm, dismiss, watch, window, cx);
            }
            EditorDialog::Stop => {
                let text = ConfirmText {
                    title: t(Str::YmixStopTitle).to_owned(),
                    body: tf(Str::YmixStopBody, &[&title]),
                    bold: title,
                    confirm: t(Str::YmixStop).to_owned(),
                    cancel: t(Str::DialogCancel).to_owned(),
                };
                let confirm = on_view(cx, |view: &mut Self, window, cx| view.stop(window, cx));
                self.dialog = Some(dialog);
                StationConfirmDialog::open(text, busy, confirm, dismiss, watch_editor, window, cx);
            }
            EditorDialog::Delete => {
                let text = ConfirmText {
                    title: t(Str::YmixDeleteTitle).to_owned(),
                    body: tf(Str::YmixDeleteBody, &[&title]),
                    bold: title,
                    confirm: t(Str::YmixDelete).to_owned(),
                    cancel: t(Str::DialogCancel).to_owned(),
                };
                let confirm = on_view(cx, |view: &mut Self, window, cx| view.delete(window, cx));
                self.dialog = Some(dialog);
                StationConfirmDialog::open(text, busy, confirm, dismiss, watch_editor, window, cx);
            }
            EditorDialog::Discard => {
                let save = on_view(cx, |view: &mut Self, window, cx| {
                    if !view.voting.signed_in() && view.dialog.take().is_some() {
                        window.close_dialog(cx);
                    }
                    view.save(window, cx);
                });
                let discard = on_view(cx, |view: &mut Self, window, cx| {
                    if view.dialog.take().is_some() {
                        window.close_dialog(cx);
                    }
                    view.close_page(cx);
                });
                self.dialog = Some(dialog);
                DiscardDialog::open(editor, save, discard, dismiss, window, cx);
            }
        }
    }

    fn choose_country(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor.clone();
        let selected = editor.read(cx).country.clone();
        let voting = self.voting.clone();
        let pick = Rc::new(move |country: String, _: &mut Window, cx: &mut App| {
            editor.update(cx, |editor, cx| editor.set_country(Some(country), cx));
        });
        CountryPickerDialog::open(
            selected,
            (self.yours)(cx),
            move |code| voting.room_name(Some(code)),
            pick,
            window,
            cx,
        );
    }

    /// Row `index` moves a step with the keyboard, keeping focus.
    fn shift(&mut self, index: usize, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let target = if down { index + 1 } else { index.wrapping_sub(1) };
        if target >= self.editor.read(cx).videos().len() {
            return;
        }
        self.reorder.moved(index, target, cx);
        self.editor.update(cx, |editor, cx| editor.move_video(index, target, cx));
        let handle = self.rows_focus.handle(target, cx);
        window.focus(&handle, cx);
    }
}

impl StationEditorView {
    /// Back, the page's name, then Save draft (new) or Save (off air), and the station's menu once it exists (the JVM
    /// `EditorBar`).
    fn bar(&self, signed_in: bool, tones: Tones, cx: &mut Context<Self>) -> Div {
        let editor = self.editor.read(cx);
        let back = action_icon("ymix-editor-back", auto_mirrored(MaterialIcon::ArrowBack), t(Str::CdBack))
            .on_click(cx.listener(|view, _, window, cx| view.leave(window, cx)));
        let name = t(if editor.is_new() { Str::YmixNewStation } else { Str::YmixEditStation });
        let on_air = editor.mine().is_some_and(|mine| mine.station.on_air);
        let save = (!on_air && editor.loaded() && !editor.draft_only()).then(|| {
            let enabled = editor.can_save() && (editor.dirty() || editor.is_new());
            let text = save_label(editor);
            let ink = if enabled { tones.accent_ink } else { tones.ink_faint };
            let button = Button::new("ymix-editor-save")
                .ghost()
                .rounded_full()
                .h(px(HIT))
                .px_3()
                .disabled(!enabled)
                .accessibility_label(text)
                .child(div().whitespace_nowrap().text_size(px(15.)).font_bold().text_color(ink).child(text))
                .on_click(cx.listener(|view, _, window, cx| view.save(window, cx)));
            self.bar_focus.button(BAR_SAVE, button, cx)
        });
        let more = (!editor.is_new() && signed_in).then(|| {
            let view = cx.weak_entity();
            let refusal = tones.refusal_ink;
            let button = action_icon("ymix-editor-more", MaterialIcon::MoreVert, t(Str::CdMore))
                .track_focus(&self.bar_focus.handle(BAR_MORE, cx))
                .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                    if on_air {
                        let view = view.clone();
                        menu = menu.item(PopupMenuItem::new(t(Str::YmixStopStation)).on_click(move |_, window, cx| {
                            view.update(cx, |view, cx| view.ask(EditorDialog::Stop, window, cx)).ok();
                        }));
                    }
                    let delete =
                        move |_: &mut Window, _: &mut App| div().text_color(refusal).child(t(Str::YmixDeleteStation));
                    let view = view.clone();
                    menu.item(PopupMenuItem::element(delete).on_click(move |_, window, cx| {
                        view.update(cx, |view, cx| view.ask(EditorDialog::Delete, window, cx)).ok();
                    }))
                });
            self.bar_focus.wrap(BAR_MORE, button, cx)
        });
        crate::shell::top_bar(cx)
            .child(self.bar_focus.button(BAR_BACK, back, cx))
            .child(
                heading("ymix-editor-title", 1, name)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(17.))
                    .font_bold()
                    .text_color(tones.ink),
            )
            .children(save)
            .children(more)
    }

    /// Phone, adding: × and the page's name.
    fn add_bar(&self, tones: Tones, cx: &mut Context<Self>) -> Div {
        let close = action_icon("ymix-add-page-close", MaterialIcon::Close, t(Str::CdClose))
            .on_click(cx.listener(|view, _, _, cx| view.end_adding(cx)));
        crate::shell::top_bar(cx).child(self.bar_focus.button(BAR_BACK, close, cx)).child(
            heading("ymix-add-page-title", 1, t(Str::YmixAddVideos))
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(17.))
                .font_bold()
                .text_color(tones.ink),
        )
    }

    /// The boards' field ground.
    fn field_box(tones: Tones) -> Div {
        h_flex()
            .w_full()
            .h(px(FIELD_HEIGHT))
            .rounded(px(FIELD_CORNER))
            .bg(tones.field_pill)
            .border_1()
            .border_color(tones.divider)
            .items_center()
    }

    /// "TITLE", the field with its "16/60", and what a title is for (the JVM `TitleField`).
    fn title_field(&self, tones: Tones, cx: &mut Context<Self>) -> Div {
        let count = code_point_count(self.editor.read(cx).title());
        let field = Self::field_box(tones)
            .px(px(14.))
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(15.))
                    .text_color(tones.ink_strong)
                    .child(Input::new(&self.title_input).appearance(false).px_0().py_0()),
            )
            .child(
                div()
                    .layout_direction(LayoutDirection::Ltr)
                    .flex_shrink_0()
                    .text_size(px(13.))
                    .text_color(tones.ink_faint)
                    .font_features(tabular())
                    .child(format!("{count}/{MAX_TITLE}")),
            );
        v_flex()
            .w_full()
            .gap_2()
            .child(creator_label("ymix-editor-title-label", t(Str::YmixStationTitleLabel), tones))
            .child(self.focus.field(FORM_TITLE, &self.title_input.focus_handle(cx), field, cx).w_full())
            .child(
                label("ymix-editor-title-hint", t(Str::YmixStationTitleHint))
                    .text_size(px(13.))
                    .text_color(tones.ink_soft),
            )
    }

    /// "COUNTRY · OPTIONAL": the country chosen with its badge and a clear button, or the way to choose one (the JVM
    /// `CountryField`).
    fn country_field(&self, tones: Tones, cx: &mut Context<Self>) -> Div {
        let country = self.editor.read(cx).country.clone();
        let name = country.as_deref().map(|code| self.voting.room_name(Some(code)));
        let field = Self::field_box(tones)
            .id("ymix-editor-country")
            .role(Role::Button)
            .aria_label(match &name {
                Some(name) => format!("{}, {name}", t(Str::YmixStationCountryLabel)),
                None => t(Str::YmixChooseCountry).to_owned(),
            })
            .pl(px(14.))
            .pr_1()
            .gap(px(10.))
            .map(|field| match (&country, name) {
                (Some(code), Some(name)) => {
                    let clear = sized_action_icon(
                        "ymix-editor-clear-country",
                        Icon::new(MaterialIcon::Close).text_color(tones.ink_muted),
                        t(Str::YmixCdClearCountry),
                        LINE_ICON,
                        HIT,
                    )
                    .on_click(cx.listener(|view, _, _, cx| {
                        cx.stop_propagation();
                        view.editor.update(cx, |editor, cx| editor.set_country(None, cx));
                    }));
                    field
                        .child(country_badge(code, tones, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(15.))
                                .text_color(tones.ink_strong)
                                .child(name),
                        )
                        .child(self.focus.trailing_stop(FORM_COUNTRY, 0, clear, cx))
                }
                _ => field
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(15.))
                            .text_color(tones.ink_faint)
                            .child(t(Str::YmixChooseCountry)),
                    )
                    .child(div().pr_2().child(
                        Icon::new(MaterialIcon::ExpandMore).size(px(LINE_ICON + 2.)).text_color(tones.ink_muted),
                    )),
            });
        let on_press = on_view(cx, |view: &mut Self, window, cx| view.choose_country(window, cx));
        v_flex()
            .w_full()
            .gap_2()
            .child(creator_label("ymix-editor-country-label", t(Str::YmixStationCountryLabel), tones))
            .child(pressable(self.focus.item(FORM_COUNTRY, field, cx), true, on_press))
    }

    /// From a YouTube playlist, how many of its videos were read, then Load more for its next page while the station has
    /// room (the JVM `MadeFromNote`'s chips); `None` for a draft from the Library or the queue.
    fn read_chips(&self, cx: &mut Context<Self>) -> Option<Div> {
        let editor = self.editor.read(cx);
        let read = editor.made()?.read?;
        let (can_load_more, loading) = (editor.can_load_more(), editor.loading_more());
        let load_more = can_load_more.then(|| {
            let button = chip(Button::new("ymix-editor-load-more"))
                .primary()
                .label(t(Str::PlaylistLoadMore))
                .busy(loading)
                .on_click(cx.listener(|view, _, window, cx| view.load_more(window, cx)));
            self.focus.button(FORM_LOAD_MORE, button, cx)
        });
        Some(
            h_flex()
                .gap_2()
                .items_center()
                .child(videos_loaded_chip("ymix-editor-videos-loaded", read, cx))
                .children(load_more),
        )
    }

    /// "✓ 16 videos · 1 h 04 min", or how many more it needs to go live (the JVM `PlaylistStatus`).
    fn playlist_status(&self, tones: Tones, cx: &mut Context<Self>) -> Div {
        let editor = self.editor.read(cx);
        let count = editor.videos().len() as i64;
        let need = MIN_LIVE_VIDEOS.saturating_sub(editor.playable_count()) as i64;
        let total = editor.total_ms();
        let counted =
            [Some(plural(Plural::YmixVideoCount, count, &[&count])), (total > 0).then(|| length_label(total))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
        let more = (need > 0).then(|| plural(Plural::YmixAddMoreToGoLive, need, &[&need]));
        let text = match &more {
            Some(more) => {
                let shown = format!("{counted} · {more}");
                let start = shown.len() - more.len();
                let style = HighlightStyle {
                    color: Some(cant_play_ink(cx)),
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                };
                StyledText::new(shown).with_highlights(vec![(start..start + more.len(), style)])
            }
            None => StyledText::new(counted),
        };
        h_flex()
            .min_w_0()
            .gap_1()
            .items_center()
            .when(more.is_none(), |row| {
                row.child(Icon::new(MaterialIcon::Check).size(px(CHIP_ICON)).text_color(tones.accent_ink))
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(tones.ink_soft)
                    .font_features(tabular())
                    .child(text),
            )
    }

    /// The playlist's heading with its status, then Add videos and Shuffle: under the heading on a phone (`stacked`),
    /// the status under the heading where the two don't fit; beside it on a tablet (the JVM `PlaylistHeader`).
    fn playlist_header(&self, stacked: bool, tones: Tones, window: &Window, cx: &mut Context<Self>) -> Div {
        let shuffles = self.editor.read(cx).videos().len() > 1;
        let status = self.playlist_status(tones, cx);
        let cx: &Context<Self> = cx;
        let on_add = on_view(cx, |view: &mut Self, _, cx| {
            view.adding = true;
            cx.notify();
        });
        let on_shuffle = on_view(cx, |view: &mut Self, _, cx| view.editor.update(cx, |editor, cx| editor.shuffle(cx)));
        let add = PairButton {
            label: outlined_pill_label(t(Str::YmixAddVideos)),
            chrome: outlined_pill_chrome(true),
            build: Box::new(move |width, size| {
                let add = outlined_pill_at(
                    "ymix-editor-add",
                    t(Str::YmixAddVideos),
                    Some(MaterialIcon::Add),
                    true,
                    false,
                    size,
                    tones,
                );
                pressable(self.focus.item(FORM_ADD, add.w(px(width)), cx), true, on_add).into_any_element()
            }),
        };
        let shuffle = PairButton {
            label: outlined_pill_label(t(Str::YmixShuffle)),
            chrome: outlined_pill_chrome(true),
            build: Box::new(move |width, size| {
                let shuffle = outlined_pill_at(
                    "ymix-editor-shuffle",
                    t(Str::YmixShuffle),
                    Some(MaterialIcon::Shuffle),
                    shuffles,
                    false,
                    size,
                    tones,
                );
                pressable(self.focus.item(FORM_SHUFFLE, shuffle.w(px(width)), cx), shuffles, on_shuffle)
                    .into_any_element()
            }),
        };
        let probe = self.header_room.probe(cx.weak_entity());
        let room = self.header_room.get();
        if stacked {
            v_flex()
                .relative()
                .w_full()
                .gap_3()
                .child(probe)
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap_y_1()
                        .child(
                            creator_label("ymix-editor-playlist-label", t(Str::YmixStationPlaylistHeading), tones)
                                .pr_2(),
                        )
                        .child(status),
                )
                .child(button_pair(add, shuffle, 10., false, room, window, cx))
        } else {
            h_flex()
                .relative()
                .w_full()
                .gap(px(10.))
                .items_center()
                .child(probe)
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(10.))
                        .items_center()
                        .child(
                            heading("ymix-editor-playlist-title", 2, t(Str::YmixStationPlaylist))
                                .flex_shrink_0()
                                .text_size(px(17.))
                                .font_bold()
                                .text_color(tones.ink_strong),
                        )
                        .child(status),
                )
                .child(button_pair(add, shuffle, 10., false, room.map(|room| room - 10.), window, cx))
        }
    }

    /// The playlist's rows, reordered by their handles or Alt+Up/Down, or what an empty one is for.
    fn playlist_rows(&self, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let videos = self.editor.read(cx).videos().to_vec();
        if videos.is_empty() {
            return label("ymix-editor-playlist-empty", t(Str::YmixPlaylistEmpty))
                .px_6()
                .py_4()
                .text_size(px(14.))
                .text_color(tones.ink_muted)
                .into_any_element();
        }
        let stops = self.rows_focus.list_stops(0..videos.len(), window, cx);
        let kept = stops.kept().into_iter().chain(self.reorder.lifted());
        let rows = self
            .rows
            .render(videos.len(), 0., kept, window, |index| self.playlist_row(index, &videos[index], tones, cx));
        let tracker = self.reorder.tracker(
            videos.len(),
            cx.listener(|view, event: &ReorderEvent, _, cx| {
                if let ReorderEvent::Moved { from, to } = *event {
                    view.editor.update(cx, |editor, cx| editor.move_video(from, to, cx));
                }
            }),
        );
        stops
            .wrap(div().id("ymix-editor-rows").w_full(), Some(t(Str::YmixStationPlaylist).into()), cx)
            .child(rows)
            .child(tracker)
            .into_any_element()
    }

    /// A playlist row: its handle, the 16:9 thumbnail, title, "channel · 3:57" and flags, then remove (the JVM
    /// `PlaylistRow`).
    fn playlist_row(&self, index: usize, video: &DraftVideo, tones: Tones, cx: &mut Context<Self>) -> AnyElement {
        let claim = &video.claim;
        let line = length_and_channel(&claim.channel, Some(claim.duration_ms));
        let handle = div()
            .id(("ymix-editor-handle", index))
            .size(px(ROUND_BUTTON + 4.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor_grab()
            .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(t(Str::CdDragToReorder)).build(window, cx))
            .child(Icon::new(MaterialIcon::DragIndicator).size(px(LINE_ICON + 2.)).text_color(tones.ink_faint))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    view.reorder.start(index, event.position.y, window, cx);
                }),
            );
        let video_id = claim.video_id.clone();
        let remove = sized_action_icon(
            ("ymix-editor-remove", index),
            Icon::new(MaterialIcon::Close).text_color(tones.ink_muted),
            tf(Str::YmixCdRemoveVideo, &[&claim.title]),
            LINE_ICON,
            HIT,
        )
        .on_click(cx.listener(move |view, _, _, cx| {
            view.editor.update(cx, |editor, cx| editor.remove(&video_id, cx));
        }));
        let spoken = [claim.title.as_str(), line.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        let flags = video_flags(video.state, &video.blocked_in, tones, cx);
        let row = list_item(h_flex().id(("ymix-editor-row", index)), index)
            .aria_label(spoken)
            .w_full()
            .p_1()
            .gap_2()
            .items_center()
            .when(self.reorder.lifted() == Some(index), |row| lift(row, cx).bg(tones.surface_elevated))
            .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                if keystroke.modifiers.alt && matches!(keystroke.key.as_str(), "up" | "down") {
                    view.shift(index, keystroke.key == "down", window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(handle)
            .child(wide_video_thumb(Some(claim.video_id.as_str()), ROW_THUMB_WIDTH, SMALL_THUMB_CORNER, tones))
            .child(video_lines(&claim.title, line, tones.ink_strong, flags, tones).pl_1())
            .child(self.rows_focus.trailing_stop(index, 0, remove, cx));
        self.reorder.row(index, self.rows_focus.item(index, row, cx)).into_any_element()
    }

    /// Go live / Save as the accent pill, its label at `label_size` (`None`: its own), the `FORM_PRIMARY` stop.
    fn primary_pill(
        &self,
        primary: &EditorPrimary,
        busy: bool,
        label_size: Option<f32>,
        sized: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
        tones: Tones,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let on_air = primary.on_air;
        let (id, label, icon, enabled) = ("ymix-editor-primary", primary.label, primary.icon(), primary.enabled);
        let pill = match label_size {
            Some(size) => accent_pill_at(id, label, icon, enabled, busy, PRIMARY_HEIGHT, size, tones),
            None => accent_pill(id, label, icon, enabled, busy, PRIMARY_HEIGHT, tones),
        };
        let on_press = on_view(cx, move |view: &mut Self, window, cx| {
            if on_air {
                view.save(window, cx);
            } else {
                view.ask_go_live(window, cx);
            }
        });
        pressable(self.focus.item(FORM_PRIMARY, sized(pill), cx), primary.enabled && !busy, on_press)
    }

    /// Save draft, then the Go live it can't use yet, sharing `room` (`None`: as much as they want) (the JVM
    /// `DraftButtons`).
    #[allow(clippy::too_many_arguments)]
    fn draft_buttons(
        &self,
        primary: &EditorPrimary,
        draft: &DraftSave,
        room: Option<f32>,
        busy: bool,
        tones: Tones,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let enabled = draft.enabled;
        let on_save = on_view(cx, |view: &mut Self, window, cx| view.save(window, cx));
        let save = PairButton {
            label: outlined_pill_label(t(Str::YmixSaveDraft)),
            chrome: outlined_pill_chrome(busy),
            build: Box::new(move |width, size| {
                let save =
                    outlined_pill_at("ymix-editor-save-draft", t(Str::YmixSaveDraft), None, enabled, busy, size, tones)
                        .h(px(PRIMARY_HEIGHT))
                        .w(px(width));
                pressable(self.focus.item(FORM_DRAFT, save, cx), enabled && !busy, on_save).into_any_element()
            }),
        };
        let go_live = PairButton {
            label: accent_pill_label(primary.label),
            chrome: accent_pill_chrome(primary.icon().is_some()),
            build: Box::new(move |width, size| {
                self.primary_pill(primary, false, Some(size), |pill| pill.w(px(width)), tones, cx).into_any_element()
            }),
        };
        button_pair(save, go_live, CARD_GAP, true, room, window, cx)
    }

    /// The button: full width on a phone, at the end on a tablet; Save draft beside it while a new station is too short
    /// to go live (the JVM `EditorFooter`).
    fn footer(&self, primary: &EditorPrimary, stacked: bool, tones: Tones, window: &Window, cx: &Context<Self>) -> Div {
        let side = if stacked { 16. } else { MARGIN_EXPANDED };
        let note = (!primary.on_air).then(|| going_live_note(primary.live_cost, tones)).flatten();
        let content = match (&primary.draft, stacked) {
            (Some(draft), true) => {
                let room = self.draft_room.get().unwrap_or(self.size.get().0 - 2. * side);
                let buttons = self.draft_buttons(primary, draft, Some(room), false, tones, window, cx);
                div().child(div().relative().w_full().child(self.draft_room.probe(cx.weak_entity())).child(buttons))
            }
            (None, true) => v_flex().gap(px(CARD_GAP)).children(note).child(self.primary_pill(
                primary,
                primary.busy,
                None,
                |pill| pill.w_full(),
                tones,
                cx,
            )),
            (Some(draft), false) => {
                let need = plural(Plural::YmixAddMoreVideosToGoLive, draft.need as i64, &[&draft.need]);
                let width = PORTRAIT_DRAFT_WIDTH * 2. + CARD_GAP;
                let buttons = self.draft_buttons(primary, draft, Some(width), false, tones, window, cx);
                h_flex()
                    .items_center()
                    .gap(px(CARD_GAP))
                    .child(
                        label("ymix-editor-add-more", need)
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .text_color(tones.ink_soft),
                    )
                    .child(div().flex_shrink_0().w(px(width)).child(buttons))
            }
            (None, false) => {
                let pill = self.primary_pill(
                    primary,
                    primary.busy,
                    None,
                    |pill| pill.w(px(PORTRAIT_PRIMARY_WIDTH)),
                    tones,
                    cx,
                );
                h_flex().items_center().child(div().flex_1().min_w_0().children(note)).child(pill)
            }
        };
        v_flex()
            .w_full()
            .bg(tones.surface_dim)
            .child(div().h(px(1.)).w_full().bg(tones.divider))
            .child(content.w_full().px(px(side)).pt_3().pb_4())
    }

    fn card(element: Div, tones: Tones) -> Div {
        element.flex().flex_col().rounded(px(PANEL_CORNER)).overflow_hidden().bg(tones.settings_card)
    }

    /// The tablets' playlist card: its title, count and length, the buttons, then the rows (the JVM `PlaylistPanel`).
    fn playlist_panel(&self, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        v_flex()
            .size_full()
            .child(div().w_full().pl_6().pr_4().pt_4().pb_2().child(self.playlist_header(false, tones, window, cx)))
            .child(
                div()
                    .id("ymix-editor-panel-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(div().w_full().pb_2().child(self.playlist_rows(tones, window, cx))),
            )
    }

    /// Phone (ST-create.dc.html): the fields and the playlist in one list, the tickets and the button fixed at the
    /// foot.
    fn phone(&self, primary: &EditorPrimary, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let chips = self.read_chips(cx);
        let fields = v_flex()
            .w_full()
            .px_4()
            .pt_2()
            .gap_4()
            .child(self.title_field(tones, cx))
            .child(self.country_field(tones, cx))
            .children(made_notes(self.editor.read(cx), chips, tones, cx));
        let header = div().w_full().px_4().pt_6().pb_2().child(self.playlist_header(true, tones, window, cx));
        v_flex()
            .size_full()
            .child(
                div()
                    .id("ymix-editor-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        v_flex()
                            .w_full()
                            .pb_4()
                            .child(fields)
                            .child(header)
                            .child(self.playlist_rows(tones, window, cx)),
                    ),
            )
            .child(self.footer(primary, true, tones, window, cx))
    }

    /// Tablet landscape (ST-create-tablet-landscape.dc.html): the fields and the button in a card, the playlist in
    /// another.
    fn landscape(&self, primary: &EditorPrimary, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let busy = self.editor.read(cx).busy();
        let chips = self.read_chips(cx);
        let form = v_flex()
            .size_full()
            .p_6()
            .gap_4()
            .child(self.title_field(tones, cx))
            .child(self.country_field(tones, cx))
            .children(made_notes(self.editor.read(cx), chips, tones, cx))
            .child(div().flex_1());
        let form =
            match &primary.draft {
                Some(draft) => {
                    form.child(
                        div()
                            .relative()
                            .w_full()
                            .child(self.draft_room.probe(cx.weak_entity()))
                            .child(self.draft_buttons(primary, draft, self.draft_room.get(), busy, tones, window, cx)),
                    )
                }
                None => form
                    .children((!primary.on_air).then(|| going_live_note(primary.live_cost, tones)).flatten())
                    .child(self.primary_pill(primary, primary.busy, None, |pill| pill.w_full(), tones, cx)),
            };
        h_flex()
            .size_full()
            .px(px(MARGIN_EXPANDED))
            .pt_2()
            .pb(px(MARGIN_EXPANDED))
            .gap_6()
            .child(Self::card(weighted(LANDSCAPE_FORM_SHARE).h_full(), tones).child(form))
            .child(
                Self::card(weighted(1. - LANDSCAPE_FORM_SHARE).h_full(), tones)
                    .child(self.playlist_panel(tones, window, cx)),
            )
    }

    /// Tablet portrait (ST-create-tablet-portrait.dc.html): title and country side by side, the playlist under, the
    /// footer at the foot.
    fn portrait(&self, primary: &EditorPrimary, tones: Tones, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let chips = self.read_chips(cx);
        let editor = self.editor.read(cx);
        let made = editor.made().map(|draft| weighted(1.).child(made_from_note(draft, chips, tones)));
        let rule = editor.draft_only().then(|| weighted(1.).child(draft_rule(editor, cx)));
        let notes = (made.is_some() || rule.is_some())
            .then(|| h_flex().w_full().gap_4().items_start().children(made).children(rule));
        let fields = v_flex()
            .w_full()
            .gap_4()
            .child(
                h_flex()
                    .w_full()
                    .gap_4()
                    .items_start()
                    .child(weighted(PORTRAIT_TITLE_SHARE).child(self.title_field(tones, cx)))
                    .child(weighted(1.).child(self.country_field(tones, cx))),
            )
            .children(notes);
        v_flex()
            .size_full()
            .child(v_flex().flex_1().min_h_0().w_full().px(px(MARGIN_EXPANDED)).pt_2().gap_6().child(fields).child(
                Self::card(div().flex_1().min_h_0().w_full(), tones).child(self.playlist_panel(tones, window, cx)),
            ))
            .child(div().h_4())
            .child(self.footer(primary, false, tones, window, cx))
    }

    /// Tablets: Add videos opens as a dialog while `adding`, and closes once the layout turns phone.
    fn sync_add_dialog(&mut self, layout: StationListLayout, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.adding && layout != StationListLayout::Phone;
        if wanted == self.add_dialog_open {
            return;
        }
        self.add_dialog_open = wanted;
        if !wanted {
            window.defer(cx, |window, cx| window.close_dialog(cx));
            return;
        }
        let (adder, view) = (self.adder.clone(), cx.weak_entity());
        window.defer(cx, move |window, cx| {
            let done: OnPress = Rc::new(move |_, cx| {
                view.update(cx, |view, cx| {
                    if std::mem::take(&mut view.add_dialog_open) {
                        view.adding = false;
                        cx.notify();
                    }
                })
                .ok();
            });
            AddVideosView::open_dialog(adder, done, window, cx);
        });
    }
}

impl Render for StationEditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let layout = self.layout();
        self.sync_add_dialog(layout, window, cx);
        let phone_adding = self.adding && layout == StationListLayout::Phone;
        if !phone_adding {
            self.add_page = None;
        }
        let signed_in = self.voting.signed_in();
        let bar = if phone_adding { self.add_bar(tones, cx) } else { self.bar(signed_in, tones, cx) };
        let editor = self.editor.read(cx);
        let (loaded, failure) = (editor.loaded(), editor.load_failure().map(str::to_owned));
        let content: AnyElement = if phone_adding {
            let page = match &self.add_page {
                Some(page) => page.clone(),
                None => {
                    let adder = self.adder.clone();
                    let done = on_view(cx, |view: &mut Self, _, cx| view.end_adding(cx));
                    let page = cx.new(|cx| AddVideosView::new(adder, AddMode::Page, done, cx));
                    self.add_page = Some(page.clone());
                    page
                }
            };
            page.into_any_element()
        } else if !loaded && let Some(failure) = failure {
            let retry = retry_text_button("ymix-editor-retry", tones)
                .on_click(cx.listener(|view, _, _, cx| view.editor.update(cx, |editor, cx| editor.load(cx))));
            list_message("ymix-editor-failure", failure, Some(self.focus.button(FORM_RETRY, retry, cx)), tones)
                .into_any_element()
        } else if !loaded {
            div().size_full().flex().items_center().justify_center().child(list_spinner(tones)).into_any_element()
        } else {
            let primary = editor_primary(self.editor.read(cx), self.live_cost(cx));
            match layout {
                StationListLayout::Phone => self.phone(&primary, tones, window, cx),
                StationListLayout::TabletLandscape => self.landscape(&primary, tones, window, cx),
                StationListLayout::TabletPortrait => self.portrait(&primary, tones, window, cx),
            }
            .into_any_element()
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

/// The bar's save: Save draft while the station is new, else Save.
fn save_label(editor: &StationEditor) -> &'static str {
    t(if editor.is_new() { Str::YmixSaveDraft } else { Str::DialogSave })
}

const LEAVE_DISCARD: usize = 0;
const LEAVE_CANCEL: usize = 1;
const LEAVE_SAVE: usize = 2;
/// A [`LeaveAction`]'s padding on each side.
const LEAVE_PADDING: f32 = 12.;
/// The button bar's padding on each side.
const BAR_PADDING: f32 = 12.;

/// Leaving with unsaved edits (the JVM `DiscardDialog`): Discard at the start, then Cancel and the bar's save
/// ([`save_label`], off while it can save nothing) at the end; the save closes the editor once saved.
struct DiscardDialog {
    editor: Entity<StationEditor>,
    on_save: OnPress,
    on_discard: OnPress,
    on_dismiss: OnPress,
    focus: FocusList,
    /// The button bar's room for [`leave_buttons`].
    room: MeasuredWidth,
    _editor: Subscription,
}

impl DiscardDialog {
    fn open(
        editor: Entity<StationEditor>,
        on_save: OnPress,
        on_discard: OnPress,
        on_dismiss: OnPress,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self {
            _editor: cx.observe(&editor, |_, _, cx| cx.notify()),
            editor: editor.clone(),
            on_save,
            on_discard,
            on_dismiss: on_dismiss.clone(),
            focus: FocusList::modal(None, cx),
            room: MeasuredWidth::default(),
        });
        window.open_dialog(cx, move |dialog, window, cx| {
            let busy = editor.read(cx).busy();
            let dismiss = on_dismiss.clone();
            chrome(dialog, DEFAULT_WIDTH, window)
                .overlay_closable(!busy)
                .keyboard(!busy)
                .on_close(move |_, window, cx| dismiss(window, cx))
                .child(view.clone())
        });
    }
}

impl Render for DiscardDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let editor = self.editor.read(cx);
        let busy = editor.busy();
        let can_save = editor.can_save() && (editor.dirty() || editor.is_new());
        let save_text = save_label(editor);
        let dismiss = self.on_dismiss.clone();
        let actions = [
            LeaveAction {
                id: "ymix-discard-discard",
                label: leave_label(t(Str::YmixDiscard)),
                ink: tones.refusal_ink,
                enabled: !busy,
                start: true,
                busy: false,
                on_press: self.on_discard.clone(),
            },
            LeaveAction {
                id: "ymix-discard-cancel",
                label: leave_label(t(Str::DialogCancel)),
                ink: tones.ink_secondary,
                enabled: !busy,
                start: false,
                busy: false,
                on_press: Rc::new(move |window, cx| dismissed(&dismiss, window, cx)),
            },
            LeaveAction {
                id: "ymix-discard-save",
                label: leave_label(save_text),
                ink: tones.accent,
                enabled: can_save,
                start: false,
                busy,
                on_press: self.on_save.clone(),
            },
        ];
        let body = div()
            .w_full()
            .px(px(ROW_HORIZONTAL))
            .py_4()
            .text_size(px(15.))
            .line_height(px(21.))
            .text_color(tones.ink)
            .child(t(Str::YmixDiscardBody));
        let buttons = leave_buttons(actions, &self.focus, &self.room, cx.weak_entity(), tones, window, cx);
        let column = v_flex()
            .w_full()
            .line_height(relative(NATURAL_LINE))
            .child(title_bar(t(Str::YmixDiscardTitle), cx))
            .child(body)
            .child(button_bar(buttons, cx));
        self.focus.container(column, 0..LEAVE_SAVE + 1, cx)
    }
}

/// A [`LeaveAction`]'s label: Material's `labelLarge`.
fn leave_label(text: &str) -> ButtonLabel {
    ButtonLabel::new(text.to_owned(), 14., FontWeight::MEDIUM)
}

/// A text button of [`leave_buttons`] (the JVM `LeaveAction`): as wide as its label and padding, the label stepping
/// down with the others'; its label at the `start`, else centred; `busy` spins over the label.
struct LeaveAction {
    id: &'static str,
    label: ButtonLabel,
    ink: Hsla,
    enabled: bool,
    start: bool,
    busy: bool,
    on_press: OnPress,
}

impl LeaveAction {
    fn wants(&self, window: &Window, cx: &App) -> f32 {
        2. * LEAVE_PADDING + self.label.want(window, cx)
    }

    fn least(&self, window: &Window, cx: &App) -> f32 {
        2. * LEAVE_PADDING + self.label.least(window, cx)
    }

    /// The `index`th stop of `focus`, `width` wide.
    fn built(self, index: usize, width: f32, focus: &FocusList, tones: Tones, window: &Window, cx: &App) -> Div {
        let Self { id, label, ink, enabled, start, busy, on_press } = self;
        let size = label.fitted(width - 2. * LEAVE_PADDING, window, cx);
        let shown = if enabled || busy { ink } else { tones.ink_faint };
        let content = div()
            .relative()
            .min_w_0()
            .flex()
            .items_center()
            .when(start, |content| content.flex_1())
            .child(label.element(size, shown).when(busy, |text| text.opacity(0.)))
            .when(busy, |content| {
                content.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(ink)
                        .child(Spinner::new().small()),
                )
            });
        let button = bar_button(id, ink)
            .w(px(width))
            .min_w(px(0.))
            .px(px(LEAVE_PADDING))
            .accessibility_label(label.text().clone())
            .child(content);
        press(focus, index, button, enabled && !busy, move |_, window, cx| on_press(window, cx), cx)
    }
}

/// The leave dialog's buttons on one line (the JVM `LeaveButtons`): the first at the start, the other two at the end,
/// their labels stepping down together in a narrow dialog ([`shared_widths`]). Where even the smallest don't fit, the
/// last goes on a line of its own.
fn leave_buttons(
    actions: [LeaveAction; 3],
    focus: &FocusList,
    room: &MeasuredWidth,
    view: WeakEntity<DiscardDialog>,
    tones: Tones,
    window: &Window,
    cx: &App,
) -> Div {
    let width =
        room.get().unwrap_or_else(|| f32::from(window.viewport_size().width).min(DEFAULT_WIDTH) - 2. * BAR_PADDING);
    let wants = actions.each_ref().map(|action| action.wants(window, cx));
    let least = actions.each_ref().map(|action| action.least(window, cx));
    let one_line = least.iter().sum::<f32>() <= width;
    let widths = if one_line {
        shared_widths(width, &wants, &least)
    } else {
        let mut widths = shared_widths(width, &wants[..2], &least[..2]);
        widths.push(wants[2].min(width));
        widths
    };
    let [discard, cancel, save] = actions;
    let line = || h_flex().w_full().py(px(4.)).items_center();
    let top = line()
        .child(discard.built(LEAVE_DISCARD, widths[0], focus, tones, window, cx))
        .child(div().flex_1())
        .child(cancel.built(LEAVE_CANCEL, widths[1], focus, tones, window, cx));
    let save = save.built(LEAVE_SAVE, widths[2], focus, tones, window, cx);
    let buttons = div().relative().w_full().child(room.probe(view));
    if one_line { buttons.child(top.child(save)) } else { buttons.child(top).child(line().justify_end().child(save)) }
}
