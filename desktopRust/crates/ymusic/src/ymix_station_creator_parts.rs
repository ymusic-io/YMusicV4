//! The creator's screens' own parts (ST-create, ST-add, ST-mine, ST-host; the JVM `YmixStationCreatorParts`): their
//! sizes, labels and pills, a playlist row's flags, and the dialogs they share (Go live, a yes-or-no, the countries).

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::actions::Confirm as EnterKey;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Icon, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_i18n::{Plural, Str, plural, t, tf};
use ym_ymix::YmixStationVideoState;

use crate::a11y::{A11yDisabled, FocusList, heading, label};
use crate::action_icon::{action_icon, sized_action_icon};
use crate::assets::MaterialIcon;
use crate::elevated_dialog::{
    DEFAULT_WIDTH, ROW_HORIZONTAL, ROW_VERTICAL, button_bar, chrome, press, text_button, title_bar, title_bar_with,
};
use crate::mini_player::clock;
use crate::spinner::Spinner;
use crate::ymix_station_editor::station_countries;
use crate::ymix_station_parts::{CARD_GAP, SEARCH_FIELD_HEIGHT, cant_play_ink, cant_play_soft, country_badge, tabular};
use crate::ymix_view::{NATURAL_LINE, Tones, format_count};

pub(crate) const FIELD_HEIGHT: f32 = 48.;
pub(crate) const FIELD_CORNER: f32 = 12.;
pub(crate) const OUTLINED_PILL_HEIGHT: f32 = 36.;
pub(crate) const PRIMARY_HEIGHT: f32 = 52.;
pub(crate) const COMPACT_PRIMARY_HEIGHT: f32 = 44.;
pub(crate) const DIALOG_BUTTON_HEIGHT: f32 = 40.;
pub(crate) const ROW_THUMB_WIDTH: f32 = 64.;
pub(crate) const ADD_THUMB_WIDTH: f32 = 72.;
pub(crate) const ROUND_BUTTON: f32 = 36.;
pub(crate) const ROUND_ICON: f32 = 18.;
pub(crate) const FLAG_HEIGHT: f32 = 20.;
pub(crate) const FLAG_ICON: f32 = 12.;
pub(crate) const LINE_ICON: f32 = 18.;
/// Off the spacing scale: a note's leading icon comes down this far to sit level with its first line's letters.
pub(crate) const NOTE_ICON_DROP: f32 = 1.;
/// The tablet editors' left card, and the tablet portrait footer's Go live.
pub(crate) const LANDSCAPE_FORM_SHARE: f32 = 0.35;
pub(crate) const PORTRAIT_PRIMARY_WIDTH: f32 = 280.;
pub(crate) const PORTRAIT_DRAFT_WIDTH: f32 = 200.;
/// The tablets' Add videos dialog.
pub(crate) const ADD_DIALOG_WIDTH: f32 = 680.;
pub(crate) const ADD_DIALOG_HEIGHT: f32 = 560.;
pub(crate) const TAB_HEIGHT: f32 = 36.;
pub(crate) const TAB_CORNER: f32 = 12.;
pub(crate) const COUNTRY_DIALOG_HEIGHT: f32 = 420.;
/// My stations on a tablet in landscape: the side column.
pub(crate) const MINE_SIDE_WIDTH: f32 = 380.;

/// What a pill or a row does when pressed.
pub(crate) type OnPress = Rc<dyn Fn(&mut Window, &mut App)>;

/// An [`OnPress`] running `act` on the view `V`, while it is there.
pub(crate) fn on_view<V: 'static>(
    cx: &Context<V>,
    act: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> OnPress {
    let view = cx.entity().downgrade();
    Rc::new(move |window, cx| {
        view.update(cx, |view, cx| act(view, window, cx)).ok();
    })
}

/// `element`, a stop of its focus list with a role of its own, pressed by a click or Enter while `enabled`, and read
/// as dimmed otherwise.
pub(crate) fn pressable(element: Stateful<Div>, enabled: bool, on_press: OnPress) -> A11yDisabled<Stateful<Div>> {
    let element = if enabled {
        let click = on_press.clone();
        element
            .cursor_pointer()
            .on_click(move |_, window, cx| click(window, cx))
            .on_action(move |_: &EnterKey, window, cx| on_press(window, cx))
    } else {
        element
    };
    crate::a11y::disabled(element, !enabled)
}

