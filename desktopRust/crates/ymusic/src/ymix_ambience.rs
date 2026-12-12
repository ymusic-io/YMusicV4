//! The ymix screen's picture while a room plays here (JVM `YmixAmbience.kt` over its blurred, dimmed thumbnail): a
//! Windows Media Player "Ambience"-style feedback tunnel added over the thumbnail blurred and dimmed. Each frame
//! redraws the last one zoomed, turned and darkened toward the preset's colour around the art, then draws the waveform
//! being heard as rings in the art's rounded-square shape, just outside its edge (`AmbienceAnchor`), so the wave seems
//! to come out of the art; a bass hit kicks the zoom. The colours come from the thumbnail (`thumbnail_palette`);
//! the preset changes to a random one every `PRESET_FRAMES`, blended in. It draws at a low resolution and only while
//! playing and on screen. Compose blurs the backdrop on the GPU; here it is blurred once per thumbnail on the CPU and
//! the frame is composited before it is shown.

use std::cell::Cell;
use std::f32::consts::PI;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use resvg::tiny_skia::{BlendMode, Color, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

use ym_image_loader::async_image::GlobalImageLoader;

use crate::playback::Playback;
use crate::youtube_thumbnails::art_image_request;

const WIDTH: u32 = 320;
const MIN_HEIGHT: u32 = 120;
const MAX_HEIGHT: u32 = 640;
const FPS: f32 = 30.;
const FRAME_EVERY: Duration = Duration::from_millis(33);
const PRESET_FRAMES: u32 = 24 * 30;
const BLEND: f32 = 0.015;
const THUMB_SIZE: (u32, u32) = (96, 54);
const HUE_BINS: usize = 12;
const PALETTE_SIZE: usize = 3;
/// Now Playing's audio-only backdrop: the JVM `blur(28.dp)` scaled to the small picture, and the same dim.
const BACKDROP_SIGMA: f32 = 2.5;
const BACKDROP_DIM: f32 = 0.36;
const WAVE_SAMPLES: usize = 1024;
const LEVELS: usize = 40;
const BASS_BANDS: usize = 5;
const RING_POINTS: usize = 128;
const RING_SEAM: usize = 8;
const RING_SPACING: f32 = 0.03;
/// On a phone's small picture the wave stands out more: it is drawn fainter there.
pub const PHONE_STRENGTH: f32 = 0.85;
const LOUDNESS_GAIN: f32 = 4.;
const SILENCE: f32 = 0.02;
/// The feedback keeps this much of the channels the preset's colour lacks: trails turn toward that colour as they fade.
const TINT_BASE: f32 = 0.8;
/// Drawing stops when nothing drew the view for this long (it is not on screen); a render restarts it.
const UNSEEN: Duration = Duration::from_secs(2);

type Rgb = (f32, f32, f32);
const WHITE: Rgb = (1., 1., 1.);

/// One look (the JVM `AmbiencePreset`): how the tunnel moves, how long trails last, the rings' colour and shape.
#[derive(Clone, Copy)]
struct Preset {
    zoom: f32,
    /// Degrees per frame.
    spin: f32,
    decay: f32,
    color: (f32, f32, f32),
    /// From the art's edge; fractions of the box's short side.
    ring_gap: f32,
    ring_amp: f32,
    rings: u32,
}

impl Preset {
    fn random(random: &mut impl Rng, palette: &[Rgb]) -> Self {
        Self {
            zoom: 1.018 + random.random::<f32>() * 0.017,
            spin: (random.random::<f32>() * 2. - 1.) * 0.4,
            decay: 0.78 + random.random::<f32>() * 0.06,
            color: palette[random.random_range(0..palette.len())],
            ring_gap: 0.005 + random.random::<f32>() * 0.02,
            ring_amp: 0.05 + random.random::<f32>() * 0.09,
            rings: 1 + random.random_range(0..2),
        }
    }

    fn toward(self, other: Self, fraction: f32) -> Self {
        let lerp = |from: f32, to: f32| from + (to - from) * fraction;
        Self {
            zoom: lerp(self.zoom, other.zoom),
            spin: lerp(self.spin, other.spin),
            decay: lerp(self.decay, other.decay),
            color: (
                lerp(self.color.0, other.color.0),
                lerp(self.color.1, other.color.1),
                lerp(self.color.2, other.color.2),
            ),
            ring_gap: lerp(self.ring_gap, other.ring_gap),
            ring_amp: lerp(self.ring_amp, other.ring_amp),
            rings: other.rings,
        }
    }
}

/// The feedback renderer (the JVM `AmbienceRenderer`); one frame per [`Renderer::step`].
struct Renderer {
    random: StdRng,
    palette: Vec<Rgb>,
    /// The thumbnail blurred, drawn dimmed under every frame.
    backdrop: Option<Pixmap>,
    /// The backdrop cover-fitted to the frame's size and dimmed: built again only for a new thumbnail or size.
    base: Option<Pixmap>,
    front: Option<Pixmap>,
    back: Option<Pixmap>,
    current: Preset,
    target: Preset,
    frames: u32,
    kick: f32,
    bass_average: f32,
    kick_cooldown: u32,
    /// How loud it is now, 0..1, smoothed: silence draws nothing.
    energy: f32,
    /// Scratch reused every frame: a ring's samples, its outline, its path.
    ring_samples: [f32; RING_POINTS],
    outline: RoundedOutline,
    ring: Option<resvg::tiny_skia::Path>,
}

impl Renderer {
    fn new() -> Self {
        let mut random = StdRng::from_rng(&mut rand::rng());
        let palette = vec![WHITE];
        let current = Preset::random(&mut random, &palette);
        Self {
            random,
            palette,
            backdrop: None,
            base: None,
            front: None,
            back: None,
            current,
            target: current,
            frames: 0,
            kick: 0.,
            bass_average: 0.,
            kick_cooldown: 0,
            energy: 0.,
            ring_samples: [0.; RING_POINTS],
            outline: RoundedOutline::default(),
            ring: None,
        }
    }

    /// The thumbnail's colours and its blurred picture: the preset leans to one colour, each ring takes the next.
    fn set_thumbnail(&mut self, palette: Vec<Rgb>, backdrop: Option<Pixmap>) {
        if !palette.is_empty() {
            self.target.color = palette[self.random.random_range(0..palette.len())];
            self.palette = palette;
        }
        self.backdrop = backdrop;
        self.base = None;
    }

    /// Sizes the buffers for a box of height/width `aspect`; a new size starts from black.
    fn resize(&mut self, aspect: f32) {
        let height = rendered_height(aspect);
        if self.front.as_ref().is_some_and(|front| front.height() == height) {
            return;
        }
        self.front = Pixmap::new(WIDTH, height).map(|mut pixmap| {
            pixmap.fill(Color::BLACK);
            pixmap
        });
        self.back = Pixmap::new(WIDTH, height);
    }

    /// `art` is where the rings start; `None` puts a square in the middle.
    /// `strength` scales the wave's alpha (`PHONE_STRENGTH` on phones).
    fn step(&mut self, wave: &[f32], levels: &[f32], art: Option<ArtFrame>, strength: f32) {
        let (Some(previous), Some(mut next)) = (self.front.take(), self.back.take()) else { return };
        self.frames += 1;
        if self.frames.is_multiple_of(PRESET_FRAMES) {
            self.target = Preset::random(&mut self.random, &self.palette);
        }
        self.current = self.current.toward(self.target, BLEND);
        let bass_bands = BASS_BANDS.min(levels.len());
        let bass = if bass_bands > 0 { levels[..bass_bands].iter().sum::<f32>() / bass_bands as f32 } else { 0. };
        self.bass_average = self.bass_average * 0.95 + bass * 0.05;
        self.kick_cooldown = self.kick_cooldown.saturating_sub(1);
        if bass > self.bass_average * 1.35 && bass > 0.25 && self.kick_cooldown == 0 {
            self.kick = 1.;
            self.kick_cooldown = 12;
        }
        let loudness = if wave.is_empty() {
            0.
        } else {
            (wave.iter().map(|sample| sample * sample).sum::<f32>() / wave.len() as f32).sqrt()
        };
        self.energy = self.energy * 0.8 + (loudness * LOUDNESS_GAIN).clamp(0., 1.) * 0.2;
        let preset = self.current;
        let (width, height) = (next.width() as f32, next.height() as f32);
        let time = self.frames as f32 / FPS;
        let short_side = width.min(height);
        let frame = art.unwrap_or(ArtFrame {
            center_x: width / 2.,
            center_y: height / 2.,
            half_width: short_side * 0.2,
            half_height: short_side * 0.2,
            corner: short_side * 0.03,
        });
        let (center_x, center_y) = (frame.center_x, frame.center_y);

        next.fill(Color::BLACK);
        let zoom = preset.zoom + 0.02 * self.kick;
        let transform = Transform::from_translate(center_x, center_y)
            .pre_rotate(preset.spin * (1. + self.kick))
            .pre_scale(zoom, zoom)
            .pre_translate(-center_x, -center_y);
        let feedback = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
        next.draw_pixmap(0, 0, previous.as_ref(), &feedback, transform, None);
        // The JVM draws the feedback through a colour matrix: each channel times decay, leaning to the colour.
        let factors = [
            preset.decay * (TINT_BASE + (1. - TINT_BASE) * preset.color.0),
            preset.decay * (TINT_BASE + (1. - TINT_BASE) * preset.color.1),
            preset.decay * (TINT_BASE + (1. - TINT_BASE) * preset.color.2),
        ];
        for pixel in next.pixels_mut() {
            let scaled = |value: u8, factor: f32| ((value as f32 * factor) as u8).min(pixel.alpha());
            *pixel = resvg::tiny_skia::PremultipliedColorU8::from_rgba(
                scaled(pixel.red(), factors[0]),
                scaled(pixel.green(), factors[1]),
                scaled(pixel.blue(), factors[2]),
                pixel.alpha(),
            )
            .unwrap_or(*pixel);
        }

        let first = self.palette.iter().position(|color| *color == self.target.color).unwrap_or(0);
        let mix = |channel: f32| channel + (1. - channel) * 0.1;
        let rings = if self.energy < SILENCE { 0 } else { preset.rings };
        for index in 0..rings {
            let (red, green, blue) =
                if index == 0 { preset.color } else { self.palette[(first + index as usize) % self.palette.len()] };
            let mut glow = Paint { blend_mode: BlendMode::Plus, anti_alias: true, ..Paint::default() };
            glow.set_color(Color::from_rgba(red, green, blue, 0.06 * self.energy * strength).unwrap_or(Color::WHITE));
            let mut core = Paint { blend_mode: BlendMode::Plus, anti_alias: true, ..Paint::default() };
            core.set_color(
                Color::from_rgba(mix(red), mix(green), mix(blue), 0.35 * self.energy * strength)
                    .unwrap_or(Color::WHITE),
            );
            let gap = (preset.ring_gap + index as f32 * RING_SPACING + 0.03 * self.kick) * short_side;
            let phase = time * 0.02 * if index % 2 == 0 { 1. } else { -1. };
            let builder = self.ring.take().map_or_else(PathBuilder::new, resvg::tiny_skia::Path::clear);
            let ring = outline_path(
                builder,
                &mut self.ring_samples,
                &mut self.outline,
                wave,
                frame,
                gap,
                preset.ring_amp * short_side,
                phase,
            );
            if let Some(path) = &ring {
                next.stroke_path(path, &glow, &Stroke { width: 4., ..Stroke::default() }, Transform::identity(), None);
                next.stroke_path(path, &core, &Stroke { width: 1.5, ..Stroke::default() }, Transform::identity(), None);
            }
            self.ring = ring;
        }
        self.kick *= 0.85;
        self.front = Some(next);
        self.back = Some(previous);
    }

    /// The last frame added over the dimmed backdrop, as gpui's BGRA bytes, with its size.
    fn bgra(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        let front = self.front.as_ref()?;
        let (width, height) = (front.width(), front.height());
        if self.base.as_ref().is_none_or(|base| base.width() != width || base.height() != height) {
            self.base = dimmed_backdrop(self.backdrop.as_ref(), width, height);
        }
        let base = self.base.as_ref()?;
        // gpui's RenderImage owns its pixels, so each shown frame is a new buffer. Plus over premultiplied pixels is
        // a saturating add of each channel, written swizzled to BGRA.
        let mut bytes = vec![0; front.data().len()];
        let pixels = front.data().as_chunks::<4>().0.iter().zip(base.data().as_chunks::<4>().0);
        for (shown, (over, under)) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
            *shown = [
                over[2].saturating_add(under[2]),
                over[1].saturating_add(under[1]),
                over[0].saturating_add(under[0]),
                over[3].saturating_add(under[3]),
            ];
        }
        Some((width, height, bytes))
    }
}

