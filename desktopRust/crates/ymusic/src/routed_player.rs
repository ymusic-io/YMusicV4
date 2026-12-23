//! The player every screen and control drives (the JVM `AppGraph.player`, its `RoutedPlayer`): this device's own
//! [`Playback`], or the device played on while [`crate::remote_play_mode::RemotePlayMode`] is on ([`RemotePlayback`]).
//! What the app shows of the other device is what it reports, never what was just asked of it.
//!
//! What acts on this device's own audio (play history, SponsorBlock, the video layer, live mode's locks, the host
//! side of remote play) holds the [`Playback`] itself.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::*;
use ym_engine::yt::{YtFeedItem, YtThumb};
use ym_mse::Tone;
use ym_remote_play::{
    QueueOrigin, RemoteConfig, RemoteDeviceIdentity, RemoteItem, RemoteLiveState, RemoteLoopMode, RemotePlaybackState,
    RemotePlaybackStatus, RemotePlayer, RemoteProgress, RemoteQueue, RemoteVideoQuality,
};

use crate::audio_effects::AudioEffects;
use crate::playback::{
    AudioTrackState, CaptionTrack, MediaDetails, Playback, PlaybackFailure, PlaybackState, QueueItem, QueueRequest,
    Source, VideoQualityState, queue_source_log,
};
use crate::queue_nav::LoopMode;
use crate::queue_source::{NextQueueSource, QUEUE_PAGE_UNCODED, QueueMore};
use crate::ymusic_account_dialog::follow;

/// The device played on as the app reads a player (the JVM `RemotePlayer`'s flows): its queue, status, progress and
/// settings, as it last reported them.
pub struct RemotePlayback {
    pub player: RemotePlayer,
    pub device: Option<RemoteDeviceIdentity>,
    pub capabilities: HashSet<String>,
    pub queue: Vec<QueueItem>,
    pub entry_ids: Vec<i64>,
    pub current_index: Option<usize>,
    pub queue_id: Option<String>,
    pub origin: QueueOrigin,
    pub more: Option<QueueMore>,
    pub loop_mode: LoopMode,
    pub shuffle: bool,
    pub state: PlaybackState,
    pub play_when_ready: bool,
    pub live: bool,
    pub progress: RemoteProgress,
    pub config: RemoteConfig,
    pub rate_locked: bool,
    pub order_lock: Option<LoopMode>,
    pub queue_locked: bool,
    pub live_state: Option<RemoteLiveState>,
    pub video_quality: VideoQualityState,
    pub sleep_timer_ms: Option<i64>,
    pub sleep_after_current: bool,
}

