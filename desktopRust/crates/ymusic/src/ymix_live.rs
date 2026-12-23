//! The player's ymix live mode (the JVM `YmixLive`): while following, the player is on the watched room's
//! track at the live position (`server_now - starts_at`). A station's queue is its whole playlist in its own
//! order, wherever the live track is in it ([`YmixLive::arrange`]); a voting room's is the track, then its
//! prefetched next.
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
//! A live track the player fails on is reported once, and is `failed` until the room plays a later one.
//!
//! A voting room is [`YmixLive::locked`]: no seek or skip, and pausing leaves live (`behind`, "Back to live").
//! A station plays in sync until the listener goes their own way: a pause, or a seek, skip or pick through
//! [`YmixLive::seek_to`], [`YmixLive::skip_next`], [`YmixLive::skip_prev`], [`YmixLive::play_at`] or
//! [`YmixLive::play_own`], leaves sync (`out_of_sync`) until [`YmixLive::sync_with_everyone`]. Out of sync the
//! room's plays are not followed and nothing is corrected: the playlist plays on from the listener's song and
//! loops. A song that is not the live one plays as it would outside ymix, the listener's SponsorBlock included;
//! picking the live track goes back in sync. Replacing the live queue with any other ends live mode. In sync or
//! not, a station's queue is its playlist from the live song on ([`live_first`]), turning over as that song changes.
//!
//! Following ends, the player keeping what it plays as a queue of its own, when the player's queue becomes another
//! one, when the room is gone (`unknown_room`: a deleted station), when a station goes off air, and [`START_TIMEOUT`]
//! after [`YmixLive::start`] when no play of the room has loaded.
//!
//! The room is held while a ymix screen is in sight ([`YmixLive::set_screen_shown`]), live mode follows it or
//! the TV played on follows it ([`YmixLive::watch_remote_station`]), and left `LEAVE_AFTER` after none does. It
//! counts this listener ([`YmixRoom::listen`]) exactly while following, in sync or not.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::future::{Either, select};
use gpui_kit::*;
use tokio::sync::watch;
use ym_common::log::Logger;
use ym_engine::yt::YtThumb;
use ym_remote_play::{QueueOrigin, RemoteCapability, RemoteLiveTrack, RemotePlayer};
use ym_ymix::{YmixPlay, YmixPlaylist, YmixRoom, YmixRoomState, YmixStation, YmixTrack};

use crate::graph::{AppGraph, on_core};
use crate::playback::{Playback, PlaybackFailure, PlaybackState, QueueItem, Source};
use crate::routed_player::{RemotePlayback, RoutedPlayerHandle};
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
/// How long [`YmixLive::start`] waits for the room's first play: a join over a slow network, a station between two
/// plays.
const START_TIMEOUT: Duration = Duration::from_secs(20);
const UNKNOWN_ROOM: &str = "unknown_room";

/// The process's live mode, for the views that lock their controls while it follows.
pub struct YmixLiveHandle(pub Entity<YmixLive>);

impl Global for YmixLiveHandle {}

/// The TV the app plays on while it follows stations for this computer ([`RemoteCapability::LIVE`]): the screens and
/// controls steer its live mode (the JVM `RemoteLiveMode`, through `RoutedLive`) in place of this computer's
/// [`YmixLive`]. Everything shown of it is what the TV reports.
pub fn steered(cx: &App) -> Option<&RemotePlayback> {
    let routed = cx.try_global::<RoutedPlayerHandle>()?.0.read(cx);
    routed.remote().map(|remote| remote.read(cx)).filter(|remote| remote.has(RemoteCapability::LIVE))
}

/// The player follows a ymix room or station: its rules hold (no shuffle, repeat or speed, the room's queue, the ymix
/// tag; the JVM `LocalLiveFollowing`).
pub fn live_following(cx: &App) -> bool {
    match steered(cx) {
        Some(remote) => remote.live_state.is_some(),
        None => cx.try_global::<YmixLiveHandle>().is_some_and(|handle| handle.0.read(cx).following()),
    }
}

/// The player follows a voting room: seek, skip and rewind controls are off (the JVM `LocalLiveLocked`). A TV reports
/// stations only.
pub fn live_locked(cx: &App) -> bool {
    steered(cx).is_none() && cx.try_global::<YmixLiveHandle>().is_some_and(|handle| handle.0.read(cx).locked())
}

/// Following a station on the listener's own way through its playlist, off everyone's (the JVM `LiveMode.outOfSync`).
pub fn live_out_of_sync(cx: &App) -> bool {
    match steered(cx) {
        Some(remote) => remote.live_state.as_ref().is_some_and(|live| live.out_of_sync),
        None => cx.try_global::<YmixLiveHandle>().is_some_and(|handle| handle.0.read(cx).out_of_sync()),
    }
}

/// What "Sync with everyone" calls (the JVM `LiveMode.syncWithEveryone`).
#[derive(Clone)]
pub enum LiveSync {
    Local(Entity<YmixLive>),
    Remote(RemotePlayer),
}

impl LiveSync {
    pub fn sync(&self, cx: &mut App) {
        match self {
            Self::Local(live) => live.update(cx, |live, cx| live.sync_with_everyone(cx)),
            Self::Remote(remote) => remote.live_sync(),
        }
    }
}