/// `backdrop` cover-fitted to `width` x `height`, as the JVM's backdrop image is drawn, and dimmed; black without one.
fn dimmed_backdrop(backdrop: Option<&Pixmap>, width: u32, height: u32) -> Option<Pixmap> {
    let mut base = Pixmap::new(width, height)?;
    base.fill(Color::BLACK);
    let Some(backdrop) = backdrop else { return Some(base) };
    let scale = (width as f32 / backdrop.width() as f32).max(height as f32 / backdrop.height() as f32);
    let left = (width as f32 - backdrop.width() as f32 * scale) / 2.;
    let top = (height as f32 - backdrop.height() as f32 * scale) / 2.;
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
    base.draw_pixmap(
        0,
        0,
        backdrop.as_ref(),
        &paint,
        Transform::from_translate(left, top).pre_scale(scale, scale),
        None,
    );
    let mut dim = Paint::default();
    dim.set_color(Color::from_rgba(0., 0., 0., BACKDROP_DIM).unwrap_or(Color::BLACK));
    if let Some(whole) = resvg::tiny_skia::Rect::from_xywh(0., 0., width as f32, height as f32) {
        base.fill_rect(whole, &dim, Transform::identity(), None);
    }
    Some(base)
}

/// Up to `PALETTE_SIZE` glow colours from a thumbnail's BGRA pixels (the JVM `thumbnailPalette`): its pixels grouped
/// into `HUE_BINS` hues, weighted by how vivid they are (dark and grey ones left out), the strongest groups averaged
/// and lifted to a bright, saturated tone. White for a picture with no colour.
fn thumbnail_palette(bgra: &[u8]) -> Vec<Rgb> {
    let mut weights = [0f32; HUE_BINS];
    let mut sums = [[0f32; 3]; HUE_BINS];
    for pixel in bgra.as_chunks::<4>().0 {
        let (red, green, blue) = (pixel[2] as f32 / 255., pixel[1] as f32 / 255., pixel[0] as f32 / 255.);
        let high = red.max(green).max(blue);
        let low = red.min(green).min(blue);
        if high < 0.15 {
            continue;
        }
        let saturation = (high - low) / high;
        if saturation < 0.2 {
            continue;
        }
        let bin = ((hue_of(red, green, blue, high, low) * HUE_BINS as f32) as usize).min(HUE_BINS - 1);
        let weight = saturation * high;
        weights[bin] += weight;
        sums[bin][0] += red * weight;
        sums[bin][1] += green * weight;
        sums[bin][2] += blue * weight;
    }
    let strongest = weights.iter().copied().fold(0., f32::max);
    if strongest <= 0. {
        return vec![WHITE];
    }
    let mut bins: Vec<usize> = (0..HUE_BINS).filter(|bin| weights[*bin] >= strongest * 0.1).collect();
    bins.sort_by(|first, second| weights[*second].total_cmp(&weights[*first]));
    bins.into_iter()
        .take(PALETTE_SIZE)
        .map(|bin| glow_color(sums[bin][0] / weights[bin], sums[bin][1] / weights[bin], sums[bin][2] / weights[bin]))
        .collect()
}