impl RemotePlayback {
    pub fn new(player: RemotePlayer, cx: &mut Context<Self>) -> Self {
        let mut playback = Self {
            device: None,
            capabilities: HashSet::new(),
            queue: Vec::new(),
            entry_ids: Vec::new(),
            current_index: None,
            queue_id: None,
            origin: QueueOrigin::Unknown,
            more: None,
            loop_mode: LoopMode::None,
            shuffle: false,
            state: PlaybackState::Idle,
            play_when_ready: false,
            live: false,
            progress: player.progress().borrow().to_owned(),
            config: *player.config().borrow(),
            rate_locked: false,
            order_lock: None,
            queue_locked: false,
            live_state: None,
            video_quality: VideoQualityState { options: Vec::new(), actual: String::new(), preferred: String::new() },
            sleep_timer_ms: *player.sleep_timer_ms().borrow(),
            sleep_after_current: *player.sleep_after_current().borrow(),
            player: player.clone(),
        };
        playback.show_queue(player.queue().borrow().clone());
        playback.show_status(player.status().borrow().clone());
        playback.device = player.device().borrow().clone();
        playback.capabilities = player.capabilities().borrow().clone();
        playback.rate_locked = *player.rate_locked().borrow();
        playback.order_lock = player.order_lock().borrow().map(loop_mode);
        playback.queue_locked = *player.queue_locked().borrow();
        playback.live_state = player.live().borrow().clone();
        playback.video_quality = video_quality(&player.video_quality().borrow());
        follow(player.device(), cx, |playback: &mut Self, device, cx| {
            playback.device = device;
            cx.notify();
        });
        follow(player.capabilities(), cx, |playback: &mut Self, capabilities, cx| {
            playback.capabilities = capabilities;
            cx.notify();
        });
        follow(player.queue(), cx, |playback: &mut Self, queue, cx| {
            playback.show_queue(queue);
            cx.notify();
        });
        follow(player.status(), cx, |playback: &mut Self, status, cx| {
            playback.show_status(status);
            cx.notify();
        });
        follow(player.progress(), cx, |playback: &mut Self, progress, cx| {
            playback.progress = progress;
            cx.notify();
        });
        follow(player.config(), cx, |playback: &mut Self, config, cx| {
            playback.config = config;
            cx.notify();
        });
        follow(player.rate_locked(), cx, |playback: &mut Self, locked, cx| {
            playback.rate_locked = locked;
            cx.notify();
        });
        follow(player.order_lock(), cx, |playback: &mut Self, lock, cx| {
            playback.order_lock = lock.map(loop_mode);
            cx.notify();
        });
        follow(player.queue_locked(), cx, |playback: &mut Self, locked, cx| {
            playback.queue_locked = locked;
            cx.notify();
        });
        follow(player.live(), cx, |playback: &mut Self, live, cx| {
            playback.live_state = live;
            cx.notify();
        });
        follow(player.video_quality(), cx, |playback: &mut Self, quality, cx| {
            playback.video_quality = video_quality(&quality);
            cx.notify();
        });
        follow(player.sleep_timer_ms(), cx, |playback: &mut Self, left, cx| {
            playback.sleep_timer_ms = left;
            cx.notify();
        });
        follow(player.sleep_after_current(), cx, |playback: &mut Self, armed, cx| {
            playback.sleep_after_current = armed;
            cx.notify();
        });
        playback
    }

    fn show_queue(&mut self, queue: RemoteQueue) {
        self.queue = queue.items.iter().map(remote_queue_item).collect();
        self.entry_ids = queue.entry_ids;
        self.current_index = queue.current_index.filter(|index| *index < self.queue.len());
        self.queue_id = queue.queue_id;
        self.origin = queue.origin;
        self.loop_mode = loop_mode(queue.loop_mode);
        self.shuffle = queue.shuffle;
        self.more = queue.more.map(|more| QueueMore {
            total_count: more.total_count,
            has_more: more.has_more,
            loading: more.loading,
            error: more.failed.then(|| more.error_code.unwrap_or_else(|| QUEUE_PAGE_UNCODED.to_owned())),
            resume_token: None,
        });
    }

    fn show_status(&mut self, status: RemotePlaybackStatus) {
        self.state = match status.state {
            RemotePlaybackState::Uninitialized { is_initializing } => PlaybackState::Uninitialized { is_initializing },
            RemotePlaybackState::Idle => PlaybackState::Idle,
            RemotePlaybackState::Prepared { play_when_ready, buffering, ended } => {
                PlaybackState::Prepared { play_when_ready, buffering, ended }
            }
            RemotePlaybackState::Error(error) => PlaybackState::Error(PlaybackFailure {
                code: error.code,
                user_message: error.user_message,
                retry: error.can_retry,
                need_reset: false,
            }),
        };
        self.live = status.live;
        self.play_when_ready = status.play_when_ready;
    }

    pub fn current(&self) -> Option<&QueueItem> {
        self.current_index.and_then(|index| self.queue.get(index))
    }

    /// The device lists `capability` ([`ym_remote_play::RemoteCapability`]).
    pub fn has(&self, capability: &str) -> bool {
        self.capabilities.contains(capability)
    }
}