/// Live mode while it is out of sync with the followed station: "Sync with everyone" calls it (the JVM
/// `LocalLiveSync`). `None` otherwise.
pub fn live_sync(cx: &App) -> Option<LiveSync> {
    if let Some(remote) = steered(cx) {
        let out_of_sync = remote.live_state.as_ref().is_some_and(|live| live.out_of_sync);
        return out_of_sync.then(|| LiveSync::Remote(remote.player.clone()));
    }
    let live = &cx.try_global::<YmixLiveHandle>()?.0;
    let state = live.read(cx);
    (state.following && state.out_of_sync).then(|| LiveSync::Local(live.clone()))
}

/// Plays station `station_id` from its live position, in sync (the JVM `LiveMode.join`).
pub fn live_join(station_id: &str, cx: &mut App) {
    if let Some(remote) = steered(cx).map(|remote| remote.player.clone()) {
        return remote.live_join(station_id, false);
    }
    if let Some(live) = cx.try_global::<YmixLiveHandle>().map(|handle| handle.0.clone()) {
        live.update(cx, |live, cx| live.join(station_id, cx));
    }
}

/// `track` of station `station_id` plays from its start, out of sync, the playlist going on from it (the JVM
/// `LiveMode.pick`).
pub fn live_pick(station_id: &str, track: &YmixTrack, cx: &mut App) {
    if let Some(remote) = steered(cx).map(|remote| remote.player.clone()) {
        let track = RemoteLiveTrack {
            video_id: track.video_id.clone(),
            title: track.title.clone(),
            channel: track.channel.clone(),
            duration_ms: track.duration_ms,
        };
        return remote.live_pick(station_id, &track);
    }
    if let Some(live) = cx.try_global::<YmixLiveHandle>().map(|handle| handle.0.clone()) {
        live.update(cx, |live, cx| live.pick(station_id, track, cx));
    }
}

/// The followed station's play the player failed on, until the station plays a later one (the JVM `LiveMode.failed`).
pub fn live_failed(cx: &App) -> Option<LiveFailure> {
    match steered(cx) {
        Some(remote) => {
            let live = remote.live_state.as_ref()?;
            let failure = live.failure.as_ref()?;
            Some(LiveFailure {
                room_id: live.room.clone(),
                seq: failure.seq,
                failure: PlaybackFailure {
                    code: failure.error.code.clone(),
                    user_message: failure.error.user_message.clone(),
                    retry: failure.error.can_retry,
                    need_reset: false,
                },
            })
        }
        None => cx.try_global::<YmixLiveHandle>()?.0.read(cx).failed().cloned(),
    }
}

/// The play the player is on while following, with its trim; a TV's carries no title or channel, which the queue
/// item has (the JVM `RemoteLiveMode.livePlay`).
pub fn live_play(cx: &App) -> Option<YmixPlay> {
    match steered(cx) {
        Some(remote) => remote.live_state.as_ref()?.play.as_ref().map(|play| YmixPlay {
            video_id: play.video_id.clone(),
            title: String::new(),
            channel: String::new(),
            duration_ms: play.duration_ms,
            seq: play.seq,
            starts_at: play.starts_at,
            score: None,
            skip_start_ms: play.skip_start_ms,
            skip_end_ms: play.skip_end_ms,
        }),
        None => cx.try_global::<YmixLiveHandle>()?.0.read(cx).live_play().cloned(),
    }
}

/// The live tag stands in for a player's duration: following a voting room, or a station while `current` is its
/// live song. Out of sync on that song the tag is grey and syncs (the JVM `liveTagShown`).
pub fn live_tag_shown(current: Option<&QueueItem>, cx: &App) -> bool {
    if !live_following(cx) {
        return false;
    }
    live_sync(cx).is_none()
        || current.and_then(QueueItem::video_id).is_some_and(|video_id| live_head(cx).as_deref() == Some(video_id))
}

/// The station the player follows, as the players name it (the JVM `LiveStation`).
#[derive(Clone, PartialEq, Debug)]
pub struct LiveStation {
    pub id: String,
    pub title: String,
    pub creator: String,
}

/// The station the player follows (`None` otherwise): the players name it where they name the artist (the JVM
/// `LocalLiveStation`).
pub fn live_station(cx: &App) -> Option<LiveStation> {
    if !live_following(cx) {
        return None;
    }
    let state = crate::ymix_services::current(cx)?.room.state();
    state.station.as_ref().filter(|station| Some(&station.id) == state.room_id.as_ref()).map(|station| LiveStation {
        id: station.id.clone(),
        title: station.title.clone(),
        creator: station.creator.nickname.clone(),
    })
}

/// The video live mode trims as the room's play; `None` on any other track, which SponsorBlock arms itself (the JVM
/// `AppGraph.ymixPlayVideoId`).
pub fn ymix_play_video_id(cx: &App) -> Option<&str> {
    if let Some(remote) = steered(cx) {
        return remote.live_state.as_ref()?.play.as_ref().map(|play| play.video_id.as_str());
    }
    let live = cx.try_global::<YmixLiveHandle>()?.0.read(cx);
    live.live_play.as_ref().map(|play| play.video_id.as_str())
}