/// Hue in 0..1.
fn hue_of(red: f32, green: f32, blue: f32, high: f32, low: f32) -> f32 {
    let span = high - low;
    if span <= 0. {
        return 0.;
    }
    let sixth = if high == red {
        ((green - blue) / span).rem_euclid(6.)
    } else if high == green {
        (blue - red) / span + 2.
    } else {
        (red - green) / span + 4.
    };
    sixth / 6.
}

/// The same hue at least 0.55 saturated and 0.9 bright, so it glows on black.
fn glow_color(red: f32, green: f32, blue: f32) -> Rgb {
    let high = red.max(green).max(blue);
    let low = red.min(green).min(blue);
    let hue = hue_of(red, green, blue, high, low);
    let saturation = if high > 0. { ((high - low) / high).max(0.55) } else { 0. };
    let value = high.max(0.9);
    let chroma = value * saturation;
    let sixth = hue * 6.;
    let second = chroma * (1. - (sixth.rem_euclid(2.) - 1.).abs());
    let (r, g, b) = match (sixth as usize).min(5) {
        0 => (chroma, second, 0.),
        1 => (second, chroma, 0.),
        2 => (0., chroma, second),
        3 => (0., second, chroma),
        4 => (second, 0., chroma),
        _ => (chroma, 0., second),
    };
    let offset = value - chroma;
    (r + offset, g + offset, b + offset)
}

