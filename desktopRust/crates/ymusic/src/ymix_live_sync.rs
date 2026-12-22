//! The player against live (the JVM `YmixLiveSync`): how far off it is, read from its position reports;
//! how long its jumps take, measured from each; and what a drift is worth. Times are a monotonic clock's
//! ms, positions are in the media.
//!
//! A report is a position read at some moment before it arrives, never after: of the last
//! `KEPT_READINGS`, each moved on to now, the furthest one is the truest. After a jump, a load or a stall
//! the player reports where it will start while its device is not running yet, so a reading counts only
//! once the position moved `MOVING_MS`.

use std::collections::VecDeque;

/// Past this, a track is out of step whatever it costs to bring it back.
pub const FAR_MS: i64 = 5_000;
const INITIAL_LOAD_MS: i64 = 1_500;
const INITIAL_SEEK_MS: i64 = 800;
const INITIAL_BUFFERED_SEEK_MS: i64 = 250;
const KEPT_READINGS: usize = 8;
const SURE_READINGS: usize = 4;
const MOVING_MS: i64 = 100;
const AGREE_MS: i64 = 100;
const AGREE_SPAN_MS: i64 = 200;
const STRAY_MS: i64 = 1_000;
const LOAD_STRAY_MS: i64 = 1_000;
const SEEK_STRAY_MS: i64 = 100;
const STRAY_WAIT_MS: i64 = 2_500;
const TOLERANCE_MS: i64 = 100;
const NUDGED_MS: i64 = 30;
const SEEK_MS: i64 = 1_000;
const SILENT_SEEK_MS: i64 = 500;
const BUFFER_SPARE_MS: i64 = 2_000;
/// The pitch is kept, and a tempo this close to the track's own goes unnoticed.
const NUDGE: f32 = 0.03;
const FAST_NUDGE: f32 = 0.05;
const NUDGE_BUFFER_MS: i64 = 3_000;
const MIN_LEFT_MS: i64 = 10_000;
const MIN_LEFT_FAR_MS: i64 = 3_000;
const MIN_SEEK_GAP_MS: i64 = 8_000;
const MAX_SEEK_GAP_MS: i64 = 120_000;
const CALM_MS: i64 = 60_000;

const KEPT_LATENCIES: usize = 5;
const MAX_LATENCY_MS: i64 = 8_000;
const MAX_GUESS_MS: i64 = 1_500;

/// How long one kind of jump takes this device (ms), from the last few measured.
pub struct JumpLatency {
    measured: VecDeque<i64>,
    /// What to expect before the first is measured.
    guess_ms: i64,
}

impl JumpLatency {
    fn new(initial_ms: i64) -> Self {
        Self { measured: VecDeque::new(), guess_ms: initial_ms }
    }

    pub fn ms(&self) -> i64 {
        let sorted = self.sorted();
        sorted.get(sorted.len() / 2).copied().unwrap_or(self.guess_ms)
    }

    /// How far apart they are; from four on, without the two extremes.
    pub fn spread_ms(&self) -> i64 {
        match self.sorted().as_slice() {
            [] | [_] => 0,
            [first, .., last] if self.measured.len() < 4 => last - first,
            [_, second, .., before_last, _] => before_last - second,
            _ => 0,
        }
    }

    fn sorted(&self) -> Vec<i64> {
        let mut sorted: Vec<i64> = self.measured.iter().copied().collect();
        sorted.sort_unstable();
        sorted
    }

    fn guess(&mut self, ms: i64) {
        self.guess_ms = self.guess_ms.max(ms.min(MAX_GUESS_MS));
    }

    fn measured(&mut self, ms: i64) {
        self.measured.push_back(ms.clamp(0, MAX_LATENCY_MS));
        if self.measured.len() > KEPT_LATENCIES {
            self.measured.pop_front();
        }
    }
}

/// Which [`JumpLatency`] a jump is measured by (the JVM holds the latency itself).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JumpKind {
    Load,
    /// A seek beyond the buffer.
    Seek,
    BufferedSeek,
}