/// "1 h 04 min" / "48 min".
pub(crate) fn length_label(ms: i64) -> String {
    let minutes = ms / 60_000;
    if minutes >= 60 {
        tf(Str::YmixLengthHours, &[&(minutes / 60), &format!("{:02}", minutes % 60)])
    } else {
        tf(Str::YmixLengthMinutes, &[&minutes])
    }
}

/// `text` with its first `bold` in bold: a title inside a translated sentence.
pub(crate) fn bold_part(text: String, bold: &str, tones: Tones) -> StyledText {
    let highlights = match text.find(bold) {
        Some(at) if !bold.is_empty() => vec![(
            at..at + bold.len(),
            HighlightStyle { font_weight: Some(FontWeight::BOLD), color: Some(tones.ink_strong), ..Default::default() },
        )],
        _ => Vec::new(),
    };
    StyledText::new(text).with_highlights(highlights)
}

/// A form label in capitals: "TITLE", "ON AIR".
pub(crate) fn creator_label(id: impl Into<ElementId>, text: &str, tones: Tones) -> Stateful<Div> {
    heading(id, 2, text.to_owned()).text_size(px(12.)).font_bold().text_color(tones.ink_muted)
}

/// The accent's filled pill: Go live, Create station; `busy` spins over the label, the pill keeping its width. Make it
/// a stop and [`pressable`].
pub(crate) fn accent_pill(
    id: impl Into<ElementId>,
    text: &str,
    icon: Option<MaterialIcon>,
    enabled: bool,
    busy: bool,
    height: f32,
    tones: Tones,
) -> Stateful<Div> {
    accent_pill_at(id, text, icon, enabled, busy, height, ACCENT_LABEL.0, tones)
}

/// [`accent_pill`] with its label at `label_size` ([`ButtonLabel::fitted`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn accent_pill_at(
    id: impl Into<ElementId>,
    text: &str,
    icon: Option<MaterialIcon>,
    enabled: bool,
    busy: bool,
    height: f32,
    label_size: f32,
    tones: Tones,
) -> Stateful<Div> {
    let ink = if enabled { tones.on_accent } else { tones.on_accent.opacity(0.55) };
    let content = h_flex()
        .min_w_0()
        .gap_2()
        .items_center()
        .when(busy, |content| content.opacity(0.))
        .children(icon.map(|icon| Icon::new(icon).size(px(LINE_ICON + 2.)).text_color(ink)))
        .child(button_label_text(text, label_size, ACCENT_LABEL.1, ink));
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(SharedString::from(text.to_owned()))
        .flex_shrink_0()
        .h(px(height))
        .rounded_full()
        .bg(if enabled { tones.accent } else { tones.accent.opacity(0.35) })
        .px(px(ACCENT_PILL_PADDING))
        .items_center()
        .justify_center()
        .child(div().relative().min_w_0().flex().items_center().child(content).when(busy, |slot| {
            slot.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(ink)
                    .child(Spinner::new().small()),
            )
        }))
}

/// What an [`accent_pill`] takes beside its label: its padding, and an icon with its gap.
pub(crate) fn accent_pill_chrome(icon: bool) -> f32 {
    2. * ACCENT_PILL_PADDING + if icon { LINE_ICON + 2. + 8. } else { 0. }
}

/// [`accent_pill`]'s label.
pub(crate) fn accent_pill_label(text: &str) -> ButtonLabel {
    ButtonLabel::new(text.to_owned(), ACCENT_LABEL.0, ACCENT_LABEL.1)
}

/// An outlined pill: Add videos, Shuffle, Edit, Go live on a row; `busy` spins in place of the icon. Make it a stop
/// and [`pressable`], not enabled while busy.
pub(crate) fn outlined_pill(
    id: impl Into<ElementId>,
    text: &str,
    icon: Option<MaterialIcon>,
    enabled: bool,
    busy: bool,
    tones: Tones,
) -> Stateful<Div> {
    outlined_pill_at(id, text, icon, enabled, busy, OUTLINED_LABEL.0, tones)
}