/// The JVM `PlayableItem` the device's queue entry shows as. An entry only the device can play keeps its
/// `remote-play:entry/` uri as its path: it is never opened here.
fn remote_queue_item(item: &RemoteItem) -> QueueItem {
    let thumbs = |url: &Option<String>| url.iter().map(|url| YtThumb { url: url.clone(), w: None, h: None }).collect();
    match item {
        RemoteItem::YouTube(video) => QueueItem {
            source: Source::YouTube(video.video_id.clone()),
            title: item.display_title(),
            artist: video.artist.clone(),
            duration_ms: video.duration_ms,
            duration_label: video.duration.clone().or_else(|| video.duration_ms.map(crate::mini_player::clock)),
            thumbs: thumbs(&video.thumbnail_url),
            media_id: None,
            history_code: None,
            youtube_vid: None,
            loudness_gain_db: None,
            live: video.live,
        },
        RemoteItem::Local(local) => QueueItem {
            source: Source::Local(PathBuf::from(&local.uri)),
            title: item.display_title(),
            artist: item.display_subtitle().map(str::to_owned),
            duration_ms: local.duration_ms,
            duration_label: local.duration_ms.map(crate::mini_player::clock),
            thumbs: thumbs(&local.thumbnail_url),
            media_id: None,
            history_code: None,
            youtube_vid: local.video_id.clone(),
            loudness_gain_db: None,
            live: false,
        },
    }
}

fn video_quality(quality: &RemoteVideoQuality) -> VideoQualityState {
    VideoQualityState {
        options: quality.options.iter().map(|option| (option.quality.clone(), option.label.clone())).collect(),
        actual: quality.actual_quality.clone(),
        preferred: quality.preferred_quality.clone(),
    }
}

fn loop_mode(mode: RemoteLoopMode) -> LoopMode {
    match mode {
        RemoteLoopMode::None => LoopMode::None,
        RemoteLoopMode::One => LoopMode::One,
        RemoteLoopMode::All => LoopMode::All,
    }
}

fn remote_loop_mode(mode: LoopMode) -> RemoteLoopMode {
    match mode {
        LoopMode::None => RemoteLoopMode::None,
        LoopMode::One => RemoteLoopMode::One,
        LoopMode::All => RemoteLoopMode::All,
    }
}

fn remote_items(items: &[QueueItem]) -> Vec<RemoteItem> {
    items.iter().map(crate::remote_play::remote_item).collect()
}