/// Where live is on the track, where the room's play of it ends, and what of it is buffered.
#[derive(Clone, Copy)]
pub struct LivePoint {
    pub live_ms: i64,
    pub end_ms: i64,
    pub buffered_ms: i64,
    pub duration_ms: i64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LiveSeek {
    pub drift_ms: i64,
    pub kind: JumpKind,
    pub buffered: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LiveCorrection {
    /// Plays on at its normal speed.
    Hold {
        drift_ms: i64,
        why: Option<Wait>,
    },
    /// Plays a little faster or slower: nothing is cut. `why`: the drift is worth a seek that has to wait.
    Nudge {
        drift_ms: i64,
        rate: f32,
        for_ms: i64,
        why: Option<Wait>,
    },
    Seek(LiveSeek),
}

/// What a drift is waiting for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wait {
    NotBuffered,
    Backoff,
    TrackEnd,
    LowBuffer,
}

impl Wait {
    pub fn text(self) -> &'static str {
        match self {
            Wait::NotBuffered => "live is not buffered yet",
            Wait::Backoff => "a seek was just made",
            Wait::TrackEnd => "the track is about to end",
            Wait::LowBuffer => "too little is buffered to speed up",
        }
    }
}

/// What a jump turned out to be: `error_ms` off its aim, `took_ms` from the call until the sound ran.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Landing {
    pub error_ms: i64,
    pub took_ms: i64,
    pub kind: JumpKind,
}

#[derive(Clone, Copy)]
struct Reading {
    at_ms: i64,
    position_ms: i64,
}

#[derive(Clone, Copy)]
struct Jump {
    at_ms: i64,
    from_ms: Option<i64>,
    to_ms: i64,
    lead_ms: i64,
    kind: JumpKind,
    learns: bool,
    arrived: bool,
    stray_at_ms: Option<i64>,
}

pub struct YmixLiveSync {
    load_latency: JumpLatency,
    seek_latency: JumpLatency,
    buffered_seek_latency: JumpLatency,
    rate: f32,
    readings: VecDeque<Reading>,
    /// Where the player said it starts, before it ran.
    held: Option<Reading>,
    track_id: Option<String>,
    jump: Option<Jump>,
    /// The first position played without a gap up to the play-head: a seek back as far as here needs no
    /// fetch.
    played_from_ms: i64,
    seek_gap_ms: i64,
    last_seek_at_ms: Option<i64>,
    next_seek_at_ms: i64,
}

impl YmixLiveSync {
    pub fn new() -> Self {
        Self {
            load_latency: JumpLatency::new(INITIAL_LOAD_MS),
            seek_latency: JumpLatency::new(INITIAL_SEEK_MS),
            buffered_seek_latency: JumpLatency::new(INITIAL_BUFFERED_SEEK_MS),
            rate: 1.0,
            readings: VecDeque::new(),
            held: None,
            track_id: None,
            jump: None,
            played_from_ms: 0,
            seek_gap_ms: MIN_SEEK_GAP_MS,
            last_seek_at_ms: None,
            next_seek_at_ms: 0,
        }
    }

    pub fn latency(&self, kind: JumpKind) -> &JumpLatency {
        match kind {
            JumpKind::Load => &self.load_latency,
            JumpKind::Seek => &self.seek_latency,
            JumpKind::BufferedSeek => &self.buffered_seek_latency,
        }
    }