/// [`outlined_pill`] with its label at `label_size` ([`ButtonLabel::fitted`]).
pub(crate) fn outlined_pill_at(
    id: impl Into<ElementId>,
    text: &str,
    icon: Option<MaterialIcon>,
    enabled: bool,
    busy: bool,
    label_size: f32,
    tones: Tones,
) -> Stateful<Div> {
    let ink = if enabled { tones.ink_strong } else { tones.ink_faint };
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(SharedString::from(text.to_owned()))
        .flex_shrink_0()
        .h(px(OUTLINED_PILL_HEIGHT))
        .rounded_full()
        .border_1()
        .border_color(tones.outline)
        .px(px(OUTLINED_PILL_PADDING))
        .gap(px(OUTLINED_PILL_GAP))
        .items_center()
        .justify_center()
        .when(busy, |pill| pill.child(div().text_color(tones.accent).child(Spinner::new().small())))
        .when(!busy, |pill| pill.children(icon.map(|icon| Icon::new(icon).size(px(LINE_ICON - 2.)).text_color(ink))))
        .child(button_label_text(text, label_size, OUTLINED_LABEL.1, ink))
}

/// What an [`outlined_pill`] takes beside its label: its padding and border, and an icon (or the spinner) with its
/// gap.
pub(crate) fn outlined_pill_chrome(icon: bool) -> f32 {
    2. * (OUTLINED_PILL_PADDING + 1.) + if icon { LINE_ICON - 2. + OUTLINED_PILL_GAP } else { 0. }
}

/// [`outlined_pill`]'s label.
pub(crate) fn outlined_pill_label(text: &str) -> ButtonLabel {
    ButtonLabel::new(text.to_owned(), OUTLINED_LABEL.0, OUTLINED_LABEL.1)
}

const ACCENT_PILL_PADDING: f32 = 20.;
const ACCENT_LABEL: (f32, FontWeight) = (15., FontWeight::EXTRA_BOLD);
const OUTLINED_PILL_PADDING: f32 = 14.;
const OUTLINED_PILL_GAP: f32 = 6.;
const OUTLINED_LABEL: (f32, FontWeight) = (14., FontWeight::BOLD);
/// A button label steps down to this before it ends in an ellipsis (the JVM `CreatorMetrics.LabelMinSize`).
pub(crate) const LABEL_MIN_SIZE: f32 = 12.;
/// Compose's `TextAutoSize.StepBased` step.
const LABEL_STEP: f32 = 0.25;

/// A button's label on one line (the JVM `ButtonLabel`): with less room than it needs it steps down as far as
/// [`LABEL_MIN_SIZE`], and ends in an ellipsis only below that. Its least width is its width at that size, which is how
/// a row of buttons tells whether its labels fit before any is cut.
#[derive(Clone)]
pub(crate) struct ButtonLabel {
    text: SharedString,
    size: f32,
    weight: FontWeight,
}

impl ButtonLabel {
    pub(crate) fn new(text: impl Into<SharedString>, size: f32, weight: FontWeight) -> Self {
        Self { text: text.into(), size, weight }
    }

    fn width_at(&self, size: f32, window: &Window, cx: &App) -> f32 {
        let run = TextRun {
            len: self.text.len(),
            font: Font { weight: self.weight, ..font(cx.theme().font_family.clone()) },
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        f32::from(window.text_system().layout_line(&self.text, px(size), &[run], None).width).ceil()
    }

    pub(crate) fn text(&self) -> &SharedString {
        &self.text
    }

    /// Its width at its own size.
    pub(crate) fn want(&self, window: &Window, cx: &App) -> f32 {
        self.width_at(self.size, window, cx)
    }

    /// Its width at [`LABEL_MIN_SIZE`].
    pub(crate) fn least(&self, window: &Window, cx: &App) -> f32 {
        self.width_at(LABEL_MIN_SIZE, window, cx)
    }

    /// The size it shows at in `room`: the largest step from its own size down to [`LABEL_MIN_SIZE`] that fits.
    pub(crate) fn fitted(&self, room: f32, window: &Window, cx: &App) -> f32 {
        let mut size = self.size;
        while size > LABEL_MIN_SIZE && self.width_at(size, window, cx) > room {
            size = (size - LABEL_STEP).max(LABEL_MIN_SIZE);
        }
        size
    }

    /// The label at `size`, in `ink`.
    pub(crate) fn element(&self, size: f32, ink: Hsla) -> Div {
        button_label_text(&self.text, size, self.weight, ink)
    }
}

fn button_label_text(text: &str, size: f32, weight: FontWeight, ink: Hsla) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(px(size))
        .font_weight(weight)
        .text_color(ink)
        .child(SharedString::from(text.to_owned()))
}

