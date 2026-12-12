//! The player's ymix live mode (the JVM `YmixLive`): while following, the queue is the watched room's
//! track at the live position (`server_now - starts_at`, then its prefetched next).
//!
//! Getting to the live position is an alignment ([`YmixLive::align`]), aiming within
//! `ALIGN_TOLERANCE_MS` of it: a load starts muted, aimed ahead by how far live moves while a track
//! loads; once it plays, a track still off is seeked ahead by how far such seeks land behind. A target
//! already buffered is seeked at once, audibly (a near-free jump); one beyond the buffer is seeked
//! muted, then the volume fades in. The leads are learned from where each load and seek actually
//! landed, and the position is the last reported one moved on by the time since
//! ([`YmixLive::position_now_ms`]). While following, every `DRIFT_CHECK` (not in a track's first
//! `TRACK_SETTLE_MS`) a drift past the tolerance is aligned when the live position is buffered, else past
//! `MAX_DRIFT_MS`; and a track other than the room's `now` (a `now` that came mid-transition) is replaced
//! by it.
//!
//! A play's skipped intro and outro (`skip_start_ms`, `skip_end_ms`, decided by the server) are the
//! player's skip segments for everybody, whatever their own SponsorBlock setting; the live position
//! starts past the intro, and `live_play` lets the UI show the trimmed length
//! ([`live_shown`]). The volume fades out `FADE_OUT_LEAD_MS` before the player's own copy of a play
//! ends, wherever the room is, and stays down through the switch, the intro skip and the alignment of
//! the next, which fades it back in: the one its `now` starts, or, when that comes `NOW_GRACE_MS`
//! late, the one the player's own switch to it starts.
//! Pausing leaves live (`behind`, "Back to live"). Replacing the live queue with any other ends live
//! mode. A live track the player fails on is reported once.
//!
//! The room is held while a ymix screen is in sight ([`YmixLive::set_screen_shown`]) or live mode follows
//! it, and left `LEAVE_AFTER` after neither does.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::future::{Either, select};
use gpui_kit::*;
use tokio::sync::watch;
use ym_common::log::Logger;
use ym_engine::yt::YtThumb;
use ym_ymix::{YmixPlay, YmixRoom, YmixRoomState};

use crate::graph::{AppGraph, on_core};
use crate::playback::{Playback, PlaybackState, QueueItem, Source};

/// Every queue live mode makes is `ymix:<roomId>`; any other queue means the user left live.
pub const YMIX_QUEUE_PREFIX: &str = "ymix:";

const DRIFT_CHECK: Duration = Duration::from_millis(2_000);
const MAX_DRIFT_MS: i64 = 1_000;
const TRACK_SETTLE_MS: i64 = 3_000;
const ALIGN_TOLERANCE_MS: i64 = 100;
const MAX_ALIGN_SEEKS: u32 = 3;
const ALIGN_TIMEOUT: Duration = Duration::from_millis(15_000);
const SEEK_SETTLE: Duration = Duration::from_millis(300);
const BUFFERED_SEEK_SETTLE: Duration = Duration::from_millis(100);
const MAX_REPORT_GAP_MS: i64 = 1_500;
const INITIAL_BUFFERED_SEEK_LEAD_MS: i64 = 50;
const PROGRESS_WAIT: Duration = Duration::from_millis(1_000);
const INITIAL_LOAD_LEAD_MS: i64 = 1_500;
const INITIAL_SEEK_LEAD_MS: i64 = 300;
const MAX_LEAD_MS: i64 = 6_000;
const FADE: Duration = Duration::from_millis(600);
const FADE_OUT: Duration = Duration::from_millis(800);
const FADE_OUT_LEAD_MS: i64 = 1_000;
const FADE_STEPS: u32 = 12;
/// How long past a play's start the room's `now` for it may come before the player's own switch to it
/// aligns it.
const NOW_GRACE_MS: i64 = 2_000;
/// Long enough that a quick trip away keeps the room's socket and state.
const LEAVE_AFTER: Duration = Duration::from_secs(60);

