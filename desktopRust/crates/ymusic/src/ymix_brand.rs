//! The ymix brand's drawing (the JVM `YmixBrand.kt`): the mark from its fixed outlines, the live dot
//! and its ring, the live tag, a station list's headings, and chip text centred on its ink.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui_kit::component::{ActiveTheme, Icon, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_i18n::{Str, t};

use crate::assets::MaterialIcon;
use crate::ymix_view::Tones;

/// The green dot before the ymix mark and before a room's listener count.
pub(crate) const YMIX_DOT: f32 = 6.;
/// The badge's height, so both of a station list's headings are as tall.
const STATION_LIST_HEADING_LINE: f32 = 20.;
/// Off the spacing scale: the lit word's plate hugs its 11px caps, between the scale's steps on both sides.
const LIT_WORD_INSET_X: f32 = 5.;
const LIT_WORD_INSET_Y: f32 = 1.5;
const LIT_WORD_SIZE: f32 = 11.;
const LIT_WORD_CORNER: f32 = 4.;
pub(crate) const SYNC_STACKED_CORNER: f32 = 14.;

const LIVE_RING: Duration = Duration::from_millis(1_400);
const LIVE_RING_PERIOD: Duration = Duration::from_millis(3_000);
const LIVE_RING_SCALE: f32 = 3.2;
const LIVE_RING_ALPHA: f32 = 0.8;
const LIVE_RING_WIDTH: f32 = 1.5;
const JOINING_PULSE: Duration = Duration::from_millis(1_600);
const JOINING_PULSE_LOW: f32 = 0.45;
/// Where the middle of mixed-case text (ascenders and descenders) sits above the baseline, over the font size.
const INK_MIDDLE: f32 = 0.30;
/// The same for capitals alone, which reach no lower than the baseline.
pub(crate) const CAPS_INK_MIDDLE: f32 = 0.36;

/// The ymix mark's green, whatever the accent: the logo stays the brand's (the JVM `YmixBrandGreen`).
pub(crate) fn ymix_brand_green(cx: &App) -> Hsla {
    if cx.theme().mode.is_dark() { ymix_green_on_picture() } else { rgb(0x13803B).into() }
}

/// The mark's green over a picture or a dark chip, whatever the theme (the JVM `YmixGreenOnPicture`).
pub(crate) fn ymix_green_on_picture() -> Hsla {
    rgb(0x4ADE80).into()
}

/// The ground of a ymix mark or button on the app's surface (the JVM `YmixGreenSoft`).
pub(crate) fn ymix_green_soft(cx: &App) -> Hsla {
    ymix_brand_green(cx).opacity(0.14)
}

#[derive(Clone, Copy)]
enum Segment {
    Move(f32, f32),
    Line(f32, f32),
    Quad { control: (f32, f32), to: (f32, f32) },
    Close,
}

struct MarkOutlines {
    units_per_em: f32,
    width: f32,
    height: f32,
    /// Where the letters stand, from the box's top; the y's tail hangs below it.
    baseline: f32,
    ink: Vec<Segment>,
    green: Vec<Segment>,
}

fn mark_outlines() -> &'static MarkOutlines {
    static OUTLINES: OnceLock<MarkOutlines> = OnceLock::new();
    OUTLINES.get_or_init(|| MarkOutlines {
        units_per_em: env!("YM_YMIX_MARK_UNITS_PER_EM").parse().unwrap_or(2816.),
        width: env!("YM_YMIX_MARK_WIDTH").parse().unwrap_or(6812.),
        height: env!("YM_YMIX_MARK_HEIGHT").parse().unwrap_or(2776.),
        baseline: env!("YM_YMIX_MARK_BASELINE").parse().unwrap_or(2200.),
        ink: parse_path(env!("YM_YMIX_MARK_Y_PATH")),
        green: parse_path(env!("YM_YMIX_MARK_MIX_PATH")),
    })
}

