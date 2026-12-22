//! The player's ymix live mode (the JVM `YmixLive`): while following, the queue is the watched room's
//! track at the live position (`server_now - starts_at`, then its prefetched next).
//!
//! [`YmixLiveSync`] reads how far off live the player is and decides what that is worth; a steady song a
//! little off beats one that keeps cutting out. Every jump is aimed ahead of live by how long such jumps
//! take this device.
//!  - While the player is silent anyway (a load, the start of a track, back from a pause) a seek costs
//!    little: the track is seeked to live ([`YmixLive::align`], at most `MAX_ALIGN_SEEKS` times), then the
//!    volume fades in.
//!  - While it plays ([`YmixLive::correct_drift`]), a small drift is played out at a slightly different
//!    speed. A larger one is seeked, once live is buffered, or past [`FAR_MS`] even when it is not, muted
//!    until it plays again. Each such seek makes the next one wait longer, so a device that cannot keep up
//!    settles for being a bit off.
//!  - Close to its end a track is left alone: the next one starts at live. When the room moves on while the
//!    player plays its own last [`FAR_MS`], it plays them out.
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
use crate::ymix_live_sync::{FAR_MS, JumpKind, LiveCorrection, LivePoint, LiveSeek, Wait, YmixLiveSync};

/// Every queue live mode makes is `ymix:<roomId>`; any other queue means the user left live.
pub const YMIX_QUEUE_PREFIX: &str = "ymix:";