/// The process's live mode, for the views that lock their seek and skip controls while it follows.
pub struct YmixLiveHandle(pub Entity<YmixLive>);

impl Global for YmixLiveHandle {}

/// The player follows a ymix room: seek, skip and rewind controls are off (the JVM `LocalLiveLocked`).
pub fn live_locked(cx: &App) -> bool {
    cx.try_global::<YmixLiveHandle>().is_some_and(|handle| handle.0.read(cx).following())
}

/// `position_ms` / `duration_ms` as shown while following a room (the JVM `Progress.liveShown`): the
/// play's skipped intro and outro left out, so the progress runs over the trimmed length as if they
/// were not there. Unchanged otherwise.
pub fn live_shown(position_ms: i64, duration_ms: i64, cx: &App) -> (i64, i64) {
    let Some(live) = cx.try_global::<YmixLiveHandle>().map(|handle| handle.0.read(cx)) else {
        return (position_ms, duration_ms);
    };
    match live.live_play.as_ref() {
        Some(play) if live.following && (play.skip_start_ms != 0 || play.skip_end_ms != 0) => {
            let length = play.playable_ms().max(1);
            ((position_ms - play.skip_start_ms).clamp(0, length), length)
        }
        _ => (position_ms, duration_ms),
    }
}

/// Redraws the view whenever live mode starts or stops following.
pub fn observe_lock<V: 'static>(cx: &mut Context<V>) -> Subscription {
    observe_live(cx, |_, cx| cx.notify())
}

/// Runs `changed` whenever live mode changes, or ymix's service brings, replaces or takes away the
/// process's live mode (the JVM `AppGraph.ymixFollowing`).
pub fn observe_live<V: 'static>(
    cx: &mut Context<V>,
    changed: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Subscription {
    let changed: LiveChanged<V> = Rc::new(changed);
    let mut _observing = observe_current_live(&changed, cx);
    cx.observe_global::<YmixLiveHandle>(move |view, cx| {
        _observing = observe_current_live(&changed, cx);
        changed(view, cx);
    })
}

type LiveChanged<V> = Rc<dyn Fn(&mut V, &mut Context<V>)>;

fn observe_current_live<V: 'static>(changed: &LiveChanged<V>, cx: &mut Context<V>) -> Option<Subscription> {
    let live = cx.try_global::<YmixLiveHandle>()?.0.clone();
    let changed = changed.clone();
    Some(cx.observe(&live, move |view, _, cx| changed(view, cx)))
}

pub fn ymix_thumbnail_url(video_id: &str) -> String {
    format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg")
}

/// The JVM `YmixPlay.toItem`.
pub fn play_item(play: &YmixPlay) -> QueueItem {
    QueueItem {
        source: Source::YouTube(play.video_id.clone()),
        title: play.title.clone(),
        artist: Some(play.channel.clone()),
        duration_ms: Some(play.duration_ms),
        duration_label: Some(crate::mini_player::clock(play.playable_ms())),
        thumbs: vec![YtThumb { url: ymix_thumbnail_url(&play.video_id), w: None, h: None }],
        media_id: None,
        history_code: None,
        youtube_vid: None,
        loudness_gain_db: None,
        live: false,
    }
}