/// The absolute M / L / H / V / Q / Z commands the mark's outlines use; a command's numbers may repeat it.
fn parse_path(data: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut command = 'M';
    let mut numbers: Vec<f32> = Vec::new();
    let mut current = (0., 0.);
    let mut flush = |command: char, numbers: &mut Vec<f32>, segments: &mut Vec<Segment>| {
        let mut rest = numbers.as_slice();
        let mut first = true;
        loop {
            match command {
                'M' | 'L' if rest.len() >= 2 => {
                    current = (rest[0], rest[1]);
                    segments.push(if command == 'M' && first { Segment::Move } else { Segment::Line }(
                        current.0, current.1,
                    ));
                    rest = &rest[2..];
                }
                'H' if !rest.is_empty() => {
                    current.0 = rest[0];
                    segments.push(Segment::Line(current.0, current.1));
                    rest = &rest[1..];
                }
                'V' if !rest.is_empty() => {
                    current.1 = rest[0];
                    segments.push(Segment::Line(current.0, current.1));
                    rest = &rest[1..];
                }
                'Q' if rest.len() >= 4 => {
                    current = (rest[2], rest[3]);
                    segments.push(Segment::Quad { control: (rest[0], rest[1]), to: current });
                    rest = &rest[4..];
                }
                'Z' if first => segments.push(Segment::Close),
                _ => break,
            }
            first = false;
        }
        numbers.clear();
    };
    let mut number = String::new();
    for character in data.chars().chain([' ']) {
        let starts_number = character == '-' && !number.is_empty();
        if character.is_ascii_digit() || character == '.' || (character == '-' && number.is_empty()) {
            number.push(character);
            continue;
        }
        if !number.is_empty() {
            numbers.extend(number.parse::<f32>().ok());
            number.clear();
        }
        if starts_number {
            number.push(character);
        } else if character.is_ascii_alphabetic() {
            flush(command, &mut numbers, &mut segments);
            command = character.to_ascii_uppercase();
        }
    }
    flush(command, &mut numbers, &mut segments);
    segments
}

fn paint_outline(segments: &[Segment], origin: Point<Pixels>, scale: f32, color: Hsla, window: &mut Window) {
    let at = |(x, y): (f32, f32)| point(origin.x + px(x * scale), origin.y + px(y * scale));
    let mut path = PathBuilder::fill();
    for segment in segments {
        match *segment {
            Segment::Move(x, y) => path.move_to(at((x, y))),
            Segment::Line(x, y) => path.line_to(at((x, y))),
            Segment::Quad { control, to } => path.curve_to(at(to), at(control)),
            Segment::Close => path.close(),
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// "y" + green "mix", the brand mark, drawn from its outlines so it looks the same everywhere. `size` is the
/// font size it matches; the mark's box is its ink, so a row centres it on its letters. Beside running text
/// it goes by that text's baseline instead ([`ymix_mark_beside`]). `ink` colours the "y" (white over a picture).
pub(crate) fn ymix_mark_in(size: f32, ink: Hsla, cx: &App) -> Div {
    ymix_mark_tinted(size, ink, ymix_brand_green(cx))
}

/// [`ymix_mark_in`] with its "mix" in `green`.
pub(crate) fn ymix_mark_tinted(size: f32, ink: Hsla, green: Hsla) -> Div {
    let outlines = mark_outlines();
    let (width, height) =
        (size * outlines.width / outlines.units_per_em, size * outlines.height / outlines.units_per_em);
    div().w(px(width)).h(px(height)).flex_shrink_0().child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let scale = f32::from(bounds.size.height) / outlines.height;
                paint_outline(&outlines.ink, bounds.origin, scale, ink, window);
                paint_outline(&outlines.green, bounds.origin, scale, green, window);
            },
        )
        .size_full(),
    )
}

/// The mark at `size` standing on the baseline of `beside`, the text after it in the same row (the JVM `YmixMark`
/// with `beside`): its box is that text's line, so a row centring both lines them up, and its letters stand on the
/// pixel row the text's glyphs are drawn on. The row's text style is the text's.
pub(crate) fn ymix_mark_beside(size: f32, ink: Hsla, green: Hsla, beside: impl Into<SharedString>) -> Div {
    div().flex_shrink_0().child(OnTextLine { size, part: LinePart::Mark { ink, green }, beside: beside.into() })
}

/// What stands on a line of text: the mark, the live tag's dot before it (centred on the mark's letters), or a
/// station list heading's lit word on its plate (centred on its ink).
#[derive(Clone, Copy)]
enum LinePart {
    Mark { ink: Hsla, green: Hsla },
    LiveDot(Hsla),
    StillDot(Hsla),
    Lit { ink: Hsla, ground: Hsla },
}