/// The thumbnail's BGRA pixels blurred, as the backdrop's small picture.
fn blurred_backdrop(width: u32, height: u32, bgra: &[u8]) -> Option<Pixmap> {
    let mut rgba = bgra.to_vec();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    let picture = image::RgbaImage::from_raw(width, height, rgba)?;
    let blurred = image::imageops::fast_blur(&picture, BACKDROP_SIGMA);
    let mut pixmap = Pixmap::new(width, height)?;
    pixmap.data_mut().copy_from_slice(blurred.as_raw());
    Some(pixmap)
}

/// A closed loop of `RING_POINTS` points along `frame`'s outline grown by `gap`, each pushed along the outline's
/// normal by the waveform's samples (never inside the art). `phase` (0..1) slides the samples around it.
/// `builder`, `samples` (one per point) and `outline` are scratch, reused every frame.
#[allow(clippy::too_many_arguments)]
fn outline_path(
    mut builder: PathBuilder,
    samples: &mut [f32; RING_POINTS],
    outline: &mut RoundedOutline,
    wave: &[f32],
    frame: ArtFrame,
    gap: f32,
    amplitude: f32,
    phase: f32,
) -> Option<resvg::tiny_skia::Path> {
    let count = wave.len();
    let bucket = (count / RING_POINTS).max(1);
    for (point, sample) in samples.iter_mut().enumerate() {
        *sample = if count == 0 {
            0.
        } else {
            let start = (point * bucket).min(count - 1);
            let end = (start + bucket).min(count);
            wave[start..end].iter().sum::<f32>() / (end - start) as f32
        };
    }
    // The last points ease into the first, so the loop closes without a step.
    for index in 0..RING_SEAM {
        let point = RING_POINTS - RING_SEAM + index;
        let weight = (index as f32 + 1.) / (RING_SEAM as f32 + 1.);
        samples[point] = samples[point] * (1. - weight) + samples[0] * weight;
    }
    outline.set(frame.center_x, frame.center_y, frame.half_width + gap, frame.half_height + gap, frame.corner + gap);
    for (point, sample) in samples.iter().enumerate() {
        let [x, y, normal_x, normal_y] =
            outline.at((point as f32 / RING_POINTS as f32 + phase).rem_euclid(1.) * outline.length);
        let push = (sample.clamp(-1., 1.) * amplitude).max(-gap);
        let (x, y) = (x + normal_x * push, y + normal_y * push);
        if point == 0 { builder.move_to(x, y) } else { builder.line_to(x, y) }
    }
    builder.close();
    builder.finish()
}