/// The video this computer's own live mode trims as the room's play, for its own SponsorBlock.
pub fn own_play_video_id(cx: &App) -> Option<&str> {
    let live = cx.try_global::<YmixLiveHandle>()?.0.read(cx);
    live.live_play.as_ref().map(|play| play.video_id.as_str())
}

/// The track is a room's play, which the room trims, or the player follows a voting room or a station in sync: no
/// SponsorBlock toggle (the JVM `SponsorBlockToggle`'s `roomTrims`). A station song the listener picked is theirs to
/// trim.
pub fn room_trims(cx: &App) -> bool {
    live_following(cx) && (live_sync(cx).is_none() || ymix_play_video_id(cx).is_some())
}

/// The video the followed station plays for everyone now: its queue row carries the live mark (the JVM
/// `LocalLiveHead`). `None` otherwise.
pub fn live_head(cx: &App) -> Option<String> {
    if !live_following(cx) {
        return None;
    }
    let state = crate::ymix_services::current(cx)?.room.state();
    state.station.as_ref().filter(|station| Some(&station.id) == state.room_id.as_ref())?;
    state.now.as_ref().map(|now| now.video_id.clone())
}

/// Why the followed station's live song can't play here, while it is the live one (the JVM `LocalLiveCantPlay`).
/// `None` otherwise.
pub fn live_cant_play(cx: &App) -> Option<PlaybackFailure> {
    if !live_following(cx) {
        return None;
    }
    let failed = live_failed(cx)?;
    let state = crate::ymix_services::current(cx)?.room.state();
    let station_here = state.station.as_ref().is_some_and(|station| Some(&station.id) == state.room_id.as_ref());
    let live_seq = state.now.as_ref().map(|now| now.seq);
    (station_here && state.room_id.as_deref() == Some(failed.room_id.as_str()) && live_seq == Some(failed.seq))
        .then_some(failed.failure)
}

/// `position_ms` / `duration_ms` as shown while following a room (the JVM `Progress.liveShown`): the
/// play's skipped intro and outro left out, so the progress runs over the trimmed length as if they
/// were not there. Unchanged otherwise.
pub fn live_shown(position_ms: i64, duration_ms: i64, cx: &App) -> (i64, i64) {
    match shown_trim(cx) {
        Some(play) => {
            let length = play.playable_ms().max(1);
            ((position_ms - play.skip_start_ms).clamp(0, length), length)
        }
        None => (position_ms, duration_ms),
    }
}

/// `ms` along [`live_shown`]'s progress, as a fraction of it: where a seek bar draws a position or the buffered end.
pub fn live_fraction(ms: i64, duration_ms: i64, cx: &App) -> f32 {
    let (shown, length) = live_shown(ms, duration_ms, cx);
    if length > 0 { (shown as f32 / length as f32).clamp(0., 1.) } else { 0. }
}

/// The media position a seek bar drawing [`live_shown`]'s progress points at `fraction` along it: a followed play's
/// trim is left out of the bar, so a seek lands its skipped intro further in (the JVM `SeekSlider`).
pub fn live_seek_position(fraction: f32, duration_ms: i64, cx: &App) -> i64 {
    match shown_trim(cx) {
        Some(play) => play.skip_start_ms + (play.playable_ms().max(1) as f32 * fraction) as i64,
        None => (duration_ms as f32 * fraction) as i64,
    }
}

/// The progress is trimmed by a followed play ([`live_shown`]): its skip segments are off the bar.
pub fn live_trimmed(cx: &App) -> bool {
    shown_trim(cx).is_some()
}

/// The play [`live_shown`] trims by: the one the player is on while following, when it skips an intro or an outro.
fn shown_trim(cx: &App) -> Option<YmixPlay> {
    live_play(cx).filter(|play| live_following(cx) && (play.skip_start_ms != 0 || play.skip_end_ms != 0))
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

/// Asked before this computer's live mode takes the player (the JVM `mayStart`, `RemotePlayMode.liveAllowed`): false
/// while it plays on another device, which says so.
fn may_start(cx: &mut App) -> bool {
    crate::remote_play_mode::current(cx).is_none_or(|mode| mode.update(cx, |mode, cx| mode.live_allowed(cx)))
}

fn queue_id_of(room_id: &str) -> String {
    format!("{YMIX_QUEUE_PREFIX}{room_id}")
}

/// A station's playlist as it plays on from now: the song on for everyone (`live`) first, the songs before it last.
/// While that song is off the playlist (its creator took it out as it plays), the one to play `next` is first (the JVM
/// `liveFirst`).
pub(crate) fn live_first<'a, T>(
    items: &'a [T],
    live: Option<&str>,
    next: Option<&str>,
    video_id: impl Fn(&T) -> &str,
) -> Vec<&'a T> {
    let place = |wanted: Option<&str>| wanted.and_then(|wanted| items.iter().position(|item| video_id(item) == wanted));
    let start = place(live).or_else(|| place(next)).unwrap_or(0);
    items[start..].iter().chain(&items[..start]).collect()
}