/// A part of the mark's line, `size` the mark's, laid out as the line box of `beside` in the row's text style and
/// drawn on that text's drawn baseline.
struct OnTextLine {
    size: f32,
    part: LinePart,
    beside: SharedString,
}

impl OnTextLine {
    fn width(&self, window: &mut Window) -> Pixels {
        let outlines = mark_outlines();
        match self.part {
            LinePart::Mark { .. } => px(self.size * outlines.width / outlines.units_per_em),
            LinePart::LiveDot(_) | LinePart::StillDot(_) => px(YMIX_DOT),
            LinePart::Lit { ink, .. } => lit_word(ink, window).width + px(LIT_WORD_INSET_X * 2.),
        }
    }
}

/// "LIVE" as the lit word of a station list's heading, in `ink`.
fn lit_word(ink: Hsla, window: &mut Window) -> ShapedLine {
    let text = SharedString::new_static(t(Str::BadgeLive));
    let mut run = window.text_style().to_run(text.len());
    run.font.weight = FontWeight::EXTRA_BOLD;
    run.color = ink;
    window.text_system().shape_line(text, px(LIT_WORD_SIZE), &[run], None)
}

/// The line height of the current text style, as gpui's text element snaps it.
fn text_line_height(window: &Window) -> Pixels {
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    window.pixel_snap(style.line_height.to_pixels(font_size.into(), window.rem_size()))
}

/// The pixel row gpui draws `text`'s glyphs on in a line box at `line_top` in the current text style: the line's
/// baseline, quantized to the device pixel as glyphs are.
fn drawn_baseline(line_top: Pixels, text: &SharedString, window: &mut Window) -> Pixels {
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let line_height = text_line_height(window);
    let text = if text.is_empty() || text.contains('\n') { SharedString::new_static("x") } else { text.clone() };
    let line = window.text_system().shape_line(text.clone(), font_size, &[style.to_run(text.len())], None);
    let baseline = line_top + (line_height - line.ascent - line.descent) / 2. + line.ascent;
    let scale = window.scale_factor();
    let device = f32::from(baseline) * scale;
    px((device.abs() - 0.5).ceil().copysign(device) / scale)
}

impl IntoElement for OnTextLine {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for OnTextLine {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            size: size(self.width(window).into(), text_line_height(window).into()),
            flex_shrink: 0.,
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let outlines = mark_outlines();
        let unit = self.size / outlines.units_per_em;
        let baseline = drawn_baseline(bounds.top(), &self.beside, window);
        let mark_top = baseline - px(outlines.baseline * unit);
        let dot_center = point(bounds.center().x, mark_top + px(outlines.height * unit / 2.));
        match self.part {
            LinePart::Mark { ink, green } => {
                paint_outline(&outlines.ink, point(bounds.left(), mark_top), unit, ink, window);
                paint_outline(&outlines.green, point(bounds.left(), mark_top), unit, green, window);
            }
            LinePart::LiveDot(color) => paint_live_dot(dot_center, color, window, cx),
            LinePart::StillDot(color) => paint_still_dot(dot_center, color, window),
            LinePart::Lit { ink, ground } => {
                let word = lit_word(ink, window);
                let height = word.ascent + word.descent + px(LIT_WORD_INSET_Y * 2.);
                let middle = baseline - px(LIT_WORD_SIZE * INK_MIDDLE);
                let plate = window.pixel_snap_bounds(Bounds::new(
                    point(bounds.left(), middle - height / 2.),
                    size(bounds.size.width, height),
                ));
                window.paint_quad(fill(plate, ground).corner_radii(px(LIT_WORD_CORNER)));
                let origin = point(bounds.left() + px(LIT_WORD_INSET_X), baseline - word.ascent);
                if let Err(error) = word.paint(origin, word.ascent + word.descent, TextAlign::Left, None, window, cx) {
                    cx.global::<crate::graph::AppGraph>()
                        .log
                        .warn("ymix lit word could not paint", Some(error.as_ref()));
                }
            }
        }
    }
}