const DRIFT_CHECK_MS: i64 = 2_000;
const TRACK_SETTLE_MS: i64 = 3_000;
const MAX_ALIGN_SEEKS: u32 = 2;
const ALIGN_TIMEOUT: Duration = Duration::from_millis(15_000);
const CONFIRM_TIMEOUT: Duration = Duration::from_millis(1_500);
const POLL: Duration = Duration::from_millis(50);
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
    started_at: Instant,
    sync: YmixLiveSync,
    loaded_seq: Option<i64>,
    loaded_at_ms: i64,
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
    /// The last reason a drift was left as it is, logged once.
    waiting: Option<Wait>,
    /// The position the player last reported.
    reported_position_ms: i64,
    /// Ticks on every playback change, for [`Self::await_outro`].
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
            started_at: Instant::now(),
            sync: YmixLiveSync::new(),
            loaded_seq: None,
            loaded_at_ms: 0,
            reported_seq: None,
            seen_now: (state.room_id.clone(), state.now.clone()),
            seen_next: state.next.clone(),
            previous_queue_id,
            seen_video,
            live_play: None,
            fade_out_job: None,
            align_job: None,
            silenced: false,
            waiting: None,
            reported_position_ms,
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
        let now_seq = self.room.state().now.as_ref().map(|now| now.seq);
        if self.current_is_live(cx) && self.loaded_seq == now_seq {
            self.playback.update(cx, |playback, cx| playback.play(cx));
        }
        self.resume_live(cx);
    }

    /// From a paused position, which is known exactly: a seek need not wait for the track to play.
    fn resume_live(&mut self, cx: &mut Context<Self>) {
        let Some(now) = self.room.state().now.clone() else { return };
        if !self.current_is_live(cx) || self.loaded_seq != Some(now.seq) {
            return self.load(&now, true, cx);
        }
        if self.align_job.is_some() {
            return;
        }
        self.silence(cx);
        let position_ms = self.playback.read(cx).position_ms;
        if let Some(seek) = self.sync.silent_seek(position_ms, self.live_point(&now, cx)) {
            self.seek(&now, seek, Some(position_ms), cx);
        }
        self.align(&now, None, cx);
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
        let moved = position != self.reported_position_ms;
        self.reported_position_ms = position;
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
                    let is_now = state.now.as_ref().is_some_and(|now| now.seq == play.seq);
                    self.track(Some(&video_id), cx);
                    self.arm_trim(play, cx);
                    if is_now {
                        self.loaded_seq = Some(play.seq);
                    }
                    // Down from the outro's fade: its `now` aligns it, else this, once `now` is late.
                    if self.silenced && self.align_job.is_none() {
                        self.align(play, (!is_now).then_some(play.starts_at + NOW_GRACE_MS), cx);
                    }
                }
            }
        }
        if !self.following {
            return;
        }
        let state = playback.read(cx).state.clone();
        if !self.playing(cx) {
            self.sync.interrupted();
        }
        if let PlaybackState::Prepared { play_when_ready, buffering: false, ended: false } = state {
            let behind = !play_when_ready;
            if behind != self.behind {
                self.behind = behind;
                cx.notify();
                if !behind {
                    self.resume_live(cx);
                }
            }
        }
        if moved {
            self.reported(position, cx);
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
        self.track(None, cx);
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
        if !force && self.current_is_live(cx) {
            // The prefetched next became current on its own: aligned while it is still silent, else by
            // [`Self::correct_drift`].
            if self.current_video_id(cx) == Some(play.video_id.as_str()) {
                self.loaded_seq = Some(play.seq);
                self.loaded_at_ms = self.now_ms();
                self.arm_trim(play, cx);
                if self.silenced {
                    self.align(play, None, cx);
                }
                return;
            }
            if self.playing_out(play, cx) {
                return;
            }
        }
        let state = self.room.state();
        let Some(room_id) = state.room_id.clone() else { return };
        self.loaded_seq = Some(play.seq);
        self.loaded_at_ms = self.now_ms();
        let mut items = vec![play_item(play)];
        if let Some(next) = state.next.as_ref().filter(|next| next.seq > play.seq) {
            items.push(play_item(next));
        }
        self.silence(cx);
        let live = self.live_position_ms(play);
        let target = (live + self.sync.latency(JumpKind::Load).ms()).min(play.media_end_ms()).max(play.skip_start_ms);
        self.log.info(&format!("ymix sync: seq={} load at {target}ms, live {live} + {}", play.seq, target - live));
        self.track(Some(&play.video_id), cx);
        let queue_id = format!("{YMIX_QUEUE_PREFIX}{room_id}");
        let with_next = items.len() > 1;
        self.playback.update(cx, |playback, cx| playback.set_queue(items, 0, target, queue_id, cx));
        self.sync.jumped(self.now_ms(), None, target, target - live, JumpKind::Load);
        if with_next {
            self.playback.update(cx, |playback, cx| playback.preload_next(cx));
        }
        self.arm_trim(play, cx);
        self.align(play, None, cx);
    }

    /// The room is on `play` and the player, a little late, on the last seconds before it, with `play` queued
    /// next.
    fn playing_out(&self, play: &YmixPlay, cx: &App) -> bool {
        let playback = self.playback.read(cx);
        let next = playback.queue.get(playback.index + 1).and_then(QueueItem::video_id);
        let current = playback.current().and_then(QueueItem::video_id);
        let Some(ending) = self.live_play.as_ref().filter(|play| Some(play.video_id.as_str()) == current) else {
            return false;
        };
        let Some(position_ms) = self.sync.position_ms(self.now_ms()) else { return false };
        next == Some(play.video_id.as_str())
            && ending.media_end_ms() - position_ms <= FAR_MS
            && self.room.server_now() - play.starts_at <= 2 * FAR_MS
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

    /// Brings a silent `play` to the live position, then fades the volume in: waits until it plays and its
    /// position is known, and seeks it while that is worth a little more silence. `not_before`: the server
    /// time it waits for first.
    fn align(&mut self, play: &YmixPlay, not_before: Option<i64>, cx: &mut Context<Self>) {
        let play = play.clone();
        let room = self.room.clone();
        self.align_job = Some(cx.spawn(async move |this, cx| {
            if let Some(not_before) = not_before {
                cx.background_executor().timer(millis(not_before - room.server_now())).await;
            }
            Self::seek_to_live(&this, &play, cx).await;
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

    async fn seek_to_live(this: &WeakEntity<Self>, play: &YmixPlay, cx: &mut AsyncApp) {
        for _ in 0..MAX_ALIGN_SEEKS {
            if Self::silent_seek(this, play, cx).await.is_none() {
                return;
            }
            // Read again: one reading can be off, and the latency of the last jump is known once two agree.
            Self::wait_until(this, CONFIRM_TIMEOUT, cx, |live, _| live.sync.confirmed()).await;
            let Some(seek) = Self::silent_seek(this, play, cx).await else { return };
            let Ok(early) = this.update(cx, |live, cx| {
                live.silence(cx);
                play.skip_start_ms - live.live_position_ms(play) - live.sync.latency(seek.kind).ms()
            }) else {
                return;
            };
            if early > 0 {
                cx.background_executor().timer(millis(early)).await;
            }
            let seeked = this.update(cx, |live, cx| {
                let from_ms = live.sync.position_ms(live.now_ms());
                live.seek(play, seek, from_ms, cx);
            });
            if seeked.is_err() {
                return;
            }
        }
        Self::await_reading(this, play, cx).await;
    }

    /// The seek a silent `play` is worth once its position is known; none also when it does not play in time.
    async fn silent_seek(this: &WeakEntity<Self>, play: &YmixPlay, cx: &mut AsyncApp) -> Option<LiveSeek> {
        if !Self::await_reading(this, play, cx).await {
            return None;
        }
        this.read_with(cx, |live, cx| {
            live.sync.silent_seek(live.sync.position_ms(live.now_ms())?, live.live_point(play, cx))
        })
        .ok()
        .flatten()
    }

    /// Until `play` is the current track, playing, and `sync` knows its position; false on timeout.
    async fn await_reading(this: &WeakEntity<Self>, play: &YmixPlay, cx: &mut AsyncApp) -> bool {
        Self::wait_until(this, ALIGN_TIMEOUT, cx, |live, cx| {
            live.sync.reading() && live.playing(cx) && live.current_video_id(cx) == Some(play.video_id.as_str())
        })
        .await
    }

    /// Until `ready` holds, looked at every [`POLL`]; false once `timeout` passes first.
    async fn wait_until(
        this: &WeakEntity<Self>,
        timeout: Duration,
        cx: &mut AsyncApp,
        ready: impl Fn(&Self, &App) -> bool,
    ) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            match this.read_with(cx, |live, cx| ready(live, cx)) {
                Ok(true) => return true,
                Ok(false) if Instant::now() < deadline => cx.background_executor().timer(POLL).await,
                _ => return false,
            }
        }
    }

    /// Seeks `play` to where live will be once the seek is done.
    fn seek(&mut self, play: &YmixPlay, seek: LiveSeek, from_ms: Option<i64>, cx: &mut Context<Self>) {
        let live = self.live_position_ms(play);
        let target = (live + self.sync.latency(seek.kind).ms()).min(play.media_end_ms()).max(play.skip_start_ms);
        let ahead_ms = self.buffered_ahead_ms(cx);
        self.nudge(1.0, cx);
        self.playback.update(cx, |playback, cx| playback.seek(target, cx));
        // The playback shows the target at once: only the engine's own position is a report.
        self.reported_position_ms = target;
        self.sync.jumped(self.now_ms(), from_ms, target, target - live, seek.kind);
        self.log.info(&format!(
            "ymix sync: seq={} {}ms off, seek to live + {} (live buffered={}, ahead={ahead_ms}, silent={}, next seek in {})",
            play.seq,
            seek.drift_ms,
            target - live,
            seek.buffered,
            self.silenced,
            self.sync.seek_gap(),
        ));
    }

    fn nudge(&mut self, rate: f32, cx: &mut Context<Self>) {
        if self.sync.rate() == rate {
            return;
        }
        self.sync.nudged(self.now_ms(), rate);
        self.playback.update(cx, |playback, cx| playback.set_rate_nudge(rate, cx));
    }

    /// `video_id` is what the player is on from now; what was read about another track is dropped.
    fn track(&mut self, video_id: Option<&str>, cx: &mut Context<Self>) {
        self.sync.track(video_id);
        self.waiting = None;
        let rate = self.sync.rate();
        self.playback.update(cx, |playback, cx| playback.set_rate_nudge(rate, cx));
    }

    fn reported(&mut self, position_ms: i64, cx: &App) {
        let Some(play) = &self.live_play else { return };
        // Before the intro's skip is done the position says nothing.
        if !self.playing(cx)
            || self.current_video_id(cx) != Some(play.video_id.as_str())
            || position_ms < play.skip_start_ms
        {
            return;
        }
        let seq = play.seq;
        let Some(landing) = self.sync.reported(self.now_ms(), position_ms) else { return };
        let kind = match landing.kind {
            JumpKind::Load => "load",
            JumpKind::Seek => "seek",
            JumpKind::BufferedSeek => "buffered seek",
        };
        let latency = self.sync.latency(landing.kind);
        self.log.info(&format!(
            "ymix sync: seq={seq} {kind} took {}ms, {}ms off its aim (now expects {}, spread {})",
            landing.took_ms,
            landing.error_ms,
            latency.ms(),
            latency.spread_ms(),
        ));
    }

    fn playing(&self, cx: &App) -> bool {
        matches!(
            self.playback.read(cx).state,
            PlaybackState::Prepared { play_when_ready: true, buffering: false, ended: false }
        )
    }

    fn current_video_id<'a>(&self, cx: &'a App) -> Option<&'a str> {
        self.playback.read(cx).current().and_then(QueueItem::video_id)
    }

    fn now_ms(&self) -> i64 {
        self.started_at.elapsed().as_millis() as i64
    }

    fn live_point(&self, play: &YmixPlay, cx: &App) -> LivePoint {
        let playback = self.playback.read(cx);
        LivePoint {
            live_ms: self.live_position_ms(play),
            end_ms: play.media_end_ms(),
            buffered_ms: playback.buffered_ms,
            duration_ms: playback.duration_ms,
        }
    }

    fn buffered_ahead_ms(&self, cx: &App) -> i64 {
        let playback = self.playback.read(cx);
        playback.buffered_ms - playback.position_ms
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

    /// [`Self::correct_drift`] whenever it asks to look again, for as long as the task is held.
    fn check_drift(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            while let Ok(wait) = this.update(cx, |live, cx| live.correct_drift(cx)) {
                cx.background_executor().timer(millis(wait)).await;
            }
        })
    }

    /// Brings a playing track back to live with what `sync` finds it worth; returns when to look again.
    fn correct_drift(&mut self, cx: &mut Context<Self>) -> i64 {
        if !self.following || self.behind || !self.current_is_live(cx) || self.align_job.is_some() {
            return DRIFT_CHECK_MS;
        }
        let state = self.room.state();
        let Some(now) = &state.now else { return DRIFT_CHECK_MS };
        let current = self.current_video_id(cx);
        if current != Some(now.video_id.as_str()) {
            // A player ahead of the room reaches the locked-in next before its `now` comes; one behind it ends
            // the last track.
            let early = current.is_some()
                && current == state.next.as_ref().map(|next| next.video_id.as_str())
                && now.ends_at() - self.room.server_now() <= FAR_MS;
            if early || self.playing_out(now, cx) || self.now_ms() - self.loaded_at_ms < TRACK_SETTLE_MS {
                return DRIFT_CHECK_MS;
            }
            self.log.info(&format!(
                "ymix sync: seq={} playing {} while the room plays {}, loading it",
                now.seq,
                current.unwrap_or("nothing"),
                now.video_id
            ));
            self.load(now, true, cx);
            return DRIFT_CHECK_MS;
        }
        let playback = self.playback.read(cx);
        let PlaybackState::Prepared { play_when_ready: true, buffering, ended: false } = playback.state else {
            return DRIFT_CHECK_MS;
        };
        let live = self.live_point(now, cx);
        if buffering {
            let position_ms = playback.position_ms;
            if let Some(seek) = self.sync.stalled_seek(self.now_ms(), position_ms, live) {
                self.cut_to(now, seek, Some(position_ms), cx);
            }
            return DRIFT_CHECK_MS;
        }
        match self.sync.correction(self.now_ms(), live) {
            LiveCorrection::Hold { drift_ms, why } => {
                if self.sync.rate() != 1.0 {
                    self.log.info(&format!("ymix sync: seq={} {drift_ms}ms off, normal speed", now.seq));
                }
                self.nudge(1.0, cx);
                self.held(now, drift_ms, why, cx);
            }
            LiveCorrection::Nudge { drift_ms, rate, for_ms, why } => {
                if self.sync.rate() != rate {
                    self.log.info(&format!("ymix sync: seq={} {drift_ms}ms off, speed {rate} for {for_ms}ms", now.seq));
                }
                self.nudge(rate, cx);
                self.held(now, drift_ms, why, cx);
                return for_ms.min(DRIFT_CHECK_MS);
            }
            LiveCorrection::Seek(seek) => {
                let from_ms = self.sync.position_ms(self.now_ms());
                self.cut_to(now, seek, from_ms, cx);
            }
        }
        DRIFT_CHECK_MS
    }

    /// A seek into a playing track: within the buffer it is a short gap, beyond it the track is down until it
    /// plays.
    fn cut_to(&mut self, play: &YmixPlay, seek: LiveSeek, from_ms: Option<i64>, cx: &mut Context<Self>) {
        self.sync.cut(self.now_ms());
        self.waiting = None;
        if !seek.buffered {
            self.silence(cx);
        }
        self.seek(play, seek, from_ms, cx);
        if !seek.buffered {
            self.align(play, None, cx);
        }
    }

    fn held(&mut self, play: &YmixPlay, drift_ms: i64, why: Option<Wait>, cx: &App) {
        if let Some(wait) = why
            && why != self.waiting
        {
            self.log.info(&format!(
                "ymix sync: seq={} {drift_ms}ms off, waiting: {} (ahead={}, seek gap {})",
                play.seq,
                wait.text(),
                self.buffered_ahead_ms(cx),
                self.sync.seek_gap(),
            ));
        }
        self.waiting = why;
    }

    fn current_is_live(&self, cx: &App) -> bool {
        self.playback.read(cx).queue_id.starts_with(YMIX_QUEUE_PREFIX)
    }

    /// The media position the room is at, past the skipped intro; before it while `play` has not started.
    fn live_position_ms(&self, play: &YmixPlay) -> i64 {
        self.room.server_now() - play.starts_at + play.skip_start_ms
    }
}

fn millis(ms: i64) -> Duration {
    Duration::from_millis(ms.max(0) as u64)
}