    fn latency_mut(&mut self, kind: JumpKind) -> &mut JumpLatency {
        match kind {
            JumpKind::Load => &mut self.load_latency,
            JumpKind::Seek => &mut self.seek_latency,
            JumpKind::BufferedSeek => &mut self.buffered_seek_latency,
        }
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// The gap the next seek of a playing track keeps from the last one.
    pub fn seek_gap(&self) -> i64 {
        self.seek_gap_ms
    }

    /// The position is known to move.
    pub fn reading(&self) -> bool {
        !self.readings.is_empty()
    }

    /// Two readings `AGREE_SPAN_MS` apart say the same.
    pub fn confirmed(&self) -> bool {
        self.agreeing().is_some()
    }

    /// The first reading the last one agrees with.
    fn agreeing(&self) -> Option<usize> {
        let last = *self.readings.back()?;
        self.readings.iter().position(|reading| {
            last.at_ms - reading.at_ms >= AGREE_SPAN_MS
                && (self.projected(reading, last.at_ms) - last.position_ms).abs() <= AGREE_MS
        })
    }

    /// `track_id` plays from now on; does nothing while it already does.
    pub fn track(&mut self, track_id: Option<&str>) {
        if track_id == self.track_id.as_deref() {
            return;
        }
        self.track_id = track_id.map(str::to_owned);
        self.interrupted();
        self.jump = None;
        self.played_from_ms = 0;
        self.rate = 1.0;
    }

    /// The sound stopped: the readings so far say nothing about where it goes on.
    pub fn interrupted(&mut self) {
        self.readings.clear();
        self.held = None;
    }

    /// The player was sent to `to_ms`, `lead_ms` ahead of live, by a load (`from_ms` none) or a seek. `learns`
    /// false: how long this one takes says nothing about the next, so `kind`'s latency is not taught it.
    pub fn jumped(
        &mut self,
        now_ms: i64,
        from_ms: Option<i64>,
        to_ms: i64,
        lead_ms: i64,
        kind: JumpKind,
        learns: bool,
    ) {
        self.interrupted();
        self.jump =
            Some(Jump { at_ms: now_ms, from_ms, to_ms, lead_ms, kind, learns, arrived: false, stray_at_ms: None });
        if kind != JumpKind::BufferedSeek {
            self.played_from_ms = to_ms;
        }
        self.next_seek_at_ms = self.next_seek_at_ms.max(now_ms + self.seek_gap_ms);
    }

    /// A seek that cut into a playing track: the next one waits longer, unless the last is long ago.
    pub fn cut(&mut self, now_ms: i64) {
        self.seek_gap_ms = match self.last_seek_at_ms {
            Some(last) if now_ms - last <= self.seek_gap_ms + CALM_MS => (self.seek_gap_ms * 2).min(MAX_SEEK_GAP_MS),
            _ => MIN_SEEK_GAP_MS,
        };
        self.last_seek_at_ms = Some(now_ms);
        self.next_seek_at_ms = now_ms + self.seek_gap_ms;
    }

    pub fn nudged(&mut self, now_ms: i64, rate: f32) {
        self.readings = self
            .readings
            .iter()
            .map(|reading| Reading { at_ms: now_ms, position_ms: self.projected(reading, now_ms) })
            .collect();
        self.rate = rate;
    }

    /// The playing track's position, as reported at `now_ms`. Some once, when it tells where the last jump
    /// landed.
    pub fn reported(&mut self, now_ms: i64, position_ms: i64) -> Option<Landing> {
        if self.jump.is_some() && !self.arrived(now_ms, position_ms) {
            return None;
        }
        if let Some(last) = self.readings.back()
            && (position_ms < last.position_ms - STRAY_MS || position_ms > self.projected(last, now_ms) + STRAY_MS)
        {
            self.interrupted();
        }
        let held =
            self.held.filter(|held| held.position_ms <= position_ms).unwrap_or(Reading { at_ms: now_ms, position_ms });
        self.held = Some(held);
        if position_ms - held.position_ms < MOVING_MS {
            return None;
        }
        self.readings.push_back(Reading { at_ms: now_ms, position_ms });
        if self.readings.len() > KEPT_READINGS {
            self.readings.pop_front();
        }
        let agreeing = self.agreeing()?;
        let landed = self.jump.take()?;
        // Those before it were read while the device was still starting.
        self.readings.drain(..agreeing);
        let reached_ms = self.position_ms(now_ms)?;
        let took_ms = now_ms - landed.at_ms - (reached_ms - landed.to_ms);
        if landed.learns {
            self.latency_mut(landed.kind).measured(took_ms);
        }
        // What the device needed to start its sound is most of a seek that fetches nothing.
        self.buffered_seek_latency.guess(now_ms - held.at_ms - (reached_ms - held.position_ms));
        Some(Landing { error_ms: landed.lead_ms - took_ms, took_ms, kind: landed.kind })
    }

    /// Whether a position is past the pending jump. One from before it can still come, and a load first
    /// reports the start of the media; a player that stays elsewhere for `STRAY_WAIT_MS` went there, and
    /// that jump teaches nothing.
    fn arrived(&mut self, now_ms: i64, position_ms: i64) -> bool {
        let Some(jump) = &mut self.jump else { return true };
        if jump.arrived {
            return true;
        }
        let tolerance = if jump.from_ms.is_none() { LOAD_STRAY_MS } else { SEEK_STRAY_MS };
        let onward = jump.to_ms + (now_ms - jump.at_ms);
        let still_before = jump.from_ms.is_some_and(|from_ms| from_ms > jump.to_ms && position_ms >= from_ms);
        jump.arrived = position_ms >= jump.to_ms - tolerance && position_ms <= onward + tolerance && !still_before;
        if jump.arrived {
            return true;
        }
        let stray_at_ms = *jump.stray_at_ms.get_or_insert(now_ms);
        if now_ms - stray_at_ms < STRAY_WAIT_MS {
            return false;
        }
        self.jump = None;
        true
    }

    fn projected(&self, reading: &Reading, now_ms: i64) -> i64 {
        reading.position_ms + ((now_ms - reading.at_ms) as f64 * f64::from(self.rate)) as i64
    }

    /// Where the player is, none until that is known.
    pub fn position_ms(&self, now_ms: i64) -> Option<i64> {
        self.readings.iter().map(|reading| self.projected(reading, now_ms)).max()
    }

    /// What a playing track gets: the smallest correction that brings it back, or keeps it close until one
    /// can.
    pub fn correction(&self, now_ms: i64, live: LivePoint) -> LiveCorrection {
        let Some(position_ms) = self.position_ms(now_ms) else {
            return LiveCorrection::Hold { drift_ms: 0, why: None };
        };
        let drift_ms = position_ms - live.live_ms;
        let off = drift_ms.abs();
        let nudging = self.rate != 1.0;
        if off <= (if nudging { NUDGED_MS } else { TOLERANCE_MS }) || (nudging && (self.rate > 1.0) == (drift_ms > 0)) {
            return LiveCorrection::Hold { drift_ms, why: None };
        }
        let mut why = None;
        let threshold = self.worth_seeking(SEEK_MS, JumpKind::BufferedSeek);
        if self.readings.len() >= SURE_READINGS
            && self.readings.iter().all(|reading| (self.projected(reading, now_ms) - live.live_ms).abs() > threshold)
        {
            let seek = self.seek(drift_ms, live);
            why = if self.at_end(&seek, live) {
                Some(Wait::TrackEnd)
            } else if !seek.buffered && off <= FAR_MS {
                Some(Wait::NotBuffered)
            } else if now_ms < self.next_seek_at_ms {
                Some(Wait::Backoff)
            } else {
                return LiveCorrection::Seek(seek);
            };
        }
        if drift_ms < 0 && live.buffered_ms - position_ms < NUDGE_BUFFER_MS && !buffered_to_end(live) {
            return LiveCorrection::Hold { drift_ms, why: why.or(Some(Wait::LowBuffer)) };
        }
        let nudge = if off > SEEK_MS { FAST_NUDGE } else { NUDGE };
        LiveCorrection::Nudge {
            drift_ms,
            rate: if drift_ms < 0 { 1.0 + nudge } else { 1.0 - nudge },
            for_ms: (off as f32 / nudge) as i64,
            why,
        }
    }

    /// The seek a player that is silent anyway is worth, `position_ms` being where it is: nothing audible is
    /// cut.
    pub fn silent_seek(&self, position_ms: i64, live: LivePoint) -> Option<LiveSeek> {
        let seek = self.seek(position_ms - live.live_ms, live);
        (seek.drift_ms.abs() > self.worth_seeking(SILENT_SEEK_MS, seek.kind) && !self.at_end(&seek, live))
            .then_some(seek)
    }

    /// The seek of a track stalled at `position_ms`: it has nothing to play there, so past [`FAR_MS`] it may
    /// as well wait at live.
    pub fn stalled_seek(&self, now_ms: i64, position_ms: i64, live: LivePoint) -> Option<LiveSeek> {
        let seek = self.seek(position_ms - live.live_ms, live);
        (seek.drift_ms < -FAR_MS && !self.at_end(&seek, live) && now_ms >= self.next_seek_at_ms).then_some(seek)
    }

    /// A seek costs its latency in silence and lands within its spread: a drift near either is better played
    /// out.
    fn worth_seeking(&self, least_ms: i64, kind: JumpKind) -> i64 {
        let latency = self.latency(kind);
        least_ms.max(latency.ms()).max(latency.spread_ms()).min(FAR_MS)
    }

    fn seek(&self, drift_ms: i64, live: LivePoint) -> LiveSeek {
        let target = live.live_ms + self.buffered_seek_latency.ms();
        let buffered =
            target >= self.played_from_ms && (target + BUFFER_SPARE_MS < live.buffered_ms || buffered_to_end(live));
        LiveSeek { drift_ms, kind: if buffered { JumpKind::BufferedSeek } else { JumpKind::Seek }, buffered }
    }

    /// Too little of the track is left after `seek` to be worth it; the next one starts at live anyway.
    fn at_end(&self, seek: &LiveSeek, live: LivePoint) -> bool {
        let least_left = if seek.drift_ms.abs() > FAR_MS { MIN_LEFT_FAR_MS } else { MIN_LEFT_MS };
        live.end_ms - live.live_ms - self.latency(seek.kind).ms() < least_left
    }
}

fn buffered_to_end(live: LivePoint) -> bool {
    live.duration_ms > 0 && live.buffered_ms >= live.duration_ms - BUFFER_SPARE_MS
}