/// [`ymix_mark_in`] fading between `JOINING_PULSE_LOW` and full every `JOINING_PULSE` (the JVM `JoiningStatus`'s
/// mark), steady under the system's reduced motion.
pub(crate) fn ymix_mark_pulsing(size: f32, ink: Hsla, cx: &App) -> Div {
    let outlines = mark_outlines();
    let green = ymix_brand_green(cx);
    let (width, height) =
        (size * outlines.width / outlines.units_per_em, size * outlines.height / outlines.units_per_em);
    div().w(px(width)).h(px(height)).flex_shrink_0().child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                let alpha = if crate::reorder::reduce_motion(cx) {
                    1.
                } else {
                    window.request_animation_frame();
                    let period = JOINING_PULSE.as_millis();
                    let half = (live_epoch().elapsed().as_millis() % period) as f32 / (period as f32 / 2.);
                    let rise = if half < 1. { half } else { 2. - half };
                    JOINING_PULSE_LOW + (1. - JOINING_PULSE_LOW) * rise
                };
                let scale = f32::from(bounds.size.height) / outlines.height;
                paint_outline(&outlines.ink, bounds.origin, scale, ink.opacity(ink.a * alpha), window);
                paint_outline(&outlines.green, bounds.origin, scale, green.opacity(alpha), window);
            },
        )
        .size_full(),
    )
}

fn live_epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

thread_local! {
    /// The beat each window has a wake-up for, so its dots start the next ring with no frames between.
    static RING_WAKES: RefCell<HashMap<WindowId, u128>> = RefCell::default();
}

/// Compose's `LinearOutSlowInEasing`, cubic-bezier(0, 0, 0.2, 1).
fn linear_out_slow_in(fraction: f32) -> f32 {
    let (x1, x2) = (0., 0.2);
    let (y1, y2) = (0., 1.);
    let bezier = |t: f32, first: f32, second: f32| {
        3. * (1. - t).powi(2) * t * first + 3. * (1. - t) * t.powi(2) * second + t.powi(3)
    };
    let (mut low, mut high) = (0f32, 1f32);
    for _ in 0..24 {
        let middle = (low + high) / 2.;
        if bezier(middle, x1, x2) < fraction { low = middle } else { high = middle }
    }
    bezier((low + high) / 2., y1, y2)
}

/// The live dot of a playing room (the JVM `YmixLiveDot`): the dot sending out a fading ring every few
/// seconds, drawn past its bounds. Between rings no frames run; every dot keeps the same beat, so dots on one
/// screen ring together. No ring while the system asks for reduced motion.
pub(crate) fn live_dot(color: Hsla) -> impl IntoElement {
    canvas(|_, _, _| {}, move |bounds, _, window, cx| paint_live_dot(bounds.center(), color, window, cx))
        .size(px(YMIX_DOT))
        .flex_shrink_0()
}

fn paint_live_dot(center: Point<Pixels>, color: Hsla, window: &mut Window, cx: &mut App) {
    let radius = YMIX_DOT / 2.;
    if !crate::reorder::reduce_motion(cx) {
        let elapsed = live_epoch().elapsed().as_millis();
        let period = LIVE_RING_PERIOD.as_millis();
        let phase = elapsed % period;
        if phase < LIVE_RING.as_millis() {
            let progress = linear_out_slow_in(phase as f32 / LIVE_RING.as_millis() as f32);
            let ring = radius * (1. + progress * (LIVE_RING_SCALE - 1.));
            let ring_bounds = Bounds::centered_at(center, size(px(ring * 2.), px(ring * 2.)));
            window.paint_quad(quad(
                ring_bounds,
                px(ring),
                transparent_black(),
                px(LIVE_RING_WIDTH),
                color.opacity(color.a * LIVE_RING_ALPHA * (1. - progress)),
                BorderStyle::Solid,
            ));
            window.request_animation_frame();
        } else {
            let beat = elapsed / period + 1;
            let window_id = window.window_handle().window_id();
            let fresh = RING_WAKES.with_borrow_mut(|wakes| wakes.insert(window_id, beat) != Some(beat));
            if fresh {
                let handle = window.window_handle();
                let wait = Duration::from_millis((beat * period - elapsed) as u64);
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(wait).await;
                    handle.update(cx, |_, window, _| window.refresh()).ok();
                })
                .detach();
            }
        }
    }
    paint_still_dot(center, color, window);
}