pub struct YmixLive {
    playback: Entity<Playback>,
    room: Arc<YmixRoom>,
    log: Logger,
    following: bool,
    screen_shown: bool,
    /// A screen in sight or live mode holds the room.
    held: bool,
    /// The room's leave while nothing holds it; dropping it cancels it.
    _leave: Option<Task<()>>,
    behind: bool,
    loaded_seq: Option<i64>,
    loaded_at: Instant,
    reported_seq: Option<i64>,
    /// The room and track last seen, and the next: each acts on a change only.
    seen_now: (Option<String>, Option<YmixPlay>),
    seen_next: Option<YmixPlay>,
    previous_queue_id: Option<String>,
    /// The player's current video last seen: a prefetched next's trim applies from its first moment.
    seen_video: Option<String>,
    /// The room's play the player is on while following: its trim is what the UI's progress leaves out.
    live_play: Option<YmixPlay>,
    fade_out_job: Option<Task<()>>,
    /// The running alignment; dropping it cancels it.
    align_job: Option<Task<()>>,
    /// The volume is faded out for an alignment; whichever alignment runs next fades it back in.
    silenced: bool,
    /// How far live moves while a track loads (ms), learned from where each load landed.
    load_lead_ms: i64,
    /// How far a seek beyond the buffer lands behind its target (ms), learned from each such seek.
    seek_lead_ms: i64,
    /// How far a seek within the buffer lands behind its target (ms), learned from each such seek.
    buffered_seek_lead_ms: i64,
    /// The position the player last reported and when: [`Self::position_now_ms`] moves it on from there.
    reported_position_ms: i64,
    progress_at: Instant,
    /// Ticks on every playback change, for the alignment's waits.
    changes: watch::Sender<()>,
    _observe: Subscription,
    /// The drift check, while following.
    _drift: Option<Task<()>>,
}

impl YmixLive {
    pub fn new(playback: Entity<Playback>, room: Arc<YmixRoom>, cx: &mut Context<Self>) -> Self {
        let log = cx.global::<AppGraph>().log.fork("ymix-live");
        crate::ymusic_account_dialog::follow(room.subscribe(), cx, |live: &mut Self, state, cx| {
            live.room_changed(state, cx);
        });
        let observe = cx.observe(&playback, |live, playback, cx| live.playback_changed(&playback, cx));
        let state = room.state();
        let previous_queue_id = Some(playback.read(cx).queue_id.clone()).filter(|queue_id| !queue_id.is_empty());
        let reported_position_ms = playback.read(cx).position_ms;
        let seen_video = playback.read(cx).current().and_then(QueueItem::video_id).map(str::to_owned);
        Self {
            playback,
            room,
            log,
            following: false,
            screen_shown: false,
            held: false,
            _leave: None,
            behind: false,
            loaded_seq: None,
            loaded_at: Instant::now(),
            reported_seq: None,
            seen_now: (state.room_id.clone(), state.now.clone()),
            seen_next: state.next.clone(),
            previous_queue_id,
            seen_video,
            live_play: None,
            fade_out_job: None,
            align_job: None,
            silenced: false,
            load_lead_ms: INITIAL_LOAD_LEAD_MS,
            seek_lead_ms: INITIAL_SEEK_LEAD_MS,
            buffered_seek_lead_ms: INITIAL_BUFFERED_SEEK_LEAD_MS,
            reported_position_ms,
            progress_at: Instant::now(),
            changes: watch::Sender::new(()),
            _observe: observe,
            _drift: None,
        }
    }

    /// The player plays the room. Seeking and skipping are off while true.
    pub fn following(&self) -> bool {
        self.following
    }

    /// Following, but paused off the live position.
    pub fn behind(&self) -> bool {
        self.behind
    }