/// Widths for buttons sharing `room` (the JVM `sharedWidths`): what each `wants` where that fits; else each gives up
/// the same share of what its label can, down to its `least`, so the labels step down together; below that the room
/// is split by what they want.
pub(crate) fn shared_widths(room: f32, wants: &[f32], least: &[f32]) -> Vec<f32> {
    let (wanted, least_sum) = (wants.iter().sum::<f32>(), least.iter().sum::<f32>());
    if wanted <= room {
        wants.to_vec()
    } else if least_sum <= room {
        let give = (wanted - least_sum).max(1.);
        let spare = room - least_sum;
        wants.iter().zip(least).map(|(want, least)| least + spare * (want - least) / give).collect()
    } else {
        wants.iter().map(|want| room * want / wanted.max(1.)).collect()
    }
}

/// The width an element laid out at in the last frame, for a view whose layout depends on it: [`Self::probe`] inside
/// the element measures it and redraws the view when it changes.
#[derive(Clone, Default)]
pub(crate) struct MeasuredWidth(Rc<Cell<Option<f32>>>);

impl MeasuredWidth {
    pub(crate) fn get(&self) -> Option<f32> {
        self.0.get()
    }

    /// Fills its `relative` parent, measuring it; a new width redraws `view` at the next frame.
    pub(crate) fn probe<V: 'static>(&self, view: WeakEntity<V>) -> impl IntoElement {
        let measured = self.0.clone();
        canvas(
            move |bounds, window, _| {
                let width = Some(f32::from(bounds.size.width));
                if measured.replace(width) != width {
                    window.on_next_frame(move |_, cx| {
                        view.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

/// A button [`button_pair`] lays out: its label, what it takes beside the label, and how it is built `width` wide with
/// its label at a size.
pub(crate) struct PairButton<'a> {
    pub(crate) label: ButtonLabel,
    pub(crate) chrome: f32,
    pub(crate) build: Box<dyn FnOnce(f32, f32) -> AnyElement + 'a>,
}

impl PairButton<'_> {
    fn wants(&self, window: &Window, cx: &App) -> f32 {
        self.chrome + self.label.want(window, cx)
    }

    fn least(&self, window: &Window, cx: &App) -> f32 {
        self.chrome + self.label.least(window, cx)
    }

    fn built(self, width: f32, window: &Window, cx: &App) -> AnyElement {
        let size = self.label.fitted(width - self.chrome, window, cx);
        (self.build)(width, size)
    }
}

/// Two buttons side by side, `gap` apart, in `max_width` (`None`: as much as they want) (the JVM `ButtonPair`). With
/// `fill` they spread over the width in equal halves, and one that needs more than its half takes it from the other's
/// spare room; without it each is as wide as its label. Where the two need more than the width they share it
/// ([`shared_widths`]). Where even their smallest labels don't fit, the second goes under the first.
pub(crate) fn button_pair(
    first: PairButton,
    second: PairButton,
    gap: f32,
    fill: bool,
    max_width: Option<f32>,
    window: &Window,
    cx: &App,
) -> Div {
    let wants = [first.wants(window, cx), second.wants(window, cx)];
    let least = [first.least(window, cx), second.least(window, cx)];
    let wanted = wants[0] + wants[1];
    let room = max_width.map_or(wanted, |max_width| (max_width - gap).max(0.));
    if least[0] + least[1] > room {
        let each = |want: f32| match max_width {
            Some(max_width) if fill => max_width,
            Some(max_width) => want.min(max_width),
            None => want,
        };
        return v_flex().gap(px(gap)).child(first.built(each(wants[0]), window, cx)).child(second.built(
            each(wants[1]),
            window,
            cx,
        ));
    }
    let half = room / 2.;
    let first_width = if wanted > room {
        shared_widths(room, &wants, &least)[0]
    } else if !fill || wants[0] > half {
        wants[0]
    } else if wants[1] > room - half {
        room - wants[1]
    } else {
        half
    };
    let second_width = if fill || wanted > room { room - first_width } else { wants[1] };
    h_flex().gap(px(gap)).items_center().child(first.built(first_width, window, cx)).child(second.built(
        second_width,
        window,
        cx,
    ))
}

/// A playlist row's flags from the service's check: blocked somewhere, unable to play anywhere, or not music.
pub(crate) fn video_flags(state: YmixStationVideoState, blocked_in: &[String], tones: Tones, cx: &App) -> Option<Div> {
    if state == YmixStationVideoState::Unavailable {
        Some(flag(
            MaterialIcon::ReportProblemOutlined,
            t(Str::YmixUnavailableSkipped).to_owned(),
            tones.refusal_ink,
            tones.refusal_ink.opacity(0.16),
        ))
    } else if state == YmixStationVideoState::NotMusic {
        Some(flag(
            MaterialIcon::MusicOffOutlined,
            t(Str::YmixNotMusicSkipped).to_owned(),
            tones.ink_secondary,
            tones.field_pill,
        ))
    } else if !blocked_in.is_empty() {
        let count = blocked_in.len() as i64;
        Some(flag(
            MaterialIcon::BlockOutlined,
            plural(Plural::YmixBlockedIn, count, &[&count]),
            cant_play_ink(cx),
            cant_play_soft(cx),
        ))
    } else {
        None
    }
}

fn flag(icon: MaterialIcon, text: String, ink: Hsla, ground: Hsla) -> Div {
    h_flex()
        .flex_shrink_0()
        .max_w_full()
        .h(px(FLAG_HEIGHT))
        .rounded_full()
        .bg(ground)
        .px_2()
        .gap_1()
        .items_center()
        .child(Icon::new(icon).size(px(FLAG_ICON)).text_color(ink))
        .child(div().min_w_0().truncate().text_size(px(11.)).font_bold().text_color(ink).child(text))
}

/// A video's title and "channel · 3:57", then `extra` under them.
pub(crate) fn video_lines(title: &str, line: String, title_ink: Hsla, extra: Option<Div>, tones: Tones) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(div().truncate().text_size(px(15.)).font_bold().text_color(title_ink).child(title.to_owned()))
        .when(!line.is_empty(), |lines| {
            lines.child(
                div().truncate().text_size(px(13.)).text_color(tones.ink_soft).font_features(tabular()).child(line),
            )
        })
        .children(extra.map(|extra| div().pt(px(2.)).flex().child(extra)))
}

/// "3:51 · Taylor Swift", as a row of the player's queue has it.
pub(crate) fn length_and_channel(channel: &str, duration_ms: Option<i64>) -> String {
    [duration_ms.filter(|duration_ms| *duration_ms > 0).map(clock), (!channel.is_empty()).then(|| channel.to_owned())]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// What the Go live dialog shows, read again every frame: the station's title, the bought tickets going live takes
/// (`live_cost`) and those the account holds (`tickets`, `None` when not known), and whether going live is on its way.
pub(crate) struct GoLiveShown {
    pub(crate) title: String,
    pub(crate) live_cost: i32,
    pub(crate) tickets: Option<i32>,
    pub(crate) busy: bool,
}

type GoLiveSource = Rc<dyn Fn(&App) -> Option<GoLiveShown>>;

const GO_LIVE_CLOSE: usize = 0;
const GO_LIVE_CANCEL: usize = 1;
const GO_LIVE_CONFIRM: usize = 2;

/// Go live? (ST-golive*.dc.html; the JVM `GoLiveDialog`): the station goes on air for everyone, the ticket it takes
/// when it takes one, and until when; then Cancel and Go live.
pub(crate) struct GoLiveDialog {
    source: GoLiveSource,
    on_confirm: OnPress,
    on_dismiss: OnPress,
    focus: FocusList,
    _subscriptions: Vec<Subscription>,
}

impl GoLiveDialog {
    /// Opens it over `window`; `source` is read on every frame, and `watch` subscribes it to what `source` reads.
    pub(crate) fn open(
        source: GoLiveSource,
        on_confirm: OnPress,
        on_dismiss: OnPress,
        watch: impl FnOnce(&mut Context<Self>) -> Vec<Subscription>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self {
            source: source.clone(),
            on_confirm,
            on_dismiss: on_dismiss.clone(),
            focus: FocusList::modal(None, cx),
            _subscriptions: watch(cx),
        });
        window.open_dialog(cx, move |dialog, window, cx| {
            let busy = source(cx).is_some_and(|shown| shown.busy);
            let dismiss = on_dismiss.clone();
            chrome(dialog, DEFAULT_WIDTH, window)
                .overlay_closable(!busy)
                .keyboard(!busy)
                .on_close(move |_, window, cx| dismiss(window, cx))
                .child(view.clone())
        });
    }
}

impl Render for GoLiveDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let Some(shown) = (self.source)(cx) else { return div().into_any_element() };
        let busy = shown.busy;
        let title = shown.title;
        let ticket = (shown.live_cost > 0).then(|| {
            let note = shown
                .tickets
                .map(|tickets| plural(Plural::YmixShopYouHave, i64::from(tickets), &[&format_count(tickets)]));
            dialog_fact_line(
                "ymix-go-live-ticket",
                MaterialIcon::ConfirmationNumberOutlined,
                t(Str::YmixGoingLiveTicket),
                note,
                tones,
            )
        });
        let body = v_flex()
            .w_full()
            .px(px(ROW_HORIZONTAL))
            .py_4()
            .gap(px(CARD_GAP))
            .child(div().text_size(px(15.)).line_height(px(21.)).text_color(tones.ink).child(bold_part(
                tf(Str::YmixGoLiveBody, &[&title]),
                &title,
                tones,
            )))
            .children(ticket)
            .child(dialog_fact_line(
                "ymix-go-live-stays",
                MaterialIcon::ScheduleOutlined,
                t(Str::YmixGoLiveStays),
                None,
                tones,
            ))
            .child(dialog_fact_line(
                "ymix-go-live-listed",
                MaterialIcon::PublicOutlined,
                t(Str::YmixGoLiveListed),
                None,
                tones,
            ));
        let dismiss = self.on_dismiss.clone();
        let close =
            action_icon("ymix-go-live-close", MaterialIcon::Close, t(Str::CdClose)).on_click(move |_, window, cx| {
                if !busy {
                    dismissed(&dismiss, window, cx);
                }
            });
        let close = self.focus.button(GO_LIVE_CLOSE, close, cx);
        let dismiss = self.on_dismiss.clone();
        let cancel = press(
            &self.focus,
            GO_LIVE_CANCEL,
            text_button("ymix-go-live-cancel", t(Str::DialogCancel), false, !busy, cx),
            !busy,
            move |_, window, cx| dismissed(&dismiss, window, cx),
            cx,
        );
        let pill =
            accent_pill("ymix-go-live-confirm", t(Str::YmixGoLive), None, true, busy, DIALOG_BUTTON_HEIGHT, tones);
        let primary = pressable(self.focus.item(GO_LIVE_CONFIRM, pill, cx), !busy, self.on_confirm.clone());
        let buttons = h_flex().gap_2().items_center().child(cancel).child(primary);
        let column = v_flex()
            .w_full()
            .line_height(relative(NATURAL_LINE))
            .child(title_bar_with(t(Str::YmixGoLiveTitle), Some(close), cx))
            .child(body)
            .child(button_bar(buttons.py(px(4.)), cx));
        self.focus.container(column, 0..GO_LIVE_CONFIRM + 1, cx).into_any_element()
    }
}

/// A dialog's line led by `icon`, with `note` under it (the JVM `DialogFactLine`).
pub(crate) fn dialog_fact_line(
    id: &'static str,
    icon: MaterialIcon,
    text: &str,
    note: Option<String>,
    tones: Tones,
) -> Div {
    let note = note.map(|note| {
        label(SharedString::from(format!("{id}-note")), note)
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(tones.ink_soft)
    });
    h_flex()
        .w_full()
        .items_start()
        .gap(px(CARD_GAP))
        .child(div().flex_shrink_0().pt(px(2.)).child(Icon::new(icon).size(px(LINE_ICON)).text_color(tones.ink_soft)))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(label(id, text.to_owned()).text_size(px(14.)).line_height(px(20.)).text_color(tones.ink))
                .children(note),
        )
}