fn paint_still_dot(center: Point<Pixels>, color: Hsla, window: &mut Window) {
    let radius = YMIX_DOT / 2.;
    window.paint_quad(
        fill(Bounds::centered_at(center, size(px(radius * 2.), px(radius * 2.))), color).corner_radii(px(radius)),
    );
}

/// The dot of [`live_tag`] out of sync: grey and still.
fn still_dot(color: Hsla) -> impl IntoElement {
    canvas(|_, _, _| {}, move |bounds, _, window, _| paint_still_dot(bounds.center(), color, window))
        .size(px(YMIX_DOT))
        .flex_shrink_0()
}

/// One line of chip text at `font_size`, its ink centred in its own box (the JVM `ChipText`): a text box
/// centres the font's whole line, so letters ride low. This moves the text so the middle of its ink,
/// `INK_MIDDLE` of the font size above the baseline, sits in the box's middle; the box keeps its size.
pub(crate) fn chip_text(text: impl Into<SharedString>, font_size: f32, cx: &App) -> Div {
    chip_text_with_middle(text, font_size, INK_MIDDLE, cx)
}

/// [`chip_text`] for ink whose middle sits `ink_middle` of the font size above the baseline: [`CAPS_INK_MIDDLE`].
pub(crate) fn chip_text_with_middle(text: impl Into<SharedString>, font_size: f32, ink_middle: f32, cx: &App) -> Div {
    let text_system = cx.text_system();
    let font = text_system.resolve_font(&font(cx.theme().font_family.clone()));
    let size = px(font_size);
    // The font's metrics give the descent negative; gpui's line box centres ascent plus its size.
    let (ascent, descent) =
        (f32::from(text_system.ascent(font, size)), f32::from(text_system.descent(font, size)).abs());
    let shift = (descent - ascent) / 2. + font_size * ink_middle;
    div().relative().top(px(shift)).whitespace_nowrap().text_size(size).child(text.into())
}

/// "• ymix" over the thumbnail of a song a station plays (the player's while following one, a station's among search
/// results; the JVM `YmixThumbTag`): the live dot and the mark on a dark chip, green as on a picture.
pub(crate) fn thumb_tag() -> Div {
    h_flex()
        .gap_1()
        .items_center()
        .rounded(px(4.))
        .bg(black().opacity(0.6))
        .px_1()
        .py(px(2.))
        .child(live_dot(ymix_green_on_picture()))
        .child(ymix_mark_tinted(10., white(), ymix_green_on_picture()))
}

/// A ymix room where a player names it, at `size` (the JVM `YmixLiveTag`): the live dot and the mark; ymix itself
/// means live. Out of sync with the followed station both are grey and the dot is still.
pub(crate) fn live_tag(size: f32, cx: &App) -> Div {
    let tones = Tones::of(cx);
    let tag = h_flex().flex_shrink_0().gap_1().items_center();
    if crate::ymix_live::live_sync(cx).is_some() {
        return tag.child(still_dot(tones.ink_faint)).child(ymix_mark_tinted(size, tones.ink_faint, tones.ink_faint));
    }
    tag.child(live_dot(ymix_brand_green(cx))).child(ymix_mark_in(size, tones.ink_strong, cx))
}

/// [`live_tag`] standing on the baseline of `beside`, the text after it in the same row (the JVM `YmixLiveTag` with
/// `beside`): the dot goes with the mark, so it stays on the middle of the letters.
pub(crate) fn live_tag_beside(size: f32, beside: impl Into<SharedString>, cx: &App) -> Div {
    let tones = Tones::of(cx);
    let beside = beside.into();
    let (dot, ink, green) = if crate::ymix_live::live_sync(cx).is_some() {
        (LinePart::StillDot(tones.ink_faint), tones.ink_faint, tones.ink_faint)
    } else {
        let green = ymix_brand_green(cx);
        (LinePart::LiveDot(green), tones.ink_strong, green)
    };
    h_flex()
        .flex_shrink_0()
        .gap_1()
        .items_center()
        .child(OnTextLine { size, part: dot, beside: beside.clone() })
        .child(OnTextLine { size, part: LinePart::Mark { ink, green }, beside })
}