/// A rounded rectangle by its centre, half sizes and corner radius (the JVM `ArtFrame`).
#[derive(Clone, Copy)]
struct ArtFrame {
    center_x: f32,
    center_y: f32,
    half_width: f32,
    half_height: f32,
    corner: f32,
}

/// A rounded rectangle's outline walked by distance, clockwise from the top edge's left end (the JVM
/// `RoundedOutline`); [`Self::set`] reshapes it in place.
#[derive(Default)]
struct RoundedOutline {
    radius: f32,
    straight_x: f32,
    straight_y: f32,
    arc: f32,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    length: f32,
}

impl RoundedOutline {
    fn set(&mut self, center_x: f32, center_y: f32, half_width: f32, half_height: f32, corner: f32) {
        let radius = corner.clamp(0., half_width.min(half_height));
        let straight_x = 2. * (half_width - radius);
        let straight_y = 2. * (half_height - radius);
        let arc = PI / 2. * radius;
        *self = Self {
            radius,
            straight_x,
            straight_y,
            arc,
            left: center_x - half_width + radius,
            right: center_x + half_width - radius,
            top: center_y - half_height + radius,
            bottom: center_y + half_height - radius,
            length: 2. * straight_x + 2. * straight_y + 4. * arc,
        };
    }

    /// The point at `distance` and its outward normal: x, y, normal x, normal y.
    fn at(&self, distance: f32) -> [f32; 4] {
        let mut rest = distance;
        if rest < self.straight_x {
            return [self.left + rest, self.top - self.radius, 0., -1.];
        }
        rest -= self.straight_x;
        if rest < self.arc {
            return self.corner(self.right, self.top, -90., rest);
        }
        rest -= self.arc;
        if rest < self.straight_y {
            return [self.right + self.radius, self.top + rest, 1., 0.];
        }
        rest -= self.straight_y;
        if rest < self.arc {
            return self.corner(self.right, self.bottom, 0., rest);
        }
        rest -= self.arc;
        if rest < self.straight_x {
            return [self.right - rest, self.bottom + self.radius, 0., 1.];
        }
        rest -= self.straight_x;
        if rest < self.arc {
            return self.corner(self.left, self.bottom, 90., rest);
        }
        rest -= self.arc;
        if rest < self.straight_y {
            return [self.left - self.radius, self.bottom - rest, -1., 0.];
        }
        rest -= self.straight_y;
        self.corner(self.left, self.top, 180., rest.min(self.arc))
    }