/// Closes the top dialog from one of its own buttons: the dialog's `on_close` only hears Esc and the backdrop.
pub(crate) fn dismissed(on_dismiss: &OnPress, window: &mut Window, cx: &mut App) {
    window.close_dialog(cx);
    on_dismiss(window, cx);
}

/// What a [`StationConfirmDialog`] says.
pub(crate) struct ConfirmText {
    pub(crate) title: String,
    pub(crate) body: String,
    /// The part of `body` in bold: the station's title.
    pub(crate) bold: String,
    pub(crate) confirm: String,
    pub(crate) cancel: String,
}

const CONFIRM_CANCEL: usize = 0;
const CONFIRM_OK: usize = 1;

/// A yes-or-no about a station (Stop, Delete, Discard; the JVM `StationConfirmDialog`): the body, then Cancel and the
/// confirming pill, spinning while `busy` says so.
pub(crate) struct StationConfirmDialog {
    text: ConfirmText,
    busy: Rc<dyn Fn(&App) -> bool>,
    on_confirm: OnPress,
    on_dismiss: OnPress,
    focus: FocusList,
    _subscriptions: Vec<Subscription>,
}

impl StationConfirmDialog {
    pub(crate) fn open(
        text: ConfirmText,
        busy: Rc<dyn Fn(&App) -> bool>,
        on_confirm: OnPress,
        on_dismiss: OnPress,
        watch: impl FnOnce(&mut Context<Self>) -> Vec<Subscription>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self {
            text,
            busy: busy.clone(),
            on_confirm,
            on_dismiss: on_dismiss.clone(),
            focus: FocusList::modal(None, cx),
            _subscriptions: watch(cx),
        });
        window.open_dialog(cx, move |dialog, window, cx| {
            let busy = busy(cx);
            let dismiss = on_dismiss.clone();
            chrome(dialog, DEFAULT_WIDTH, window)
                .overlay_closable(!busy)
                .keyboard(!busy)
                .on_close(move |_, window, cx| dismiss(window, cx))
                .child(view.clone())
        });
    }
}