/// A heading in a station's list of songs, which starts at the live one (the JVM `StationListHeading`): `live` is
/// the mark, "LIVE" lit and "now, for everyone" over that song, else "Up next" over the rest. The text is centred in
/// the line; the mark and the lit word stand on its baseline.
pub(crate) fn station_list_heading(live: bool, cx: &App) -> Stateful<Div> {
    let tones = Tones::of(cx);
    let words = t(if live { Str::YmixLiveNowForEveryone } else { Str::UpNext });
    let spoken = if live { format!("{}, {words}", t(Str::BadgeLive)) } else { words.to_owned() };
    let green = ymix_brand_green(cx);
    let lit = LinePart::Lit { ink: tones.surface, ground: green };
    let line = h_flex()
        .w_full()
        .min_h(px(STATION_LIST_HEADING_LINE))
        .items_center()
        .text_size(px(12.))
        .font_bold()
        .text_color(tones.ink_soft)
        .when(live, |line| {
            line.child(ymix_mark_beside(12., tones.ink_strong, green, words).mr(px(4.))).child(
                div().flex_shrink_0().mr(px(6.)).child(OnTextLine { size: 12., part: lit, beside: words.into() }),
            )
        })
        .child(div().min_w_0().truncate().child(words));
    div()
        .id(("ymix-station-list-heading", usize::from(live)))
        .role(Role::Heading)
        .aria_level(3)
        .aria_label(spoken)
        .w_full()
        .pl_4()
        .pr_4()
        .pt_2()
        .pb_1()
        .child(line)
}

/// The heading row `index` of a station's list carries when the list starts at the live song (`starts_live`; the
/// JVM `StationRowHeading`).
pub(crate) fn station_row_heading(index: usize, starts_live: bool, cx: &App) -> Option<Stateful<Div>> {
    (starts_live && index <= 1).then(|| station_list_heading(index == 0, cx))
}

/// "⟳ ymix sync" (the JVM `YmixSyncLabel`): the sync icon `icon` wide and `icon_gap` before the mark, then the mark
/// and the word at `font_size`, the word cut short when the row is narrow and the mark on its baseline. The button
/// around it is what is spoken.
pub(crate) fn sync_label(font_size: f32, (icon, icon_gap): (f32, f32), ink: Hsla, green: Hsla, cx: &App) -> Div {
    let word = t(Str::YmixSync);
    h_flex()
        .min_w_0()
        .items_center()
        .child(Icon::new(MaterialIcon::Sync).size(px(icon)).text_color(green).flex_shrink_0().mr(px(icon_gap)))
        .child(
            h_flex()
                .min_w_0()
                .items_center()
                .text_size(px(font_size))
                .font_bold()
                .child(
                    ymix_mark_beside(font_size, ink, green, word)
                        .relative()
                        .top(px(chip_shift(font_size, cx)))
                        .mr(px(4.)),
                )
                .child(chip_text(word, font_size, cx).min_w_0().truncate().font_bold().text_color(ink)),
        )
}

/// How far [`chip_text`] moves its text at `font_size`: what moves the mark with the word beside it.
fn chip_shift(font_size: f32, cx: &App) -> f32 {
    let text_system = cx.text_system();
    let font = text_system.resolve_font(&font(cx.theme().font_family.clone()));
    let size = px(font_size);
    let (ascent, descent) =
        (f32::from(text_system.ascent(font, size)), f32::from(text_system.descent(font, size)).abs());
    (descent - ascent) / 2. + font_size * INK_MIDDLE
}

/// "⟳ ymix sync" over a small picture (the JVM `YmixSyncButton` stacked): the word under the mark, so no
/// language's is wider than the picture. Its button's corner is [`SYNC_STACKED_CORNER`].
pub(crate) fn stacked_sync_label(cx: &App) -> Div {
    let green = ymix_green_on_picture();
    v_flex()
        .max_w_full()
        .items_center()
        .gap_1()
        .child(
            h_flex()
                .items_center()
                .child(Icon::new(MaterialIcon::Sync).size(px(20.)).text_color(green).flex_shrink_0().mr(px(4.)))
                .child(ymix_mark_tinted(15., white(), green)),
        )
        .child(chip_text(t(Str::YmixSync), 15., cx).max_w_full().truncate().font_bold().text_color(white()))
}