/// The routed player's state, read at one moment: this device's or the played-on device's (the JVM `RoutedState`).
#[derive(Clone, Copy)]
pub enum PlayerView<'a> {
    Local(&'a Playback),
    Remote(&'a RemotePlayback),
}

impl<'a> PlayerView<'a> {
    pub fn is_remote(&self) -> bool {
        matches!(self, Self::Remote(_))
    }

    /// This device's own playback, while it is the one shown.
    pub fn local(&self) -> Option<&'a Playback> {
        match self {
            Self::Local(playback) => Some(playback),
            Self::Remote(_) => None,
        }
    }

    pub fn queue(&self) -> &'a [QueueItem] {
        match self {
            Self::Local(playback) => &playback.queue,
            Self::Remote(remote) => &remote.queue,
        }
    }

    /// The current item's place in [`Self::queue`]; 0 while nothing is current.
    pub fn index(&self) -> usize {
        match self {
            Self::Local(playback) => playback.index,
            Self::Remote(remote) => remote.current_index.unwrap_or(0),
        }
    }

    pub fn current(&self) -> Option<&'a QueueItem> {
        match self {
            Self::Local(playback) => playback.current(),
            Self::Remote(remote) => remote.current(),
        }
    }

    /// The queue's id; empty while it has none.
    pub fn queue_id(&self) -> &'a str {
        match self {
            Self::Local(playback) => &playback.queue_id,
            Self::Remote(remote) => remote.queue_id.as_deref().unwrap_or_default(),
        }
    }

    pub fn more(&self) -> Option<&'a QueueMore> {
        match self {
            Self::Local(playback) => playback.more.as_ref(),
            Self::Remote(remote) => remote.more.as_ref(),
        }
    }

    pub fn state(&self) -> &'a PlaybackState {
        match self {
            Self::Local(playback) => &playback.state,
            Self::Remote(remote) => &remote.state,
        }
    }

    pub fn play_when_ready(&self) -> bool {
        match self {
            Self::Local(playback) => playback.play_when_ready(),
            Self::Remote(remote) => remote.play_when_ready,
        }
    }

    /// [`Playback::is_playing`]: the intent, not the engine's buffering.
    pub fn is_playing(&self) -> bool {
        self.play_when_ready() && !self.state().is_ended()
    }

    pub fn is_buffering_or_loading(&self) -> bool {
        match self {
            Self::Local(playback) => playback.is_buffering_or_loading(),
            Self::Remote(remote) => match &remote.state {
                PlaybackState::Prepared { buffering, .. } => *buffering,
                PlaybackState::Uninitialized { is_initializing } => *is_initializing,
                PlaybackState::Idle => remote.play_when_ready,
                PlaybackState::Error(_) => false,
            },
        }
    }

    pub fn position_ms(&self) -> i64 {
        match self {
            Self::Local(playback) => playback.position_ms,
            Self::Remote(remote) => remote.progress.position_ms,
        }
    }

    /// 0 while unknown.
    pub fn duration_ms(&self) -> i64 {
        match self {
            Self::Local(playback) => playback.duration_ms,
            Self::Remote(remote) => remote.progress.duration_ms.unwrap_or(0),
        }
    }

    pub fn buffered_ms(&self) -> i64 {
        match self {
            Self::Local(playback) => playback.buffered_ms,
            Self::Remote(remote) => remote.progress.buffered_position_ms,
        }
    }

    pub fn live(&self) -> bool {
        match self {
            Self::Local(playback) => playback.live,
            Self::Remote(remote) => remote.live,
        }
    }

    pub fn seekable(&self) -> bool {
        match self {
            Self::Local(playback) => playback.seekable,
            Self::Remote(remote) => remote.progress.seekable,
        }
    }

    /// SponsorBlock's spans for the current item: this device's own, none for another device.
    pub fn skip_segments(&self) -> &'a [(i64, i64)] {
        match self {
            Self::Local(playback) => playback.skip_segments(),
            Self::Remote(_) => &[],
        }
    }

    pub fn has_next(&self) -> bool {
        match self {
            Self::Local(playback) => playback.has_next(),
            Self::Remote(remote) => {
                let len = remote.queue.len();
                remote.current_index.is_some_and(|index| index + 1 < len)
                    || (len > 1 && (remote.shuffle || remote.loop_mode == LoopMode::All))
                    || remote.more.as_ref().is_some_and(|more| more.has_more)
            }
        }
    }

    pub fn loop_mode(&self) -> LoopMode {
        match self {
            Self::Local(playback) => playback.nav.loop_mode,
            Self::Remote(remote) => remote.loop_mode,
        }
    }

    pub fn shuffle(&self) -> bool {
        match self {
            Self::Local(playback) => playback.nav.shuffle,
            Self::Remote(remote) => remote.shuffle,
        }
    }

    /// The sleep timer's time left; another device's counts down from what it last reported.
    pub fn sleep_remaining(&self) -> Option<Duration> {
        match self {
            Self::Local(playback) => playback.sleep_remaining(),
            Self::Remote(remote) => {
                remote.sleep_timer_ms.map(|left| Duration::from_millis(u64::try_from(left).unwrap_or(0)))
            }
        }
    }

    pub fn sleep_after_current(&self) -> bool {
        match self {
            Self::Local(playback) => playback.sleep_after_current,
            Self::Remote(remote) => remote.sleep_after_current,
        }
    }

    pub fn volume(&self) -> f32 {
        match self {
            Self::Local(playback) => playback.volume,
            Self::Remote(remote) => remote.config.volume,
        }
    }

    /// The speed, pitch and tone the controls show.
    pub fn effects(&self) -> AudioEffects {
        match self {
            Self::Local(playback) => playback.effects,
            Self::Remote(remote) => {
                let (config, tone) = (&remote.config, &remote.config.tone);
                AudioEffects {
                    speed: config.speed,
                    pitch: config.pitch,
                    tone: Tone {
                        eq_db: tone.eq_db,
                        bass_db: tone.bass_db,
                        virtualizer: tone.virtualizer,
                        preamp_db: tone.preamp_db,
                    },
                }
            }
        }
    }

    /// The tone is applied: false while another device's own system effects bypass it (the JVM
    /// `PlaybackConfig.inAppAudioFx`); this computer has none.
    pub fn in_app_audio_fx(&self) -> bool {
        match self {
            Self::Local(_) => true,
            Self::Remote(remote) => remote.config.tone.in_app,
        }
    }

    /// The speed playback goes at ([`Playback::speed`]).
    pub fn speed(&self) -> f32 {
        match self {
            Self::Local(playback) => playback.speed(),
            Self::Remote(remote) => remote.config.speed,
        }
    }

    pub fn video_quality(&self) -> VideoQualityState {
        match self {
            Self::Local(playback) => playback.video_quality(),
            Self::Remote(remote) => remote.video_quality.clone(),
        }
    }

    /// Captions are on: another device's are its own, never listed here (the JVM `RemotePlayer.captions`).
    pub fn captions(&self) -> bool {
        self.local().is_some_and(|playback| playback.captions)
    }

    pub fn caption_tracks(&self) -> &'a [CaptionTrack] {
        self.local().map_or(&[], |playback| &playback.caption_tracks)
    }

    pub fn caption_selected(&self) -> Option<&'a str> {
        self.local().and_then(|playback| playback.caption_selected.as_deref())
    }

    pub fn caption_lines(&self) -> &'a [(i64, String)] {
        self.local().map_or(&[], |playback| &playback.caption_lines)
    }

    /// The current item's audio tracks; another device lists none (the JVM `RemotePlayer.audioTracks`).
    pub fn audio_tracks(&self) -> AudioTrackState {
        self.local().map(Playback::audio_tracks).unwrap_or_default()
    }

    /// The loaded video's channel: this device's player reports it, another device's does not.
    pub fn current_details(&self) -> Option<&'a MediaDetails> {
        match self {
            Self::Local(playback) => playback.current_details(),
            Self::Remote(_) => None,
        }
    }
}