    fn corner(&self, x: f32, y: f32, from_degrees: f32, along: f32) -> [f32; 4] {
        let angle = from_degrees.to_radians() + if self.radius > 0. { along / self.radius } else { 0. };
        let (normal_x, normal_y) = (angle.cos(), angle.sin());
        [x + normal_x * self.radius, y + normal_y * self.radius, normal_x, normal_y]
    }
}

/// Where the art sits over the ambience (the JVM `AmbienceAnchor`): the art paints `ambience_art` and the rings
/// follow its edge. Shared by the one ambience and whichever layout's art is on screen.
#[derive(Clone, Default)]
pub struct AmbienceAnchor {
    art: Rc<Cell<Option<PaintedArt>>>,
}

impl AmbienceAnchor {
    /// The art in the renderer's pixels, for a `width` × `height` renderer stretched over `ambience` (window
    /// bounds; its height is clamped, so the two axes can scale apart).
    fn frame_in(&self, ambience: Bounds<Pixels>, width: u32, height: u32) -> Option<ArtFrame> {
        let (art, corner) = self.art.get()?;
        let (box_width, box_height) = (f32::from(ambience.size.width), f32::from(ambience.size.height));
        if box_width <= 0. || box_height <= 0. || height == 0 {
            return None;
        }
        let (scale_x, scale_y) = (width as f32 / box_width, height as f32 / box_height);
        let center = art.center();
        Some(ArtFrame {
            center_x: f32::from(center.x - ambience.origin.x) * scale_x,
            center_y: f32::from(center.y - ambience.origin.y) * scale_y,
            half_width: f32::from(art.size.width) / 2. * scale_x,
            half_height: f32::from(art.size.height) / 2. * scale_y,
            corner: corner * scale_x.min(scale_y),
        })
    }
}