    /// Plays the room from its live position.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        if !self.following {
            self._drift = Some(Self::check_drift(cx));
        }
        self.following = true;
        self.behind = false;
        self.sync_hold(cx);
        if let Some(now) = self.room.state().now.clone() {
            self.load(&now, true, cx);
        }
        cx.notify();
    }

    /// Back to the live position after a pause.
    pub fn back_to_live(&mut self, cx: &mut Context<Self>) {
        if !self.following {
            return self.start(cx);
        }
        self.behind = false;
        cx.notify();
        let Some(now) = self.room.state().now.clone() else { return };
        if self.current_is_live(cx) && self.loaded_seq == Some(now.seq) {
            self.playback.update(cx, |playback, cx| playback.play(cx));
            self.align(&now, true, false, cx);
        } else {
            self.load(&now, true, cx);
        }
    }

    fn room_changed(&mut self, state: Arc<YmixRoomState>, cx: &mut Context<Self>) {
        let seen_now = (state.room_id.clone(), state.now.clone());
        if seen_now != self.seen_now {
            self.seen_now = seen_now;
            if self.following
                && !self.behind
                && let Some(now) = &state.now
            {
                self.load(now, false, cx);
            }
        }
        if state.next != self.seen_next {
            self.seen_next = state.next.clone();
            if self.following
                && let Some(next) = &state.next
            {
                self.queue_next(next, cx);
            }
        }
    }

    fn playback_changed(&mut self, playback: &Entity<Playback>, cx: &mut Context<Self>) {
        self.changes.send_replace(());
        let position = playback.read(cx).position_ms;
        if position != self.reported_position_ms {
            self.reported_position_ms = position;
            self.progress_at = Instant::now();
        }
        let queue_id = Some(playback.read(cx).queue_id.clone()).filter(|queue_id| !queue_id.is_empty());
        if queue_id != self.previous_queue_id {
            let left = self.previous_queue_id.as_ref().is_some_and(|previous| previous.starts_with(YMIX_QUEUE_PREFIX))
                && !queue_id.as_ref().is_some_and(|queue_id| queue_id.starts_with(YMIX_QUEUE_PREFIX));
            self.previous_queue_id = queue_id;
            if self.following && left {
                self.stop_following(cx);
            }
        }
        let video = playback.read(cx).current().and_then(QueueItem::video_id).map(str::to_owned);
        if video != self.seen_video {
            self.seen_video = video.clone();
            if self.following
                && self.current_is_live(cx)
                && let Some(video_id) = video
            {
                let state = self.room.state();
                if let Some(play) =
                    [&state.now, &state.next].into_iter().flatten().find(|play| play.video_id == video_id)
                {
                    self.arm_trim(play, cx);
                    // Down from the outro's fade: its `now` aligns it, else this, once `now` is late.
                    if self.silenced && self.align_job.is_none() {
                        self.align_not_before(play, false, false, Some(play.starts_at + NOW_GRACE_MS), cx);
                    }
                }
            }
        }
        if !self.following {
            return;
        }
        let state = playback.read(cx).state.clone();
        if let PlaybackState::Prepared { play_when_ready, buffering: false, ended: false } = state {
            let behind = !play_when_ready;
            if behind != self.behind {
                self.behind = behind;
                cx.notify();
            }
        }
        let PlaybackState::Error(failure) = state else { return };
        if !self.current_is_live(cx) {
            return;
        }
        // The prefetched next can fail before its `now` comes: the seq is the failing item's own.
        let Some(failed) = playback.read(cx).current().and_then(QueueItem::video_id).map(str::to_owned) else {
            return;
        };
        let room_state = self.room.state();
        let seq = room_state
            .now
            .as_ref()
            .filter(|play| play.video_id == failed)
            .or(room_state.next.as_ref().filter(|play| play.video_id == failed));
        if let Some(seq) = seq.map(|play| play.seq)
            && Some(seq) != self.reported_seq
        {
            self.reported_seq = Some(seq);
            self.log.warn(&format!("ymix: live track seq={seq} failed to play: {}", failure.code), None);
            let room = self.room.clone();
            cx.background_executor().spawn(on_core(cx, async move { room.report_unplayable(seq).await })).detach();
        }
    }

    /// Ends live mode, the player keeping its track: the room is going away (the JVM `stop`).
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if self.following {
            self.stop_following(cx);
        }
    }

    fn stop_following(&mut self, cx: &mut Context<Self>) {
        self.following = false;
        self._drift = None;
        self.behind = false;
        self.loaded_seq = None;
        self.align_job = None;
        self.fade_out_job = None;
        self.live_play = None;
        self.silenced = false;
        self.playback.update(cx, |playback, cx| {
            playback.set_fade_gain(1.0);
            playback.clear_skip_segments();
            cx.notify();
        });
        self.sync_hold(cx);
        cx.notify();
    }

    /// A ymix screen came into sight (shown, the window started) or left it: the JVM `holdOnScreen`.
    pub fn set_screen_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.screen_shown = shown;
        self.sync_hold(cx);
    }

    fn sync_hold(&mut self, cx: &mut Context<Self>) {
        let held = self.screen_shown || self.following;
        if held == self.held {
            return;
        }
        self.held = held;
        self._leave = (!held).then(|| {
            let room = self.room.clone();
            cx.spawn(async move |_, cx| {
                cx.background_executor().timer(LEAVE_AFTER).await;
                room.leave();
            })
        });
    }

    fn load(&mut self, play: &YmixPlay, force: bool, cx: &mut Context<Self>) {
        let current = self.playback.read(cx).current().and_then(QueueItem::video_id).map(str::to_owned);
        // The prefetched next became current on its own: aligned only if it is off.
        if !force && current.as_deref() == Some(play.video_id.as_str()) && self.current_is_live(cx) {
            self.loaded_seq = Some(play.seq);
            self.loaded_at = Instant::now();
            self.arm_trim(play, cx);
            self.align(play, false, false, cx);
            return;
        }
        let state = self.room.state();
        let Some(room_id) = state.room_id.clone() else { return };
        self.loaded_seq = Some(play.seq);
        self.loaded_at = Instant::now();
        let mut items = vec![play_item(play)];
        if let Some(next) = state.next.as_ref().filter(|next| next.seq > play.seq) {
            items.push(play_item(next));
        }
        self.silence(cx);
        let start = (self.live_position_ms(play) + self.load_lead_ms).min(play.media_end_ms());
        let queue_id = format!("{YMIX_QUEUE_PREFIX}{room_id}");
        let with_next = items.len() > 1;
        self.playback.update(cx, |playback, cx| {
            playback.set_queue(items, start, queue_id, cx);
            if with_next {
                playback.preload_next(cx);
            }
        });
        self.arm_trim(play, cx);
        self.align(play, true, true, cx);
    }

    /// `play` is the player's current track: its skipped intro and outro become the player's skip
    /// segments, `live_play` shows its trim, and the volume is set to fade out `FADE_OUT_LEAD_MS` before
    /// the player's own copy of it ends.
    fn arm_trim(&mut self, play: &YmixPlay, cx: &mut Context<Self>) {
        let Some(key) = self
            .playback
            .read(cx)
            .current()
            .filter(|item| item.video_id() == Some(play.video_id.as_str()))
            .map(QueueItem::key)
        else {
            return;
        };
        if self.live_play.as_ref() != Some(play) {
            self.live_play = Some(play.clone());
            cx.notify();
        }
        let segments: Vec<(i64, i64)> = [
            (play.skip_start_ms > 0).then_some((0, play.skip_start_ms)),
            (play.skip_end_ms > 0).then(|| (play.media_end_ms(), play.media_end_ms() + play.skip_end_ms)),
        ]
        .into_iter()
        .flatten()
        .collect();
        self.playback.update(cx, |playback, cx| {
            if segments.is_empty() {
                playback.clear_skip_segments();
            } else {
                playback.set_skip_segments(key, segments);
            }
            cx.notify();
        });
        let play = play.clone();
        self.fade_out_job = Some(cx.spawn(async move |this, cx| {
            if !Self::await_outro(&this, &play, cx).await {
                return;
            }
            let fading = this.update(cx, |live, cx| {
                let playing =
                    live.playback.read(cx).current().and_then(QueueItem::video_id) == Some(play.video_id.as_str());
                if !live.following || !playing || live.align_job.is_some() {
                    return false;
                }
                live.silenced = true;
                true
            });
            if !matches!(fading, Ok(true)) {
                return;
            }
            for step in (0..FADE_STEPS).rev() {
                let gain = step as f32 / FADE_STEPS as f32;
                if this.update(cx, |live, cx| live.set_fade_gain(gain, cx)).is_err() {
                    return;
                }
                cx.background_executor().timer(FADE_OUT / FADE_STEPS).await;
            }
        }));
    }

    /// Until the player's own copy of `play` plays `FADE_OUT_LEAD_MS` before its trimmed end, where its
    /// outro skip fires: a listener behind the room hears theirs out. Counted from each position
    /// reported while it plays; false once live mode is gone.
    async fn await_outro(this: &WeakEntity<Self>, play: &YmixPlay, cx: &mut AsyncApp) -> bool {
        let Ok((mut changes, armed_position)) =
            this.read_with(cx, |live, cx| (live.changes.subscribe(), live.playback.read(cx).position_ms))
        else {
            return false;
        };
        // A position from before the call can still be the previous track's.
        let mut fresh = false;
        let mut counted = None;
        let mut fade_at = None;
        loop {
            let Ok((playing, position)) = this.read_with(cx, |live, cx| {
                let playback = live.playback.read(cx);
                let playing = matches!(
                    playback.state,
                    PlaybackState::Prepared { play_when_ready: true, buffering: false, ended: false }
                ) && playback.current().and_then(QueueItem::video_id) == Some(play.video_id.as_str());
                (playing, playback.position_ms)
            }) else {
                return false;
            };
            fresh |= position != armed_position;
            let counting = (fresh && playing).then_some(position);
            if counting != counted {
                counted = counting;
                fade_at = counting.map(|position| {
                    let until_fade = (play.media_end_ms() - FADE_OUT_LEAD_MS - position).max(0) as u64;
                    Instant::now() + Duration::from_millis(until_fade)
                });
            }
            let changed = std::pin::pin!(changes.changed());
            let Some(fade_at) = fade_at else {
                if changed.await.is_err() {
                    return false;
                }
                continue;
            };
            let timer = cx.background_executor().timer(fade_at.saturating_duration_since(Instant::now()));
            match select(changed, timer).await {
                Either::Left((Ok(()), _)) => {}
                Either::Left((Err(_), _)) => return false,
                Either::Right(_) => return true,
            }
        }
    }

    /// Brings `play` to the live position: waits until it plays, seeks it (muted) when more than
    /// `ALIGN_TOLERANCE_MS` off, learning the leads from where it lands, then fades the volume in.
    /// `muted`: the volume is already down (a load); `after_load`: the first landing teaches
    /// `load_lead_ms`.
    fn align(&mut self, play: &YmixPlay, muted: bool, after_load: bool, cx: &mut Context<Self>) {
        self.align_not_before(play, muted, after_load, None, cx);
    }

    /// [`Self::align`], waiting first for the server time `not_before` (the JVM `align`'s `notBefore`).
    fn align_not_before(
        &mut self,
        play: &YmixPlay,
        muted: bool,
        after_load: bool,
        not_before: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        self.align_job = None;
        if muted {
            self.silence(cx);
        }
        let play = play.clone();
        let room = self.room.clone();
        self.align_job = Some(cx.spawn(async move |this, cx| {
            if let Some(not_before) = not_before {
                let wait = Duration::from_millis((not_before - room.server_now()).max(0) as u64);
                cx.background_executor().timer(wait).await;
            }
            Self::seek_to_live(&this, &play, after_load, cx).await;
            if this.read_with(cx, |live, _| live.silenced).unwrap_or(false) {
                for step in 1..=FADE_STEPS {
                    let gain = step as f32 / FADE_STEPS as f32;
                    if this.update(cx, |live, cx| live.set_fade_gain(gain, cx)).is_err() {
                        return;
                    }
                    cx.background_executor().timer(FADE / FADE_STEPS).await;
                }
            }
            this.update(cx, |live, _| {
                live.silenced = false;
                live.align_job = None;
            })
            .ok();
        }));
    }

    async fn seek_to_live(this: &WeakEntity<Self>, play: &YmixPlay, after_load: bool, cx: &mut AsyncApp) {
        if !Self::await_playing(this, play, cx).await {
            return;
        }
        let Ok(mut landed) = this.update(cx, |live, cx| {
            let landed = live.off_live(play, cx);
            if after_load {
                live.load_lead_ms = learn(live.load_lead_ms, landed);
            }
            landed
        }) else {
            return;
        };
        let mut seeks = 0;
        while landed.abs() > ALIGN_TOLERANCE_MS && seeks < MAX_ALIGN_SEEKS {
            let Ok(buffered) = this.update(cx, |live, cx| {
                let buffered = live.buffered(live.live_position_ms(play) + live.buffered_seek_lead_ms, cx);
                let lead = if buffered { live.buffered_seek_lead_ms } else { live.seek_lead_ms };
                if !buffered {
                    live.silence(cx);
                }
                live.log.info(&format!("ymix: {landed}ms off live, seeking ahead by {lead}ms (buffered={buffered})"));
                let target = (live.live_position_ms(play) + lead).min(play.media_end_ms());
                live.playback.update(cx, |playback, cx| playback.seek(target, cx));
                buffered
            }) else {
                return;
            };
            seeks += 1;
            cx.background_executor().timer(if buffered { BUFFERED_SEEK_SETTLE } else { SEEK_SETTLE }).await;
            if !Self::await_playing(this, play, cx).await {
                return;
            }
            let Ok(next) = this.update(cx, |live, cx| {
                let landed = live.off_live(play, cx);
                if buffered {
                    live.buffered_seek_lead_ms = learn(live.buffered_seek_lead_ms, landed);
                } else {
                    live.seek_lead_ms = learn(live.seek_lead_ms, landed);
                }
                landed
            }) else {
                return;
            };
            landed = next;
        }
    }

    /// Until `play` is the current track, playing and not buffering, with a fresh position; false on
    /// timeout.
    async fn await_playing(this: &WeakEntity<Self>, play: &YmixPlay, cx: &mut AsyncApp) -> bool {
        let deadline = Instant::now() + ALIGN_TIMEOUT;
        let playing = Self::wait_until(this, deadline, cx, |live, cx| {
            let playback = live.playback.read(cx);
            matches!(playback.state, PlaybackState::Prepared { play_when_ready: true, buffering: false, ended: false })
                && playback.current().and_then(QueueItem::video_id) == Some(play.video_id.as_str())
        })
        .await;
        if !playing {
            return false;
        }
        let Ok(before) = this.read_with(cx, |live, cx| live.playback.read(cx).position_ms) else { return false };
        let fresh = deadline.min(Instant::now() + PROGRESS_WAIT);
        Self::wait_until(this, fresh, cx, |live, cx| live.playback.read(cx).position_ms != before).await;
        Instant::now() < deadline
    }

    /// Until `ready` holds, checked again on every playback change; false once `deadline` passes first.
    async fn wait_until(
        this: &WeakEntity<Self>,
        deadline: Instant,
        cx: &mut AsyncApp,
        ready: impl Fn(&Self, &App) -> bool,
    ) -> bool {
        let Ok(mut changes) = this.read_with(cx, |live, _| live.changes.subscribe()) else { return false };
        let mut timeout = cx.background_executor().timer(deadline.saturating_duration_since(Instant::now()));
        loop {
            match this.read_with(cx, |live, cx| ready(live, cx)) {
                Ok(true) => return true,
                Ok(false) => {}
                Err(_) => return false,
            }
            let changed = std::pin::pin!(changes.changed());
            match select(changed, &mut timeout).await {
                Either::Left((Ok(()), _)) => {}
                _ => return false,
            }
        }
    }

    /// The player's position less the live one: negative behind, positive ahead.
    fn off_live(&self, play: &YmixPlay, cx: &App) -> i64 {
        self.position_now_ms(cx) - self.live_position_ms(play)
    }

    /// The last reported position, moved on by the time since while playing: reports come only so often.
    fn position_now_ms(&self, cx: &App) -> i64 {
        let playback = self.playback.read(cx);
        let playing =
            matches!(playback.state, PlaybackState::Prepared { play_when_ready: true, buffering: false, ended: false });
        if playing {
            playback.position_ms + (self.progress_at.elapsed().as_millis() as i64).min(MAX_REPORT_GAP_MS)
        } else {
            playback.position_ms
        }
    }

    /// `position_ms` is ahead of the play-head and within what is buffered: a seek there needs no fetch.
    fn buffered(&self, position_ms: i64, cx: &App) -> bool {
        let playback = self.playback.read(cx);
        position_ms >= playback.position_ms && position_ms < playback.buffered_ms
    }

    fn set_fade_gain(&self, gain: f32, cx: &mut Context<Self>) {
        self.playback.update(cx, |playback, _| playback.set_fade_gain(gain));
    }

    fn silence(&mut self, cx: &mut Context<Self>) {
        self.silenced = true;
        self.set_fade_gain(0.0, cx);
    }

    /// `next` comes at lock-in, about 20 s before the end: the player prepares it from then, so the
    /// switch is immediate.
    fn queue_next(&mut self, next: &YmixPlay, cx: &mut Context<Self>) {
        if !self.current_is_live(cx) {
            return;
        }
        let playback = self.playback.read(cx);
        let queued = playback.queue.iter().skip(playback.index + 1).any(|item| item.video_id() == Some(&next.video_id));
        let item = (!queued).then(|| play_item(next));
        self.playback.update(cx, |playback, cx| {
            if let Some(item) = item {
                playback.queue_last(vec![item], true, cx);
            }
            playback.preload_next(cx);
        });
    }

    /// [`Self::correct_drift`] every `DRIFT_CHECK`, for as long as the task is held.
    fn check_drift(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DRIFT_CHECK).await;
                if this.update(cx, |live, cx| live.correct_drift(cx)).is_err() {
                    return;
                }
            }
        })
    }

    fn correct_drift(&mut self, cx: &mut Context<Self>) {
        if !self.following || self.behind {
            return;
        }
        let state = self.room.state();
        let Some(now) = &state.now else { return };
        if !self.current_is_live(cx) {
            return;
        }
        let playing = self.playback.read(cx).current().and_then(QueueItem::video_id).map(str::to_owned);
        if self.align_job.is_some() {
            return;
        }
        if playing.as_deref() != Some(now.video_id.as_str()) {
            // Up to MAX_DRIFT_MS ahead, the player reaches the locked-in next a moment before its `now` comes.
            if playing.is_some()
                && playing.as_deref() == state.next.as_ref().map(|next| next.video_id.as_str())
                && now.ends_at() - self.room.server_now() <= MAX_DRIFT_MS
            {
                return;
            }
            if (self.loaded_at.elapsed().as_millis() as i64) < TRACK_SETTLE_MS {
                return;
            }
            self.log.info(&format!("ymix: playing {playing:?} while the room plays {}, loading it", now.video_id));
            self.load(now, true, cx);
            return;
        }
        let playback = self.playback.read(cx);
        let PlaybackState::Prepared { play_when_ready: true, buffering: false, ended: false } = playback.state else {
            return;
        };
        let live = self.live_position_ms(now);
        if live < TRACK_SETTLE_MS || (self.loaded_at.elapsed().as_millis() as i64) < TRACK_SETTLE_MS {
            return;
        }
        let drift = self.position_now_ms(cx) - live;
        if drift.abs() > MAX_DRIFT_MS
            || (drift.abs() > ALIGN_TOLERANCE_MS && self.buffered(live + self.buffered_seek_lead_ms, cx))
        {
            self.log.info(&format!("ymix: drift {drift}ms, back to live"));
            self.align(now, false, false, cx);
        }
    }

    fn current_is_live(&self, cx: &App) -> bool {
        self.playback.read(cx).queue_id.starts_with(YMIX_QUEUE_PREFIX)
    }

    /// The media position the room is at: its time on the trimmed track, past the skipped intro.
    fn live_position_ms(&self, play: &YmixPlay) -> i64 {
        (self.room.server_now() - play.starts_at + play.skip_start_ms)
            .clamp(play.skip_start_ms, play.media_end_ms().max(play.skip_start_ms))
    }
}

/// A lead moved halfway toward the one that would have landed on live.
fn learn(lead: i64, landed: i64) -> i64 {
    (lead - landed / 2).clamp(0, MAX_LEAD_MS)
}