/// [`Playback`], or [`RemotePlayback`] while it is set; every control goes through it. It notifies whenever the one
/// shown changes, or it does.
pub struct RoutedPlayer {
    local: Entity<Playback>,
    remote: Option<Entity<RemotePlayback>>,
    /// The last play tap on another device and that device's queue id then ([`Playback`] keeps its own).
    last_request: Option<QueueRequest>,
    last_request_queue_id: Option<String>,
    _local: Subscription,
    _remote: Option<Subscription>,
}

impl RoutedPlayer {
    pub fn new(local: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        Self {
            _local: cx.observe(&local, |_, _, cx| cx.notify()),
            local,
            remote: None,
            last_request: None,
            last_request_queue_id: None,
            _remote: None,
        }
    }

    /// The device played on; `None` while this device plays for itself.
    pub fn remote(&self) -> Option<&Entity<RemotePlayback>> {
        self.remote.as_ref()
    }

    /// Routes every control to `remote` from now on, or back to this device's own player.
    pub fn set_remote(&mut self, remote: Option<Entity<RemotePlayback>>, cx: &mut Context<Self>) {
        if self.remote.as_ref().map(Entity::entity_id) == remote.as_ref().map(Entity::entity_id) {
            return;
        }
        self._remote = remote.as_ref().map(|remote| cx.observe(remote, |_, _, cx| cx.notify()));
        self.remote = remote;
        cx.notify();
    }