/// The renderer's height for a box of height/width `aspect` (the JVM `resize`), clamped.
fn rendered_height(aspect: f32) -> u32 {
    ((WIDTH as f32 * aspect).round() as u32).clamp(MIN_HEIGHT, MAX_HEIGHT)
}

/// The art's window bounds and corner radius, as last painted.
type PaintedArt = (Bounds<Pixels>, f32);

/// The JVM `Modifier.ambienceArt`: a child of the art with the art's `corner`, recording where it painted.
pub fn ambience_art(anchor: &AmbienceAnchor, corner: f32) -> impl IntoElement {
    let art = anchor.art.clone();
    canvas(|_, _, _| {}, move |bounds, _, _, _| art.set(Some((bounds, corner)))).absolute().top_0().left_0().size_full()
}

pub struct YmixAmbience {
    playback: Entity<Playback>,
    renderer: Arc<Mutex<Renderer>>,
    /// The box as last painted, in window coordinates.
    box_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    anchor: AmbienceAnchor,
    shown: Option<Arc<RenderImage>>,
    /// Frames replaced since the last render, to leave the sprite atlas there.
    replaced: Vec<Arc<RenderImage>>,
    last_render: Instant,
    drawing: bool,
    thumbnail: Option<String>,
    /// Scales the wave's alpha (the JVM `AmbienceRenderer.strength`).
    strength: f32,
    corner: f32,
    _draw: Option<Task<()>>,
    _thumbnail: Option<Task<()>>,
}

impl YmixAmbience {
    pub fn new(playback: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        // Drawn only to start or stop the frames: every other playback change would draw the screen around it.
        let observe = cx.observe(&playback, |ambience: &mut Self, playback, cx| {
            if playback.read(cx).is_playing() != ambience.drawing {
                cx.notify();
            }
        });
        observe.detach();
        Self {
            playback,
            renderer: Arc::new(Mutex::new(Renderer::new())),
            box_bounds: Rc::new(Cell::new(None)),
            anchor: AmbienceAnchor::default(),
            shown: None,
            replaced: Vec::new(),
            last_render: Instant::now(),
            drawing: false,
            thumbnail: None,
            strength: 1.,
            corner: 0.,
            _draw: None,
            _thumbnail: None,
        }
    }

    /// Handed to the art through `ambience_art`.
    pub fn anchor(&self) -> AmbienceAnchor {
        self.anchor.clone()
    }

    /// The playing track's thumbnail, the source of the colours and the backdrop; a new one is loaded small.
    /// `PHONE_STRENGTH` on phones, 1 elsewhere.
    pub fn set_strength(&mut self, strength: f32) {
        self.strength = strength;
    }

    /// The corner radius of the card it fills: the picture is clipped to it.
    pub fn set_corner(&mut self, corner: f32) {
        self.corner = corner;
    }

