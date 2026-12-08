//! The ymix brand's drawing (the JVM `YmixBrand.kt`): the mark from its fixed outlines, the live dot
//! and its ring, and chip text centred on its ink.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui_kit::component::{ActiveTheme, h_flex};
use gpui_kit::*;

/// The green dot before the ymix mark and before a room's listener count.
pub(crate) const YMIX_DOT: f32 = 6.;

const LIVE_RING: Duration = Duration::from_millis(1_400);
const LIVE_RING_PERIOD: Duration = Duration::from_millis(3_000);
const LIVE_RING_SCALE: f32 = 3.2;
const LIVE_RING_ALPHA: f32 = 0.8;
const LIVE_RING_WIDTH: f32 = 1.5;
const JOINING_PULSE: Duration = Duration::from_millis(1_600);
const JOINING_PULSE_LOW: f32 = 0.45;
/// Where the middle of mixed-case text (ascenders and descenders) sits above the baseline, over the font size.
const INK_MIDDLE: f32 = 0.30;

/// The ymix mark's green, whatever the accent: the logo stays the brand's (the JVM `YmixBrandGreen`).
pub(crate) fn ymix_brand_green(cx: &App) -> Hsla {
    rgb(if cx.theme().mode.is_dark() { 0x4ADE80 } else { 0x13803B }).into()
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
    ink: Vec<Segment>,
    green: Vec<Segment>,
}

fn mark_outlines() -> &'static MarkOutlines {
    static OUTLINES: OnceLock<MarkOutlines> = OnceLock::new();
    OUTLINES.get_or_init(|| MarkOutlines {
        units_per_em: env!("YM_YMIX_MARK_UNITS_PER_EM").parse().unwrap_or(2816.),
        width: env!("YM_YMIX_MARK_WIDTH").parse().unwrap_or(6812.),
        height: env!("YM_YMIX_MARK_HEIGHT").parse().unwrap_or(2776.),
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
/// font size it matches; the mark's box is its ink, so a row centres it on its letters. `ink` colours the "y"
/// (white over a picture).
pub(crate) fn ymix_mark_in(size: f32, ink: Hsla, cx: &App) -> Div {
    let outlines = mark_outlines();
    let green = ymix_brand_green(cx);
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
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let radius = f32::from(bounds.size.width.min(bounds.size.height)) / 2.;
            let center = bounds.center();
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
            window.paint_quad(
                fill(Bounds::centered_at(center, size(px(radius * 2.), px(radius * 2.))), color)
                    .corner_radii(px(radius)),
            );
        },
    )
    .size(px(YMIX_DOT))
    .flex_shrink_0()
}

/// One line of chip text at `font_size`, its ink centred in its own box (the JVM `ChipText`): a text box
/// centres the font's whole line, so letters ride low. This moves the text so the middle of its ink,
/// `INK_MIDDLE` of the font size above the baseline, sits in the box's middle; the box keeps its size.
pub(crate) fn chip_text(text: impl Into<SharedString>, font_size: f32, cx: &App) -> Div {
    let text_system = cx.text_system();
    let font = text_system.resolve_font(&font(cx.theme().font_family.clone()));
    let size = px(font_size);
    // The font's metrics give the descent negative; gpui's line box centres ascent plus its size.
    let (ascent, descent) =
        (f32::from(text_system.ascent(font, size)), f32::from(text_system.descent(font, size)).abs());
    let shift = (descent - ascent) / 2. + font_size * INK_MIDDLE;
    div().relative().top(px(shift)).whitespace_nowrap().text_size(size).child(text.into())
}

/// "• ymix" over a thumbnail while following a room (the JVM `YmixThumbTag`): the live dot and the mark on a dark
/// chip.
pub(crate) fn thumb_tag(cx: &App) -> Div {
    h_flex()
        .gap_1()
        .items_center()
        .rounded(px(4.))
        .bg(black().opacity(0.6))
        .px_1()
        .py(px(2.))
        .child(live_dot(ymix_brand_green(cx)))
        .child(ymix_mark_in(10., white(), cx))
}