impl Render for StationConfirmDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let busy = (self.busy)(cx);
        let dismiss = self.on_dismiss.clone();
        let cancel = press(
            &self.focus,
            CONFIRM_CANCEL,
            text_button("ymix-confirm-cancel", self.text.cancel.clone(), false, !busy, cx),
            !busy,
            move |_, window, cx| dismissed(&dismiss, window, cx),
            cx,
        );
        let pill = accent_pill("ymix-confirm-ok", &self.text.confirm, None, true, busy, DIALOG_BUTTON_HEIGHT, tones);
        let confirm = pressable(self.focus.item(CONFIRM_OK, pill, cx), !busy, self.on_confirm.clone());
        let body = div()
            .w_full()
            .px(px(ROW_HORIZONTAL))
            .py_4()
            .text_size(px(15.))
            .line_height(px(21.))
            .text_color(tones.ink)
            .child(bold_part(self.text.body.clone(), &self.text.bold, tones));
        let column = v_flex()
            .w_full()
            .line_height(relative(NATURAL_LINE))
            .child(title_bar(self.text.title.clone(), cx))
            .child(body)
            .child(button_bar(h_flex().gap_2().items_center().py(px(4.)).child(cancel).child(confirm), cx));
        self.focus.container(column, 0..CONFIRM_OK + 1, cx)
    }
}