pub fn ymix_thumbnail_url(video_id: &str) -> String {
    format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg")
}

/// The JVM `YmixTrack.toItem`.
pub fn track_item(track: &YmixTrack) -> QueueItem {
    QueueItem {
        source: Source::YouTube(track.video_id.clone()),
        title: track.title.clone(),
        artist: Some(track.channel.clone()),
        duration_ms: Some(track.duration_ms),
        duration_label: Some(crate::mini_player::clock(track.duration_ms)),
        thumbs: vec![YtThumb { url: ymix_thumbnail_url(&track.video_id), w: None, h: None }],
        media_id: None,
        history_code: None,
        youtube_vid: None,
        loudness_gain_db: None,
        live: false,
    }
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

/// The player failed on play `seq` of `room_id` with `failure` (the JVM `LiveFailure`).
#[derive(Clone, Debug, PartialEq)]
pub struct LiveFailure {
    pub room_id: String,
    pub seq: i64,
    pub failure: PlaybackFailure,
}

pub struct YmixLive {
    playback: Entity<Playback>,
    room: Arc<YmixRoom>,
    log: Logger,
    following: bool,
    screen_shown: bool,
    /// The station the TV played on follows: the room watches it, never as a listener.
    remote_station: Option<String>,
    /// A screen in sight, live mode or the TV's station holds the room.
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
    seen_playlist: Option<Arc<YmixPlaylist>>,
    previous_queue_id: Option<String>,
    /// The player's current video last seen: a prefetched next's trim applies from its first moment.
    seen_video: Option<String>,
    /// The room's play the player is on while following: its trim is the track's skip segments and what the UI's
    /// progress leaves out. `None` on a song that is not the room's play.
    live_play: Option<YmixPlay>,
    /// The room's play the player failed on while following, until the room plays a later one.
    failed: Option<LiveFailure>,
    fade_out_job: Option<Task<()>>,
    /// The running alignment; dropping it cancels it.
    align_job: Option<Task<()>>,
    start_timeout: Option<Task<()>>,
    /// The volume is faded out for an alignment; whichever alignment runs next fades it back in.
    silenced: bool,
    /// The last reason a drift was left as it is, logged once.
    waiting: Option<Wait>,
    /// The position the player last reported.
    reported_position_ms: i64,
    /// Ticks on every playback change, for [`Self::await_outro`].
    changes: watch::Sender<()>,
    /// Following a station on the listener's own way through its playlist, off everyone's.
    out_of_sync: bool,
    /// The play the player was on when it left sync: its trim is known.
    own_play: Option<YmixPlay>,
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
        room.listen(false);
        Self {
            playback,
            room,
            log,
            following: false,
            screen_shown: false,
            remote_station: None,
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
            seen_playlist: state.playlist.clone(),
            previous_queue_id,
            seen_video,
            live_play: None,
            failed: None,
            fade_out_job: None,
            align_job: None,
            start_timeout: None,
            silenced: false,
            waiting: None,
            reported_position_ms,
            changes: watch::Sender::new(()),
            out_of_sync: false,
            own_play: None,
            _observe: observe,
            _drift: None,
        }
    }

    pub fn playback(&self) -> &Entity<Playback> {
        &self.playback
    }

    /// The player plays the room: its rules (speed, order, queue) hold, in sync or not.
    pub fn following(&self) -> bool {
        self.following
    }

    /// Following a voting room: seeking and skipping are off.
    pub fn locked(&self) -> bool {
        self.following
            && self.room.state().room_id.as_deref().is_some_and(|room_id| !YmixStation::is_station_id(room_id))
    }

    /// Following a voting room, but paused off the live position.
    pub fn behind(&self) -> bool {
        self.behind
    }

    /// Following a station on the listener's own way through its playlist, off everyone's.
    pub fn out_of_sync(&self) -> bool {
        self.out_of_sync
    }

    pub fn failed(&self) -> Option<&LiveFailure> {
        self.failed.as_ref()
    }

    /// The room's play the player is on while following; `None` on a song that is not one.
    pub fn live_play(&self) -> Option<&YmixPlay> {
        self.live_play.as_ref()
    }

    /// Plays the room from its live position: now, or once its `state` brings a play. Following ends again when none
    /// has loaded [`START_TIMEOUT`] later.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        if !may_start(cx) {
            return;
        }
        self.out_of_sync = false;
        self.own_play = None;
        self.follow_room(cx);
        if let Some(now) = self.room.state().playing_at(self.room.server_now()).cloned() {
            self.load(&now, true, cx);
        }
        self.start_timeout = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(START_TIMEOUT).await;
            this.update(cx, |live, cx| {
                if !live.following || live.on_room_queue(cx) {
                    return;
                }
                let room_id = live.room.state().room_id.clone();
                live.log.info(&format!(
                    "ymix: no play of {} loaded in {} s, not following",
                    room_id.as_deref().unwrap_or("no room"),
                    START_TIMEOUT.as_secs()
                ));
                live.stop_following(cx);
            })
            .ok();
        }));
        self.watch_room(cx);
        cx.notify();
    }

    /// Follows station `station_id` from its live position, in sync (the JVM `YmixLive.join`).
    pub fn join(&mut self, station_id: &str, cx: &mut Context<Self>) {
        self.room.join(station_id);
        self.start(cx);
    }

    /// `track` of station `station_id` plays here from its start, out of sync (the JVM `YmixLive.pick`).
    pub fn pick(&mut self, station_id: &str, track: &YmixTrack, cx: &mut Context<Self>) {
        self.room.join(station_id);
        self.play_own(track, cx);
    }

    /// Out of sync: back to the station's live play at its live position, in sync again.
    pub fn sync_with_everyone(&mut self, cx: &mut Context<Self>) {
        self.start(cx);
    }

    /// A seek from any control; false when it isn't live mode's (the player takes it).
    pub fn seek_to(&mut self, position_ms: i64, cx: &mut Context<Self>) -> bool {
        self.on_own_way(cx, |playback, cx| playback.seek(position_ms, cx))
    }

    /// The next song from any control; false when it isn't live mode's.
    pub fn skip_next(&mut self, cx: &mut Context<Self>) -> bool {
        self.on_own_way(cx, |playback, cx| playback.next(cx))
    }

    /// The previous song from any control, or the start of this one; false when it isn't live mode's.
    pub fn skip_prev(&mut self, cx: &mut Context<Self>) -> bool {
        self.on_own_way(cx, |playback, cx| playback.previous(cx))
    }

    /// A jump to the player's queue item `index`, in sync when it is the live track, which does nothing while that
    /// is `failed`; false when it isn't live mode's.
    pub fn play_at(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        if self.following && self.is_station() {
            let state = self.room.state();
            let live = state.playing_at(self.room.server_now());
            let picked = self.playback.read(cx).queue.get(index).and_then(QueueItem::video_id);
            if picked.is_some() && picked == live.map(|now| now.video_id.as_str()) {
                let failed = self.failed.as_ref().is_some_and(|failed| {
                    Some(&failed.room_id) == state.room_id.as_ref() && Some(failed.seq) == live.map(|now| now.seq)
                });
                if self.out_of_sync && !failed {
                    self.start(cx);
                }
                return true;
            }
        }
        self.on_own_way(cx, |playback, cx| playback.jump_to(index, cx))
    }

    /// `control` takes a followed station out of sync; a voting room ignores it. False when nothing is followed.
    fn on_own_way(
        &mut self,
        cx: &mut Context<Self>,
        control: impl FnOnce(&mut Playback, &mut Context<Playback>),
    ) -> bool {
        if !self.following {
            return false;
        }
        if self.is_station() {
            self.leave_sync(cx);
            self.playback.update(cx, control);
        }
        true
    }

    /// `track` of the joined station plays for this listener alone, from its start and out of sync, the playlist
    /// going on from it. Follows the station when the player doesn't.
    pub fn play_own(&mut self, track: &YmixTrack, cx: &mut Context<Self>) {
        let Some(room_id) = self.room.state().room_id.clone().filter(|room_id| YmixStation::is_station_id(room_id))
        else {
            return;
        };
        if !may_start(cx) {
            return;
        }
        self.follow_room(cx);
        self.leave_sync(cx);
        cx.notify();
        let queue_id = queue_id_of(&room_id);
        let playback = self.playback.read(cx);
        let held = (playback.queue_id == queue_id)
            .then(|| playback.queue.iter().position(|item| item.video_id() == Some(track.video_id.as_str())))
            .flatten();
        if let Some(held) = held {
            self.playback.update(cx, |playback, cx| playback.jump_to(held, cx));
        } else {
            let (items, index) = self.playlist_around(track_item(track), 0);
            self.playback.update(cx, |playback, cx| {
                playback.set_queue(items, index, 0, Some(queue_id), true, None, QueueOrigin::Single, cx)
            });
            self.arm_own(&track.video_id, cx);
        }
        self.watch_room(cx);
    }

    /// Follows the room, not behind it; the drift check runs from the first follow.
    fn follow_room(&mut self, cx: &mut Context<Self>) {
        if !self.following {
            self._drift = Some(Self::check_drift(cx));
        }
        self.follow(true);
        self.behind = false;
        self.sync_hold(cx);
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
            if self.following && seen_now.0 != self.seen_now.0 {
                // `locked` reads the room joined.
                cx.notify();
            }
            self.seen_now = seen_now;
            let outlived = self.failed.as_ref().is_some_and(|failed| {
                state.room_id.as_deref() != Some(failed.room_id.as_str())
                    || state.now.as_ref().is_none_or(|now| now.seq > failed.seq)
            });
            if outlived {
                self.failed = None;
                cx.notify();
            }
            if self.following
                && !self.behind
                && !self.out_of_sync
                && let Some(now) = &state.now
            {
                self.load(now, false, cx);
            }
            if self.following {
                self.arrange(cx);
            }
        }
        if state.next != self.seen_next {
            self.seen_next = state.next.clone();
            if self.following {
                self.arrange(cx);
            }
            if self.following
                && !self.out_of_sync
                && let Some(next) = &state.next
            {
                self.queue_next(next, cx);
            }
        }
        if state.playlist != self.seen_playlist {
            self.seen_playlist = state.playlist.clone();
            if self.following {
                self.arrange(cx);
            }
        }
        self.watch_room(cx);
    }

    /// Ends following a room that is gone (`unknown_room`: a deleted station), and a station gone off air.
    fn watch_room(&mut self, cx: &mut Context<Self>) {
        if !self.following {
            return;
        }
        let state = self.room.state();
        let room_id = state.room_id.as_deref().unwrap_or("no room");
        if state.error.as_deref() == Some(UNKNOWN_ROOM) {
            self.log.info(&format!("ymix: {room_id} is gone, not following"));
            return self.stop_following(cx);
        }
        if state.station.as_ref().is_some_and(|station| !station.on_air) {
            self.log.info(&format!("ymix: {room_id} is off air, not following"));
            self.stop_following(cx);
        }
    }

    fn playback_changed(&mut self, playback: &Entity<Playback>, cx: &mut Context<Self>) {
        self.changes.send_replace(());
        let position = playback.read(cx).position_ms;
        let moved = position != self.reported_position_ms;
        self.reported_position_ms = position;
        let queue_id = Some(playback.read(cx).queue_id.clone()).filter(|queue_id| !queue_id.is_empty());
        if queue_id != self.previous_queue_id {
            let other = !queue_id.as_ref().is_some_and(|queue_id| queue_id.starts_with(YMIX_QUEUE_PREFIX));
            self.previous_queue_id = queue_id;
            if self.following && other {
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
                self.arrange(cx);
                let state = self.room.state();
                if self.out_of_sync {
                    self.arm_own(&video_id, cx);
                } else if let Some(play) =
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
                } else if let Some(next) = state.next.as_ref().filter(|next| self.room.server_now() < next.ends_at()) {
                    // The creator changed the order after the next play was picked. A next already over is left
                    // alone: its `now` was missed, and a load there lands on its end.
                    return self.load(next, true, cx);
                } else {
                    self.arm_own(&video_id, cx);
                    if self.silenced {
                        self.align_job = Some(cx.spawn(async move |this, cx| Self::fade_in(&this, cx).await));
                    }
                }
            }
        }
        if !self.following || self.out_of_sync {
            return;
        }
        let state = playback.read(cx).state.clone();
        if !self.playing(cx) {
            self.sync.interrupted();
        }
        if self.is_station() {
            // The user's intent, not the engine's state: a load reports the last track's pause until it plays.
            // On this station's queue only: another's, left paused, stays loaded until this one's play comes.
            let paused = !playback.read(cx).play_when_ready() && playback.read(cx).current().is_some();
            if paused && self.on_room_queue(cx) {
                return self.leave_sync(cx);
            }
        } else if let PlaybackState::Prepared { play_when_ready, buffering: false, ended: false } = state {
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
            && let Some(room_id) = room_state.room_id.clone()
        {
            let failed = Some(LiveFailure { room_id, seq, failure: failure.clone() });
            if failed != self.failed {
                self.failed = failed;
                cx.notify();
            }
        }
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

    fn follow(&mut self, on: bool) {
        self.following = on;
        self.room.listen(on);
    }

    fn stop_following(&mut self, cx: &mut Context<Self>) {
        self.follow(false);
        self.out_of_sync = false;
        self.own_play = None;
        self._drift = None;
        self.behind = false;
        self.loaded_seq = None;
        self.start_timeout = None;
        self.align_job = None;
        self.fade_out_job = None;
        // Skips armed off a play are this one's to clear; a song's own belong to SponsorBlock.
        let armed = self.live_play.take().is_some();
        self.failed = None;
        self.silenced = false;
        self.track(None, cx);
        self.playback.update(cx, |playback, cx| {
            if armed {
                playback.clear_skip_segments();
            }
            playback.set_fade_gain(1.0);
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

    /// While a TV is played on (the JVM `RemoteLiveMode`): the station it follows shows here as one played here does.
    pub fn watch_remote_station(&mut self, station: Option<String>, cx: &mut Context<Self>) {
        if station == self.remote_station {
            return;
        }
        if let Some(station) = &station {
            self.room.join(station);
        }
        self.remote_station = station;
        self.sync_hold(cx);
    }

    fn sync_hold(&mut self, cx: &mut Context<Self>) {
        let held = self.screen_shown || self.following || self.remote_station.is_some();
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
        if !force && self.on_room_queue(cx) {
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
        let queue_id = queue_id_of(&room_id);
        let (items, index) = self.playlist_around(play_item(play), 0);
        self.silence(cx);
        let live = self.live_position_ms(play);
        let target = (live + self.sync.latency(JumpKind::Load).ms()).min(play.media_end_ms()).max(play.skip_start_ms);
        self.log.info(&format!("ymix sync: seq={} load at {target}ms, live {live} + {}", play.seq, target - live));
        // A load with no YouTube media ready also starts the engine's session, seconds that no later load takes.
        let warm = {
            let playback = self.playback.read(cx);
            playback.current().is_some_and(|item| matches!(item.source, Source::YouTube(_)))
                && matches!(playback.state, PlaybackState::Prepared { buffering: false, .. })
        };
        self.track(Some(&play.video_id), cx);
        self.playback.update(cx, |playback, cx| {
            playback.set_queue(items, index, target, Some(queue_id), true, None, QueueOrigin::Single, cx)
        });
        self.sync.jumped(self.now_ms(), None, target, target - live, JumpKind::Load, warm);
        if state.next.is_some() {
            self.playback.update(cx, |playback, cx| playback.preload_next(cx));
        }
        self.arm_trim(play, cx);
        self.align(play, None, cx);
    }

    /// The room is on `play` and the player, a little late, on the last seconds before it, with `play` queued
    /// next. Not when `play` started before those seconds were due: the room cut the song short.
    fn playing_out(&self, play: &YmixPlay, cx: &App) -> bool {
        let playback = self.playback.read(cx);
        let next = playback.queue.get(playback.index + 1).or(playback.queue.first()).and_then(QueueItem::video_id);
        let current = playback.current().and_then(QueueItem::video_id);
        let Some(ending) = self.live_play.as_ref().filter(|play| Some(play.video_id.as_str()) == current) else {
            return false;
        };
        if play.starts_at < ending.ends_at() {
            return false;
        }
        let Some(position_ms) = self.sync.position_ms(self.now_ms()) else { return false };
        next == Some(play.video_id.as_str())
            && ending.media_end_ms() - position_ms <= FAR_MS
            && self.room.server_now() - play.starts_at <= 2 * FAR_MS
    }

    /// `play` is the player's current track: its skipped intro and outro become the player's skip
    /// segments, `live_play` shows its trim, and the volume is set to fade out `FADE_OUT_LEAD_MS` before
    /// the player's own copy of it ends.
    fn arm_trim(&mut self, play: &YmixPlay, cx: &mut Context<Self>) {
        if !self.arm_segments(play, cx) {
            return;
        }
        let play = play.clone();
        self.fade_out_job = Some(cx.spawn(async move |this, cx| {
            if !Self::await_outro(&this, &play, cx).await {
                return;
            }
            let fading = this.update(cx, |live, cx| {
                let playing =
                    live.playback.read(cx).current().and_then(QueueItem::video_id) == Some(play.video_id.as_str());
                if !live.following || live.out_of_sync || !playing || live.align_job.is_some() {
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

    /// `play`'s skipped intro and outro become the current track's skip segments, and `live_play` shows its trim;
    /// false while the current track is another.
    fn arm_segments(&mut self, play: &YmixPlay, cx: &mut Context<Self>) -> bool {
        let Some(key) = self
            .playback
            .read(cx)
            .current()
            .filter(|item| item.video_id() == Some(play.video_id.as_str()))
            .map(QueueItem::key)
        else {
            return false;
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
        true
    }

    /// Off the room's plays, `video_id` keeps its play's trim while it is the live song or the one sync was left on.
    /// Any other song is the listener's own: `live_play` is `None` and SponsorBlock arms it like any playback.
    fn arm_own(&mut self, video_id: &str, cx: &mut Context<Self>) {
        if self.own_play.as_ref().is_some_and(|own| own.video_id != video_id) {
            self.own_play = None;
        }
        let state = self.room.state();
        let play = [self.own_play.as_ref(), state.now.as_ref()]
            .into_iter()
            .flatten()
            .find(|play| play.video_id == video_id)
            .cloned();
        if let Some(play) = play
            && self.arm_segments(&play, cx)
        {
            return;
        }
        if self.live_play.take().is_some() {
            cx.notify();
        }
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
            Self::fade_in(&this, cx).await;
        }));
    }

    /// The running alignment's end: a silenced volume is faded back in. An alignment that replaces it silences
    /// again and fades in itself.
    async fn fade_in(this: &WeakEntity<Self>, cx: &mut AsyncApp) {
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
        self.sync.jumped(self.now_ms(), from_ms, target, target - live, seek.kind, true);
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
        if self.out_of_sync {
            return;
        }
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
        let queued = self.room.state().playlist.is_some()
            || playback.queue.iter().skip(playback.index + 1).any(|item| item.video_id() == Some(&next.video_id));
        let item = (!queued).then(|| play_item(next));
        self.playback.update(cx, |playback, cx| {
            if let Some(item) = item {
                playback.queue_last(vec![item], true, cx);
            }
            playback.preload_next(cx);
        });
    }

    /// The joined station's playlist from its live song on becomes the queue around the player's song, which plays on.
    fn arrange(&mut self, cx: &mut Context<Self>) {
        let state = self.room.state();
        let playback = self.playback.read(cx);
        if state.playlist.is_none() || state.room_id.as_deref().map(queue_id_of).as_ref() != Some(&playback.queue_id) {
            return;
        }
        let Some(current) = playback.current().filter(|item| item.video_id().is_some()).cloned() else { return };
        let at = playback.index;
        if self.out_of_sync && self.move_on_from(current.video_id().unwrap_or_default(), cx) {
            return;
        }
        let (items, index) = self.playlist_around(current, at);
        let playback = self.playback.read(cx);
        if index != playback.index || items != playback.queue {
            self.playback.update(cx, |playback, cx| playback.replace_around(items, index, cx));
        }
    }

    /// Out of sync on `song`, which the station's playlist no longer holds: the song that followed it plays from its
    /// start, or waits there when the player is paused, as when a queue loses its current item; after the last one,
    /// the first. False while the playlist holds `song`. In sync the room's next `now` moves on instead.
    fn move_on_from(&mut self, song: &str, cx: &mut Context<Self>) -> bool {
        let state = self.room.state();
        let Some(room_id) = state.room_id.as_deref() else { return false };
        let Some(playlist) = state.playlist.as_ref().filter(|playlist| !playlist.items.is_empty()) else {
            return false;
        };
        if playlist.items.iter().any(|track| track.video_id == song) {
            return false;
        }
        let playback = self.playback.read(cx);
        let held: HashSet<&str> = playlist.items.iter().map(|track| track.video_id.as_str()).collect();
        let follower = playback
            .queue
            .iter()
            .skip(playback.index + 1)
            .chain(playback.queue.iter().take(playback.index))
            .filter_map(QueueItem::video_id)
            .find(|video_id| held.contains(video_id))
            .map(str::to_owned);
        let play_when_ready = playback.play_when_ready();
        let items = live_first(
            &playlist.items,
            state.now.as_ref().map(|now| now.video_id.as_str()),
            state.next.as_ref().map(|next| next.video_id.as_str()),
            |track| track.video_id.as_str(),
        );
        let index = items.iter().position(|track| Some(track.video_id.as_str()) == follower.as_deref()).unwrap_or(0);
        self.log.info(&format!(
            "ymix: {song} left the playlist while it played out of sync, on to {}",
            follower.as_deref().unwrap_or("nothing")
        ));
        let items = items.into_iter().map(track_item).collect();
        let queue_id = queue_id_of(room_id);
        self.playback.update(cx, |playback, cx| {
            playback.set_queue(items, index, 0, Some(queue_id), play_when_ready, None, QueueOrigin::Single, cx)
        });
        true
    }

    /// The joined station's playlist as the player's queue, the song on for everyone first ([`live_first`]), with
    /// `song` in its place: one the playlist doesn't hold (its creator took it out while it plays) goes `at`. Without
    /// a playlist, `song` and the room's next.
    fn playlist_around(&self, song: QueueItem, at: usize) -> (Vec<QueueItem>, usize) {
        let state = self.room.state();
        let Some(playlist) = &state.playlist else {
            let next =
                state.next.as_ref().filter(|next| song.video_id() != Some(next.video_id.as_str())).map(play_item);
            return (std::iter::once(song).chain(next).collect(), 0);
        };
        let playlist = live_first(
            &playlist.items,
            state.now.as_ref().map(|now| now.video_id.as_str()),
            state.next.as_ref().map(|next| next.video_id.as_str()),
            |track| track.video_id.as_str(),
        );
        let mut items: Vec<QueueItem> = playlist.iter().map(|track| track_item(track)).collect();
        match playlist.iter().position(|track| song.video_id() == Some(track.video_id.as_str())) {
            Some(place) => {
                items[place] = song;
                (items, place)
            }
            None => {
                let index = at.min(items.len());
                items.insert(index, song);
                (items, index)
            }
        }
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
        if !self.following || self.behind || self.out_of_sync || !self.current_is_live(cx) || self.align_job.is_some() {
            return DRIFT_CHECK_MS;
        }
        let state = self.room.state();
        let Some(now) = &state.now else { return DRIFT_CHECK_MS };
        let current = self.current_video_id(cx);
        if current != Some(now.video_id.as_str()) {
            // The room's play is over and its next one unknown (reconnecting): the player goes on in the playlist
            // by itself.
            if self.is_station() && self.room.server_now() >= now.ends_at() {
                return DRIFT_CHECK_MS;
            }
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

    /// The player's queue is the joined room's, not another room's.
    fn on_room_queue(&self, cx: &App) -> bool {
        self.room
            .state()
            .room_id
            .as_deref()
            .is_some_and(|room_id| self.playback.read(cx).queue_id == queue_id_of(room_id))
    }

    fn is_station(&self) -> bool {
        self.room.state().room_id.as_deref().is_some_and(YmixStation::is_station_id)
    }

    /// Stops following the room's plays, the track, its trim and a pause kept as they are.
    fn leave_sync(&mut self, cx: &mut Context<Self>) {
        if self.out_of_sync {
            return;
        }
        self.out_of_sync = true;
        self.own_play = self.live_play.clone().filter(|play| self.current_video_id(cx) == Some(play.video_id.as_str()));
        self.align_job = None;
        self.fade_out_job = None;
        self.silenced = false;
        self.track(None, cx);
        self.set_fade_gain(1.0, cx);
        let room_id = self.room.state().room_id.clone();
        self.log.info(&format!("ymix: out of sync on {}", room_id.as_deref().unwrap_or("no room")));
        cx.notify();
    }

    /// The media position the room is at, past the skipped intro; before it while `play` has not started.
    fn live_position_ms(&self, play: &YmixPlay) -> i64 {
        self.room.server_now() - play.starts_at + play.skip_start_ms
    }
}

fn millis(ms: i64) -> Duration {
    Duration::from_millis(ms.max(0) as u64)
}