    pub fn set_thumbnail(&mut self, url: String, cx: &mut Context<Self>) {
        if self.thumbnail.as_ref() == Some(&url) {
            return;
        }
        let Some(loader) = cx.try_global::<GlobalImageLoader>().map(|global| global.0.clone()) else { return };
        let request = art_image_request(&url, THUMB_SIZE.0, THUMB_SIZE.1);
        self.thumbnail = Some(url);
        let renderer = self.renderer.clone();
        let executor = cx.background_executor().clone();
        self._thumbnail = Some(cx.spawn(async move |_, _| {
            let Some(loaded) = loader.load_or_null(&request).await else { return };
            let picture = loaded.render_image();
            executor
                .spawn(async move {
                    let size = picture.size(0);
                    let (Ok(width), Ok(height)) = (u32::try_from(size.width.0), u32::try_from(size.height.0)) else {
                        return;
                    };
                    let Some(bgra) = picture.as_bytes(0) else { return };
                    let palette = thumbnail_palette(bgra);
                    let backdrop = blurred_backdrop(width, height, bgra);
                    renderer.lock().unwrap_or_else(PoisonError::into_inner).set_thumbnail(palette, backdrop);
                })
                .await;
        }));
    }

    fn update_drawing(&mut self, playing: bool, cx: &mut Context<Self>) {
        if playing == self.drawing {
            return;
        }
        self.drawing = playing;
        self._draw = playing.then(|| self.draw(cx));
    }

    /// One frame every `FRAME_EVERY`, rendered off the UI thread; stops once a frame it asked to show stays
    /// undrawn for `UNSEEN` (the screen is not showing it).
    fn draw(&self, cx: &mut Context<Self>) -> Task<()> {
        let executor = cx.background_executor().clone();
        let renderer = self.renderer.clone();
        cx.spawn(async move |this, cx| {
            let mut notified_at: Option<Instant> = None;
            loop {
                executor.timer(FRAME_EVERY).await;
                let inputs = this.update(cx, |view, cx| {
                    let unseen = notified_at.is_some_and(|at| view.last_render < at && at.elapsed() > UNSEEN);
                    if unseen {
                        view.drawing = false;
                        return None;
                    }
                    let bounds = view.box_bounds.get();
                    let aspect = bounds
                        .filter(|bounds| f32::from(bounds.size.width) > 0.)
                        .map_or(9. / 16., |bounds| f32::from(bounds.size.height) / f32::from(bounds.size.width));
                    let art = bounds.and_then(|bounds| view.anchor.frame_in(bounds, WIDTH, rendered_height(aspect)));
                    Some((view.playback.read(cx).level_tap(), aspect, art, view.strength))
                });
                let Ok(Some((tap, aspect, art, strength))) = inputs else { return };
                let renderer = renderer.clone();
                let frame = executor
                    .spawn(async move {
                        let (wave, levels) = match &tap {
                            Some(tap) => (tap.wave(WAVE_SAMPLES), tap.read(LEVELS)),
                            None => (Vec::new(), Vec::new()),
                        };
                        let mut renderer = renderer.lock().unwrap_or_else(PoisonError::into_inner);
                        renderer.resize(aspect);
                        renderer.step(&wave, &levels, art, strength);
                        renderer.bgra()
                    })
                    .await;
                let Some((width, height, bytes)) = frame else { continue };
                let Some(buffer) = image::RgbaImage::from_raw(width, height, bytes) else { continue };
                let picture = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
                let applied = this.update(cx, |view, cx| {
                    if let Some(old) = view.shown.replace(picture) {
                        view.replaced.push(old);
                    }
                    if notified_at.is_none_or(|at| view.last_render >= at) {
                        notified_at = Some(Instant::now());
                    }
                    cx.notify();
                });
                if applied.is_err() {
                    return;
                }
            }
        })
    }
}

impl Render for YmixAmbience {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.last_render = Instant::now();
        for old in self.replaced.drain(..) {
            window.drop_image(old).ok();
        }
        let playing = self.playback.read(cx).is_playing();
        self.update_drawing(playing, cx);
        let box_bounds = self.box_bounds.clone();
        let corner = px(self.corner);
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .rounded(corner)
            .bg(black())
            .when_some(self.shown.clone(), |frame, picture| {
                frame.child(img(picture).absolute().inset_0().size_full().rounded(corner).object_fit(ObjectFit::Fill))
            })
            .child(
                canvas(|_, _, _| {}, move |bounds, _, _, _| box_bounds.set(Some(bounds)))
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
    }
}