/// What a country picked does.
pub(crate) type OnPick = Rc<dyn Fn(String, &mut Window, &mut App)>;

const COUNTRY_SEARCH: usize = 0;
const COUNTRY_CANCEL: usize = 1;
const COUNTRY_ROWS: usize = 2;

/// Every country by name, the caller's first, filtered as typed; a tap picks it (the JVM `CountryPickerDialog`).
pub(crate) struct CountryPickerDialog {
    selected: Option<String>,
    /// The countries in the order shown, with their names.
    ordered: Vec<(String, String)>,
    query: Entity<InputState>,
    on_pick: OnPick,
    focus: FocusList,
    scroll: ScrollHandle,
    _query: Subscription,
}

impl CountryPickerDialog {
    pub(crate) fn open(
        selected: Option<String>,
        yours: Option<String>,
        name: impl Fn(&str) -> String,
        on_pick: OnPick,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut sorted: Vec<(String, String)> = station_countries().map(|code| (code.to_owned(), name(code))).collect();
        sorted.sort_by_key(|(_, name)| name.to_lowercase());
        if let Some(yours) = yours.as_deref()
            && let Some(at) = sorted.iter().position(|(code, _)| code == yours)
        {
            let first = sorted.remove(at);
            sorted.insert(0, first);
        }
        let view = cx.new(|cx| {
            let query = cx.new(|cx| InputState::new(window, cx).placeholder(t(Str::YmixSearchCountries)));
            let subscription = cx.subscribe(&query, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            let scroll = ScrollHandle::new();
            Self {
                selected,
                ordered: sorted,
                query,
                on_pick,
                focus: FocusList::modal(Some(scroll.clone()), cx),
                scroll,
                _query: subscription,
            }
        });
        window.open_dialog(cx, move |dialog, window, _| chrome(dialog, DEFAULT_WIDTH, window).child(view.clone()));
    }
}

impl Render for CountryPickerDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tones = Tones::of(cx);
        let needle = self.query.read(cx).value().trim().to_lowercase();
        let shown: Vec<&(String, String)> = self
            .ordered
            .iter()
            .filter(|(code, name)| {
                needle.is_empty() || name.to_lowercase().contains(&needle) || code.to_lowercase() == needle
            })
            .collect();
        let field = creator_search_field(&self.query, MaterialIcon::Search, (&self.focus, COUNTRY_SEARCH), tones, cx);
        let stops = self.focus.list_stops(COUNTRY_ROWS..COUNTRY_ROWS + shown.len(), window, cx);
        let rows = shown.iter().enumerate().map(|(position, (code, name))| {
            let selected = self.selected.as_deref() == Some(code.as_str());
            let row = h_flex()
                .id(("ymix-country", position))
                .role(Role::Button)
                .aria_label(SharedString::from(name.clone()))
                .aria_selected(selected)
                .w_full()
                .px(px(ROW_HORIZONTAL))
                .py(px(ROW_VERTICAL))
                .gap_3()
                .items_center()
                .hover(|row| row.bg(tones.field_pill))
                .child(country_badge(code, tones, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(15.))
                        .when(selected, |text| text.font_bold())
                        .text_color(tones.ink_strong)
                        .child(name.clone()),
                )
                .when(selected, |row| {
                    row.child(Icon::new(MaterialIcon::Check).size(px(LINE_ICON)).text_color(tones.accent_ink))
                });
            let (pick, code) = (self.on_pick.clone(), code.clone());
            let on_press: OnPress = Rc::new(move |window, cx| {
                window.close_dialog(cx);
                pick(code.clone(), window, cx);
            });
            pressable(self.focus.item(COUNTRY_ROWS + position, row, cx), true, on_press).into_any_element()
        });
        let list = stops.wrap(div().id("ymix-countries").role(Role::List).w_full(), None, cx).children(rows);
        let cancel = press(
            &self.focus,
            COUNTRY_CANCEL,
            text_button("ymix-countries-cancel", t(Str::DialogCancel), false, true, cx),
            true,
            |_, window, cx| window.close_dialog(cx),
            cx,
        );
        let content = v_flex()
            .w_full()
            .max_h(px(COUNTRY_DIALOG_HEIGHT))
            .child(div().w_full().px_4().pt_4().pb_2().child(field))
            .child(
                div()
                    .id("ymix-countries-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                    .child(list),
            );
        let column = v_flex()
            .w_full()
            .line_height(relative(NATURAL_LINE))
            .child(title_bar(t(Str::YmixChooseCountry), cx))
            .child(content)
            .child(button_bar(cancel, cx));
        self.focus.container(column, 0..COUNTRY_ROWS + shown.len(), cx)
    }
}