    pub fn view<'a>(&self, cx: &'a App) -> PlayerView<'a> {
        match &self.remote {
            Some(remote) => PlayerView::Remote(remote.read(cx)),
            None => PlayerView::Local(self.local.read(cx)),
        }
    }

    fn target(&self, cx: &App) -> Option<RemotePlayer> {
        self.remote.as_ref().map(|remote| remote.read(cx).player.clone())
    }

    /// The JVM PlaybackCoordinator.startOnce against the played-on device's queue as it last reported it.
    fn start_once(&mut self, request: QueueRequest, remote: &RemotePlayer, cx: &App, start: impl FnOnce()) {
        let Some(shown) = &self.remote else { return };
        let shown = shown.read(cx);
        let repeat = self.last_request.as_ref() == Some(&request)
            && shown.queue_id.is_some()
            && shown.queue_id == self.last_request_queue_id
            && shown.current().map(|item| &item.source) == request.sources.get(request.index)
            && !shown.state.is_ended()
            && !matches!(shown.state, PlaybackState::Error(_));
        if repeat {
            if !shown.play_when_ready {
                remote.play();
            }
            return;
        }
        let queue_id = shown.queue_id.clone();
        start();
        self.last_request = Some(request);
        self.last_request_queue_id = queue_id;
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.toggle_play(),
            None => self.local.update(cx, |playback, cx| playback.toggle(cx)),
        }
    }

    pub fn play(&mut self, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.play(),
            None => self.local.update(cx, |playback, cx| playback.play(cx)),
        }
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.pause(),
            None => self.local.update(cx, |playback, cx| playback.pause(cx)),
        }
    }

    /// The JVM Now Playing retry: the failed item again, playing.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.play(),
            None => self.local.update(cx, |playback, cx| playback.retry(cx)),
        }
    }

    pub fn seek(&mut self, position_ms: i64, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.seek_to(position_ms),
            None => self.local.update(cx, |playback, cx| playback.seek(position_ms, cx)),
        }
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.skip_next(),
            None => self.local.update(cx, |playback, cx| playback.next(cx)),
        }
    }

    pub fn previous(&mut self, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.skip_prev(),
            None => self.local.update(cx, |playback, cx| playback.previous(cx)),
        }
    }

    pub fn jump_to(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.play_at(index),
            None => self.local.update(cx, |playback, cx| playback.jump_to(index, cx)),
        }
    }

    pub fn set_loop_mode(&mut self, mode: LoopMode, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_loop_mode(remote_loop_mode(mode)),
            None => self.local.update(cx, |playback, cx| playback.set_loop_mode(mode, cx)),
        }
    }

    pub fn set_shuffle(&mut self, shuffle: bool, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_shuffle(shuffle),
            None => self.local.update(cx, |playback, cx| playback.set_shuffle(shuffle, cx)),
        }
    }

    pub fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_volume(volume),
            None => self.local.update(cx, |playback, cx| playback.set_volume(volume, cx)),
        }
    }

    /// Applies and saves `change` to this computer's own effects.
    fn change_effects(&mut self, change: impl FnOnce(&mut AudioEffects), cx: &mut Context<Self>) {
        self.local.update(cx, |playback, cx| {
            let mut effects = playback.effects;
            change(&mut effects);
            playback.set_effects(effects, cx);
        });
    }

    pub fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_speed(speed),
            None => self.change_effects(|effects| effects.speed = speed, cx),
        }
    }

    pub fn set_pitch(&mut self, pitch: f32, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_pitch(pitch),
            None => self.change_effects(|effects| effects.pitch = pitch, cx),
        }
    }

    pub fn set_eq_bands(&mut self, bands: [f32; 10], cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_eq_bands(&bands),
            None => self.change_effects(|effects| effects.tone.eq_db = bands, cx),
        }
    }

    /// Band `index` alone: on another device, a band set before it that it has not reported yet is kept.
    pub fn set_eq_band(&mut self, index: usize, db: f32, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_eq_band(index, db),
            None if index < 10 => self.change_effects(|effects| effects.tone.eq_db[index] = db, cx),
            None => {}
        }
    }

    pub fn set_bass_boost(&mut self, db: f32, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_bass_boost(db),
            None => self.change_effects(|effects| effects.tone.bass_db = db, cx),
        }
    }

    pub fn set_virtualizer(&mut self, width: f32, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_virtualizer(width),
            None => self.change_effects(|effects| effects.tone.virtualizer = width, cx),
        }
    }

    pub fn set_preamp(&mut self, db: f32, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_preamp(db),
            None => self.change_effects(|effects| effects.tone.preamp_db = db, cx),
        }
    }

    /// Another device runs its own timer, armed and disarmed from here.
    pub fn set_sleep_timer(&mut self, duration: Option<Duration>, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => {
                remote.set_sleep_timer(duration.map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)))
            }
            None => self.local.update(cx, |playback, cx| playback.set_sleep_timer(duration, cx)),
        }
    }

    pub fn set_sleep_after_current(&mut self, enabled: bool, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.set_sleep_after_current(enabled),
            None => self.local.update(cx, |playback, cx| playback.set_sleep_after_current(enabled, cx)),
        }
    }

    /// The captions, the audio track and a reload are this device's own player's: another device takes none of
    /// them (the JVM `RemotePlayer`).
    pub fn set_captions(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.remote.is_none() {
            self.local.update(cx, |playback, cx| playback.set_captions(visible, cx));
        }
    }

    pub fn select_caption(&mut self, id: String, cx: &mut Context<Self>) {
        if self.remote.is_none() {
            self.local.update(cx, |playback, cx| playback.select_caption(id, cx));
        }
    }

    pub fn select_audio_track(&mut self, id: String, cx: &mut Context<Self>) {
        if self.remote.is_none() {
            self.local.update(cx, |playback, cx| playback.select_audio_track(id, cx));
        }
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if self.remote.is_none() {
            self.local.update(cx, |playback, cx| playback.reload(cx));
        }
    }

    pub fn set_quality(&mut self, quality: String, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.select_video_quality(&quality),
            None => self.local.update(cx, |playback, cx| playback.set_quality(quality, cx)),
        }
    }

    pub fn load_more(&mut self, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.load_more(),
            None => self.local.update(cx, |playback, cx| playback.load_more(cx)),
        }
    }

    pub fn clear_queue(&mut self, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.clear_queue(),
            None => self.local.update(cx, |playback, cx| playback.clear_queue(cx)),
        }
    }

    pub fn remove_at(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.remove_at(index),
            None => self.local.update(cx, |playback, cx| playback.remove_at(index, cx)),
        }
    }

    pub fn move_item(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.move_item(from, to),
            None => self.local.update(cx, |playback, cx| playback.move_item(from, to, cx)),
        }
    }

    pub fn move_next(&mut self, from: usize, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.move_to_play_next(from),
            None => self.local.update(cx, |playback, cx| playback.move_next(from, cx)),
        }
    }

    /// [`Playback::queue_next`]; another device is sent the JVM `addToPlayNext`.
    pub fn queue_next(&mut self, items: Vec<QueueItem>, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.add_to_play_next(&remote_items(&items)),
            None => self.local.update(cx, |playback, cx| playback.queue_next(items, cx)),
        }
    }

    /// [`Playback::queue_last`]; another device is sent the JVM `add`.
    pub fn queue_last(&mut self, items: Vec<QueueItem>, owner: bool, cx: &mut Context<Self>) {
        match self.target(cx) {
            Some(remote) => remote.add(&remote_items(&items), None),
            None => self.local.update(cx, |playback, cx| playback.queue_last(items, owner, cx)),
        }
    }

    /// [`Playback::play_playlist`].
    pub fn play_playlist(
        &mut self,
        item: YtFeedItem,
        videos: Vec<YtFeedItem>,
        url: String,
        total_count: Option<i32>,
        cx: &mut Context<Self>,
    ) {
        let Some(remote) = self.target(cx) else {
            return self.local.update(cx, |playback, cx| playback.play_playlist(item, videos, url, total_count, cx));
        };
        let videos: Vec<YtFeedItem> = videos.into_iter().filter(|video| video.kind == "video").collect();
        if videos.is_empty() {
            return;
        }
        let index = videos.iter().position(|candidate| candidate.id == item.id).unwrap_or(0);
        let items: Vec<QueueItem> = videos.iter().map(QueueItem::from_feed).collect();
        let request = QueueRequest::new("playlist", &items, index, Some("playlist".to_owned()), None);
        let source = NextQueueSource::playlist(url, &videos, total_count, queue_source_log(cx));
        self.start_once(request, &remote, cx, || {
            let token = source.as_ref().and_then(NextQueueSource::resume_token);
            remote.set_queue(&remote_items(&items), index, 0, true, None, token.as_deref(), QueueOrigin::Playlist);
        });
    }

    /// [`Playback::play_feed`].
    pub fn play_feed(&mut self, item: YtFeedItem, section: Option<Vec<YtFeedItem>>, cx: &mut Context<Self>) {
        let Some(remote) = self.target(cx) else {
            return self.local.update(cx, |playback, cx| playback.play_feed(item, section, cx));
        };
        match section {
            Some(section) => {
                let index = section.iter().position(|candidate| candidate.id == item.id).unwrap_or(0);
                let items: Vec<QueueItem> = section.iter().map(QueueItem::from_feed).collect();
                let request = QueueRequest::new("playlist", &items, index, None, None);
                self.start_once(request, &remote, cx, || {
                    remote.set_queue(&remote_items(&items), index, 0, true, None, None, QueueOrigin::Playlist);
                });
            }
            None => self.start_radio(QueueItem::from_feed(&item), cx),
        }
    }

    /// [`Playback::start_radio`].
    pub fn start_radio(&mut self, item: QueueItem, cx: &mut Context<Self>) {
        let Some(remote) = self.target(cx) else {
            return self.local.update(cx, |playback, cx| playback.start_radio(item, cx));
        };
        let Some(video_id) = item.video_id().map(str::to_owned) else { return };
        let items = vec![item];
        let request = QueueRequest::new("radio", &items, 0, Some(format!("radio:{video_id}")), None);
        let token = NextQueueSource::radio(&video_id, queue_source_log(cx)).resume_token();
        let shown = self.remote.as_ref().map(|shown| shown.read(cx));
        let plays_on = shown.and_then(|shown| shown.current().and_then(QueueItem::video_id)) == Some(video_id.as_str());
        let paused = shown.is_some_and(|shown| !shown.play_when_ready);
        self.start_once(request, &remote, cx, || {
            if plays_on {
                remote.set_queue_around(&remote_items(&items), 0, token.as_deref(), QueueOrigin::Radio);
                if paused {
                    remote.play();
                }
            } else {
                remote.set_queue(&remote_items(&items), 0, 0, true, None, token.as_deref(), QueueOrigin::Radio);
            }
        });
    }

    /// [`Playback::play_link`].
    pub fn play_link(
        &mut self,
        item: YtFeedItem,
        playlist_url: Option<String>,
        start_ms: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let Some(remote) = self.target(cx) else {
            return self.local.update(cx, |playback, cx| playback.play_link(item, playlist_url, start_ms, cx));
        };
        let log = queue_source_log(cx);
        let source = match playlist_url {
            Some(url) => NextQueueSource::playlist(url, std::slice::from_ref(&item), None, log),
            None => Some(NextQueueSource::radio(&item.id, log)),
        };
        let token = source.as_ref().and_then(NextQueueSource::resume_token);
        let items = remote_items(&[QueueItem::from_feed(&item)]);
        remote.set_queue(&items, 0, start_ms.unwrap_or(0).max(0), true, None, token.as_deref(), QueueOrigin::Link);
    }

    /// [`Playback::play_queue`].
    pub fn play_queue(
        &mut self,
        items: Vec<QueueItem>,
        index: usize,
        shuffle: Option<bool>,
        origin: QueueOrigin,
        cx: &mut Context<Self>,
    ) {
        let Some(remote) = self.target(cx) else {
            return self.local.update(cx, |playback, cx| playback.play_queue(items, index, shuffle, origin, cx));
        };
        let index = index.min(items.len().saturating_sub(1));
        let request = QueueRequest::new("library", &items, index, None, shuffle);
        self.start_once(request, &remote, cx, || {
            if let Some(shuffle) = shuffle {
                remote.set_shuffle(shuffle);
            }
            remote.set_queue(&remote_items(&items), index, 0, true, None, None, origin);
        });
    }

    /// [`Playback::resume_queue`].
    #[allow(clippy::too_many_arguments)]
    pub fn resume_queue(
        &mut self,
        queue_id: String,
        items: Vec<QueueItem>,
        index: usize,
        start_ms: i64,
        source_token: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(remote) = self.target(cx) else {
            return self
                .local
                .update(cx, |playback, cx| playback.resume_queue(queue_id, items, index, start_ms, source_token, cx));
        };
        if items.is_empty() {
            return;
        }
        let index = index.min(items.len() - 1);
        let from_beginning = start_ms <= 0;
        let request =
            QueueRequest::new("resume", &items, index, Some(format!("resume:{queue_id}:{from_beginning}")), None);
        let token = source_token
            .and_then(|token| NextQueueSource::resume(&token, &items, queue_source_log(cx)))
            .and_then(|source| source.resume_token());
        self.start_once(request, &remote, cx, || {
            remote.set_queue(
                &remote_items(&items),
                index,
                start_ms.max(0),
                true,
                Some(&queue_id),
                token.as_deref(),
                QueueOrigin::Resume,
            );
        });
    }
}

/// The process's routed player.
pub struct RoutedPlayerHandle(pub Entity<RoutedPlayer>);

impl Global for RoutedPlayerHandle {}

pub fn current(cx: &App) -> Option<Entity<RoutedPlayer>> {
    cx.try_global::<RoutedPlayerHandle>().map(|handle| handle.0.clone())
}