/// The boards' round search field (the JVM `CreatorSearchField`): the glass (or `icon`), the text, and a clear button
/// while it holds any; the `stop`th of its focus list.
pub(crate) fn creator_search_field(
    input: &Entity<InputState>,
    icon: MaterialIcon,
    (focus, stop): crate::ymix_view::Stop,
    tones: Tones,
    cx: &App,
) -> Div {
    let field = h_flex()
        .w_full()
        .h(px(SEARCH_FIELD_HEIGHT))
        .rounded_full()
        .bg(tones.field_pill)
        .border_1()
        .border_color(tones.divider)
        .pl(px(14.))
        .pr_1()
        .gap(px(10.))
        .items_center()
        .child(Icon::new(icon).size(px(LINE_ICON)).text_color(tones.ink_muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(15.))
                .text_color(tones.ink_strong)
                .child(Input::new(input).appearance(false).px_0().py_0()),
        )
        .when(!input.read(cx).value().is_empty(), |field| {
            let input = input.clone();
            let clear = sized_action_icon(
                "ymix-creator-search-clear",
                Icon::new(MaterialIcon::Close).text_color(tones.ink_muted),
                t(Str::CdClear),
                LINE_ICON,
                ROUND_BUTTON,
            )
            .on_click(move |_, window, cx| input.update(cx, |input, cx| input.clean(window, cx)));
            field.child(focus.trailing_stop(stop, 0, clear, cx))
        });
    focus.field(stop, &input.focus_handle(cx), field, cx).w_full()
}

/// A static line of text, read with the screen reader's reading keys.
pub(crate) fn hint(id: impl Into<ElementId>, text: String, tones: Tones) -> Stateful<Div> {
    label(id, text).w_full().p_6().text_center().text_size(px(14.)).text_color(tones.ink_muted)
}
