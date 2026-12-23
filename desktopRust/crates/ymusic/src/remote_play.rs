//! Remote play on this computer (the JVM `RemotePlay`): the ymusic account's phones control its player.
//!
//! While an account is signed in and [`CONTROL_ALLOWED_KEY`] is on, it publishes itself, listens on the local network
//! and serves [`Playback`] and its live mode to its controllers; once either turns false it stops listening and
//! withdraws its record. An app that merely closes withdraws nothing: the account lists the computer as offline.
//! While the computer itself plays on a TV ([`RemotePlayMode::playing_on`]) nobody controls it. The controlling end
//! is [`YmixServices::remote_devices`].

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui_kit::*;
use tokio::sync::{OnceCell, watch};
use ym_common::log::Logger;
use ym_engine::yt::YtThumb;
use ym_remote_play::{
    HostMore, HostPlayer, HostProgress, HostQueueRequest, HostState, HostStatus, PlayerJob, PlayerThread, QueueOrigin,
    RemoteController, RemoteDevice, RemoteDeviceIdentity, RemoteDevices, RemoteHost, RemoteItem, RemoteLiveFailure,
    RemoteLiveHost, RemoteLivePlay, RemoteLiveState, RemoteLiveTrack, RemoteLocalItem, RemoteLoopMode,
    RemotePlayerError, RemoteQualityOption, RemoteTone, RemoteVideoQuality, RemoteYouTubeItem,
    default_remote_device_name, remote_device_name,
};
use ym_ymix::{YmixRoom, YmixStation, YmixTrack};
use ym_ymusic_account::YmusicAccountState;

use crate::audio_effects::{AudioEffects, GAIN_RANGE, PITCH_RANGE, VIRTUALIZER_RANGE};
use crate::graph::AppGraph;
use crate::playback::{Playback, PlaybackFailure, PlaybackState, QueueItem, Source, queue_source_log};
use crate::queue_nav::LoopMode;
use crate::queue_source::NextQueueSource;
use crate::remote_play_mode::RemotePlayMode;
use crate::shell::ShellHandle;
use crate::ymix_live::YmixLive;
use crate::ymix_services::YmixServices;
use crate::ymusic_account_dialog::follow;

/// Whether the account's other devices may control this one (the JVM `AppSettings.remoteControlAllowed`).
pub const CONTROL_ALLOWED_KEY: &str = "remotePlay.allowControl";
/// After a publish ends with its session, the next one waits this long.
const REPUBLISH_WAIT: Duration = Duration::from_secs(30);

/// What this device calls itself to the account's other devices, looked up once off the caller's thread; `None`
/// until then, and for a device without a usable name.
#[derive(Clone)]
pub struct DeviceName {
    name: Arc<OnceCell<Option<String>>>,
    log: Logger,
}

impl DeviceName {
    pub(crate) fn look_up(tokio: &tokio::runtime::Handle, log: &Logger) -> Self {
        let device_name = Self { name: Arc::new(OnceCell::new()), log: log.fork("remote-play") };
        let looking_up = device_name.clone();
        tokio.spawn(async move { looking_up.named().await });
        device_name
    }

    pub fn get(&self) -> Option<String> {
        self.name.get().cloned().flatten()
    }

    /// The name once looked up.
    pub async fn named(&self) -> Option<String> {
        self.name.get_or_init(|| look_up_name(self.log.clone())).await.clone()
    }
}

async fn look_up_name(log: Logger) -> Option<String> {
    match tokio::task::spawn_blocking(|| remote_device_name(&default_remote_device_name(), "")).await {
        Ok(name) => Some(name).filter(|name| !name.is_empty()),
        Err(error) => {
            log.warn("remote play: naming this device failed", Some(&error));
            None
        }
    }
}

/// Whether this computer plays on `device` (the JVM `RemotePlay.playsOn`): a computer plays on a TV only.
pub fn plays_on(device: &RemoteDevice) -> bool {
    device.kind == RemoteDeviceIdentity::KIND_TV
}

/// The process's remote play, for the account page; absent without ymix.
pub struct RemotePlayHandle(pub Entity<RemotePlay>);

impl Global for RemotePlayHandle {}

pub fn current(cx: &App) -> Option<Entity<RemotePlay>> {
    cx.try_global::<RemotePlayHandle>().map(|handle| handle.0.clone())
}

/// Redraws the view whenever remote play changes, or ymix brings, replaces or takes it away.
pub fn observe<V: 'static>(cx: &mut Context<V>) -> Subscription {
    let mut _observing = current(cx).map(|remote| cx.observe(&remote, |_, _, cx| cx.notify()));
    cx.observe_global::<RemotePlayHandle>(move |_, cx| {
        _observing = current(cx).map(|remote| cx.observe(&remote, |_, _, cx| cx.notify()));
        cx.notify();
    })
}

pub struct RemotePlay {
    host: RemoteHost,
    playback: Entity<Playback>,
    live: Entity<YmixLive>,
    room: Arc<YmixRoom>,
    controllers: Vec<RemoteController>,
    signed_in: bool,
    control_allowed: bool,
    published: watch::Sender<bool>,
    seen_room: Option<String>,
    publishing: Publishing,
    _jobs: Task<()>,
    _observers: [Subscription; 3],
}

/// The publish loop; dropping it ends the loop.
struct Publishing(tokio::task::AbortHandle);

impl Drop for Publishing {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl RemotePlay {
    pub fn new(
        ymix: &Arc<YmixServices>,
        playback: Entity<Playback>,
        live: Entity<YmixLive>,
        mode: &Entity<RemotePlayMode>,
        cx: &mut Context<Self>,
    ) -> Self {
        let (jobs, mut queued) = mpsc::unbounded::<PlayerJob>();
        let device_name = ymix.device_name.clone();
        let identity: Arc<dyn Fn() -> RemoteDeviceIdentity + Send + Sync> = Arc::new(move || {
            let kind = RemoteDeviceIdentity::KIND_DESKTOP.to_owned();
            RemoteDeviceIdentity { name: device_name.get().unwrap_or_else(|| kind.clone()), kind }
        });
        let host = RemoteHost::new(identity.clone(), Arc::new(MainThread(jobs)), true);
        let (target, live_target, room) = (playback.clone(), live.clone(), ymix.room.clone());
        let jobs = cx.spawn(async move |_, cx| {
            while let Some(job) = queued.next().await {
                cx.update(|cx| {
                    job(&mut AppPlayer { playback: &target, live: &live_target, room: &room, cx });
                });
            }
        });
        host.set_playing_on(mode.read(cx).playing_on().map(str::to_owned));
        let observers = [
            cx.observe(&playback, |remote, _, cx| remote.player_changed(cx)),
            cx.observe(&live, |remote, _, cx| remote.player_changed(cx)),
            cx.observe(mode, |remote, mode, cx| {
                remote.host.set_playing_on(mode.read(cx).playing_on().map(str::to_owned))
            }),
        ];
        follow(ymix.room.subscribe(), cx, |remote: &mut Self, state, cx| {
            if state.room_id != remote.seen_room {
                remote.seen_room = state.room_id.clone();
                remote.player_changed(cx);
            }
        });
        follow(host.controllers(), cx, |remote: &mut Self, controllers, cx| {
            remote.controllers = controllers;
            cx.notify();
        });
        follow(ymix.accounts.subscribe(), cx, |remote: &mut Self, state, cx| {
            remote.signed_in = matches!(state, YmusicAccountState::SignedIn(_));
            remote.republish();
            cx.notify();
        });
        let graph = cx.global::<AppGraph>();
        let control_allowed = graph.settings.boolean(CONTROL_ALLOWED_KEY, true).unwrap_or_else(|error| {
            graph.log.warn(&format!("remote play: reading {CONTROL_ALLOWED_KEY} failed"), Some(error.as_ref()));
            true
        });
        let signed_in = matches!(ymix.accounts.state(), YmusicAccountState::SignedIn(_));
        let (published, publish_states) = watch::channel(signed_in && control_allowed);
        let publishing = graph.tokio.spawn(publish_while(
            ymix.remote_devices.clone(),
            host.clone(),
            ymix.device_name.clone(),
            identity,
            publish_states,
        ));
        Self {
            host,
            playback,
            live,
            seen_room: ymix.room.state().room_id.clone(),
            room: ymix.room.clone(),
            controllers: Vec::new(),
            signed_in,
            control_allowed,
            published,
            publishing: Publishing(publishing.abort_handle()),
            _jobs: jobs,
            _observers: observers,
        }
    }

    /// The devices controlling this one now.
    pub fn controllers(&self) -> &[RemoteController] {
        &self.controllers
    }

    /// Whether the account's other devices may control this one.
    pub fn control_allowed(&self) -> bool {
        self.control_allowed
    }

    pub fn set_control_allowed(&mut self, allowed: bool, cx: &mut Context<Self>) {
        if self.control_allowed == allowed {
            return;
        }
        self.control_allowed = allowed;
        crate::settings_view::save_setting(CONTROL_ALLOWED_KEY, allowed.to_string(), cx);
        self.republish();
        cx.notify();
    }

    /// Ends the publish loop: ymix's url changed or went.
    pub fn close(&mut self) {
        self.publishing.0.abort();
    }

    fn republish(&self) {
        let published = self.signed_in && self.control_allowed;
        self.published.send_if_modified(|current| std::mem::replace(current, published) != published);
    }

    fn player_changed(&self, cx: &mut App) {
        let (playback, live, room) = (self.playback.clone(), self.live.clone(), self.room.clone());
        self.host.player_changed(&mut AppPlayer { playback: &playback, live: &live, room: &room, cx });
    }
}

/// The JVM `RemotePlay.init` loop: withdraws the record while not `published`, else publishes again each time a
/// session ends.
async fn publish_while(
    devices: RemoteDevices,
    host: RemoteHost,
    device_name: DeviceName,
    identity: Arc<dyn Fn() -> RemoteDeviceIdentity + Send + Sync>,
    mut published: watch::Receiver<bool>,
) {
    loop {
        let on = *published.borrow_and_update();
        let serving = async {
            if !on {
                devices.unpublish().await;
                return std::future::pending().await;
            }
            device_name.named().await;
            loop {
                devices.publish(host.clone(), identity.clone()).await;
                tokio::time::sleep(REPUBLISH_WAIT).await;
            }
        };
        tokio::select! {
            () = serving => {}
            changed = published.changed() => {
                if changed.is_err() {
                    return;
                }
            }
        }
    }
}

/// A host's jobs run on the gpui main thread, where [`Playback`] lives; a job sent once the app is gone is dropped.
struct MainThread(mpsc::UnboundedSender<PlayerJob>);

impl PlayerThread for MainThread {
    fn run(&self, job: PlayerJob) {
        let _ = self.0.unbounded_send(job);
    }
}

/// [`Playback`] and its live mode as the host reads and drives them.
struct AppPlayer<'a> {
    playback: &'a Entity<Playback>,
    live: &'a Entity<YmixLive>,
    room: &'a YmixRoom,
    cx: &'a mut App,
}

impl AppPlayer<'_> {
    fn read(&self) -> &Playback {
        self.playback.read(self.cx)
    }

    fn update(&mut self, change: impl FnOnce(&mut Playback, &mut Context<Playback>)) {
        self.playback.update(self.cx, change);
    }

    /// Applies and saves `change` to the effects, as the device's own sound menu does.
    fn set_effects(&mut self, change: impl FnOnce(&mut AudioEffects)) {
        self.update(|playback, cx| {
            let mut effects = playback.effects;
            change(&mut effects);
            playback.set_effects(effects, cx);
        });
    }
}

pub(crate) fn remote_item(item: &QueueItem) -> RemoteItem {
    let thumbnail_url = item.display_thumbnail_url().map(|url| url.to_string());
    let title = Some(item.title.clone()).filter(|title| !title.is_empty());
    match &item.source {
        Source::YouTube(video_id) => RemoteItem::YouTube(RemoteYouTubeItem {
            video_id: video_id.clone(),
            title,
            artist: item.artist.clone(),
            thumbnail_url,
            duration: item.duration_label.clone(),
            duration_ms: item.duration_ms,
            live: item.live,
            channel_url: None,
        }),
        Source::Local(path) => RemoteItem::Local(RemoteLocalItem {
            uri: ym_store::file_uri(&path.to_string_lossy()),
            title,
            artist: item.artist.clone(),
            thumbnail_url,
            duration_ms: item.duration_ms,
            video_id: item.youtube_vid.clone(),
        }),
    }
}

/// The JVM `PlayableItem.YtMedia` a controller sent.
fn queue_item(item: RemoteYouTubeItem) -> QueueItem {
    QueueItem {
        title: item.title.unwrap_or_else(|| item.video_id.clone()),
        source: Source::YouTube(item.video_id),
        artist: item.artist,
        duration_label: item.duration.or_else(|| item.duration_ms.map(crate::mini_player::clock)),
        duration_ms: item.duration_ms,
        thumbs: item.thumbnail_url.map(|url| vec![YtThumb { url, w: None, h: None }]).unwrap_or_default(),
        media_id: None,
        history_code: None,
        youtube_vid: None,
        loudness_gain_db: None,
        live: item.live,
    }
}

fn player_error(failure: &PlaybackFailure) -> RemotePlayerError {
    RemotePlayerError {
        code: failure.code.clone(),
        user_message: failure.user_message.clone(),
        can_retry: failure.retry,
    }
}

fn gain(db: f32) -> f32 {
    db.clamp(GAIN_RANGE.0, GAIN_RANGE.1)
}

fn remote_loop_mode(mode: LoopMode) -> RemoteLoopMode {
    match mode {
        LoopMode::None => RemoteLoopMode::None,
        LoopMode::One => RemoteLoopMode::One,
        LoopMode::All => RemoteLoopMode::All,
    }
}

fn loop_mode(mode: RemoteLoopMode) -> LoopMode {
    match mode {
        RemoteLoopMode::None => LoopMode::None,
        RemoteLoopMode::One => LoopMode::One,
        RemoteLoopMode::All => LoopMode::All,
    }
}

impl HostPlayer for AppPlayer<'_> {
    fn item_count(&self) -> usize {
        self.read().queue.len()
    }

    fn entry_ids(&self) -> Vec<i64> {
        self.read().entry_ids.clone()
    }

    fn item(&self, index: usize) -> RemoteItem {
        remote_item(&self.read().queue[index])
    }

    fn current_index(&self) -> Option<usize> {
        let playback = self.read();
        (!playback.queue.is_empty()).then_some(playback.index)
    }

    fn queue_id(&self) -> Option<String> {
        Some(self.read().queue_id.clone()).filter(|queue_id| !queue_id.is_empty())
    }

    fn loop_mode(&self) -> RemoteLoopMode {
        remote_loop_mode(self.read().nav.loop_mode)
    }

    fn shuffle(&self) -> bool {
        self.read().nav.shuffle
    }

    fn more(&self) -> Option<HostMore> {
        self.read().more.as_ref().map(|more| HostMore {
            total_count: more.total_count,
            has_more: more.has_more,
            loading: more.loading,
            failed: more.error.is_some(),
            error_code: more.error.clone(),
        })
    }

    fn origin(&self) -> QueueOrigin {
        self.read().origin
    }

    fn queue_locked(&self) -> bool {
        self.read().queue_locked
    }

    fn order_locked(&self) -> bool {
        self.read().nav.order_lock.is_some()
    }

    fn rate_locked(&self) -> bool {
        self.read().rate_locked
    }

    fn status(&self) -> HostStatus {
        let playback = self.read();
        let state = match &playback.state {
            PlaybackState::Uninitialized { is_initializing } => {
                HostState::Uninitialized { is_initializing: *is_initializing }
            }
            PlaybackState::Error(_) => HostState::Error,
            PlaybackState::Idle => HostState::Idle,
            PlaybackState::Prepared { buffering, ended, .. } => {
                HostState::Prepared { buffering: *buffering, ended: *ended }
            }
        };
        let error = match &playback.state {
            PlaybackState::Error(failure) => Some(player_error(failure)),
            _ => None,
        };
        HostStatus { state, play_when_ready: playback.play_when_ready(), live: playback.live, error }
    }

    fn progress(&self) -> HostProgress {
        let playback = self.read();
        HostProgress {
            position_ms: playback.position_ms,
            duration_ms: playback.duration_ms,
            seekable: playback.seekable,
            is_live: playback.live,
        }
    }

    fn volume(&self) -> f32 {
        self.read().volume
    }

    fn speed(&self) -> f32 {
        self.read().effects.speed
    }

    fn pitch(&self) -> f32 {
        self.read().effects.pitch
    }

    fn tone(&self) -> RemoteTone {
        let tone = self.read().effects.tone;
        RemoteTone {
            eq_db: tone.eq_db,
            bass_db: tone.bass_db,
            virtualizer: tone.virtualizer,
            preamp_db: tone.preamp_db,
            in_app: true,
        }
    }

    fn sleep_timer_ms(&self) -> Option<i64> {
        self.read().sleep_remaining().map(|left| i64::try_from(left.as_millis()).unwrap_or(i64::MAX))
    }

    fn sleep_after_current(&self) -> bool {
        self.read().sleep_after_current
    }

    fn video_quality(&self) -> RemoteVideoQuality {
        let quality = self.read().video_quality();
        RemoteVideoQuality {
            options: quality
                .options
                .into_iter()
                .map(|(quality, label)| RemoteQualityOption { quality, label })
                .collect(),
            actual_quality: quality.actual,
            preferred_quality: quality.preferred,
        }
    }

    fn live(&mut self) -> Option<&mut dyn RemoteLiveHost> {
        Some(self)
    }

    fn play(&mut self) {
        self.update(|playback, cx| playback.play(cx));
    }

    fn pause(&mut self) {
        self.update(|playback, cx| playback.pause(cx));
    }

    fn stop(&mut self) {
        self.update(|playback, cx| playback.stop(cx));
    }

    fn seek_to(&mut self, position_ms: i64) {
        self.update(|playback, cx| playback.seek(position_ms, cx));
    }

    fn skip_next(&mut self) {
        self.update(|playback, cx| playback.next(cx));
    }

    fn skip_prev(&mut self) {
        self.update(|playback, cx| playback.previous(cx));
    }

    fn play_at(&mut self, index: usize) {
        self.update(|playback, cx| playback.jump_to(index, cx));
    }

    fn set_loop_mode(&mut self, mode: RemoteLoopMode) {
        self.update(|playback, cx| playback.set_loop_mode(loop_mode(mode), cx));
    }

    fn set_shuffle(&mut self, enabled: bool) {
        self.update(|playback, cx| playback.set_shuffle(enabled, cx));
    }

    fn add(&mut self, items: Vec<RemoteYouTubeItem>, at: Option<usize>) {
        let items = items.into_iter().map(queue_item).collect();
        self.update(|playback, cx| playback.add(items, at, false, cx));
    }

    fn add_to_play_next(&mut self, items: Vec<RemoteYouTubeItem>) {
        let items = items.into_iter().map(queue_item).collect();
        self.update(|playback, cx| playback.add_next(items, cx));
    }

    fn move_to_play_next(&mut self, index: usize) {
        self.update(|playback, cx| playback.move_next(index, cx));
    }

    fn move_item(&mut self, from: usize, to: usize) {
        self.update(|playback, cx| playback.move_item(from, to, cx));
    }

    fn remove_at(&mut self, index: usize) {
        self.update(|playback, cx| playback.remove_at(index, cx));
    }

    fn set_queue(&mut self, request: HostQueueRequest) {
        let items: Vec<QueueItem> = request.items.into_iter().map(queue_item).collect();
        let source =
            request.source_token.and_then(|token| NextQueueSource::resume(&token, &items, queue_source_log(self.cx)));
        let HostQueueRequest { play_index, start_position_ms, play_when_ready, queue_id, origin, .. } = request;
        self.update(|playback, cx| {
            playback.set_queue(items, play_index, start_position_ms, queue_id, play_when_ready, source, origin, cx)
        });
    }

    fn set_queue_around(&mut self, request: HostQueueRequest) {
        let items: Vec<QueueItem> = request.items.into_iter().map(queue_item).collect();
        let source =
            request.source_token.and_then(|token| NextQueueSource::resume(&token, &items, queue_source_log(self.cx)));
        let HostQueueRequest { play_index, origin, .. } = request;
        self.update(|playback, cx| playback.set_queue_around(items, play_index, source, origin, cx));
    }

    fn clear_queue(&mut self) {
        self.update(|playback, cx| playback.clear_queue(cx));
    }

    fn load_more(&mut self) {
        self.update(|playback, cx| playback.load_more(cx));
    }

    fn set_volume(&mut self, volume: f32) {
        self.update(|playback, cx| playback.set_volume(volume, cx));
    }

    fn set_speed(&mut self, speed: f32) {
        self.set_effects(|effects| effects.speed = speed);
    }

    fn set_pitch(&mut self, pitch: f32) {
        self.set_effects(|effects| effects.pitch = pitch.clamp(PITCH_RANGE.0, PITCH_RANGE.1));
    }

    fn set_eq_bands(&mut self, bands: [f32; RemoteTone::EQ_BANDS]) {
        self.set_effects(|effects| effects.tone.eq_db = bands.map(gain));
    }

    fn set_bass_boost(&mut self, db: f32) {
        self.set_effects(|effects| effects.tone.bass_db = gain(db));
    }

    fn set_virtualizer(&mut self, width: f32) {
        self.set_effects(|effects| effects.tone.virtualizer = width.clamp(VIRTUALIZER_RANGE.0, VIRTUALIZER_RANGE.1));
    }

    fn set_preamp(&mut self, db: f32) {
        self.set_effects(|effects| effects.tone.preamp_db = gain(db));
    }

    fn set_sleep_timer(&mut self, duration_ms: Option<i64>) {
        let duration = duration_ms.map(|duration| Duration::from_millis(u64::try_from(duration).unwrap_or(0)));
        self.update(|playback, cx| playback.set_sleep_timer(duration, cx));
    }

    fn set_sleep_after_current(&mut self, enabled: bool) {
        self.update(|playback, cx| playback.set_sleep_after_current(enabled, cx));
    }

    fn select_video_quality(&mut self, quality: &str) {
        let quality = quality.to_owned();
        self.update(|playback, cx| playback.set_quality(quality, cx));
    }

    fn play_taken(&mut self) {
        let Some(shell) = self.cx.try_global::<ShellHandle>().map(|handle| handle.0.clone()) else { return };
        shell.update(self.cx, |shell, cx| shell.show_now_playing(cx)).ok();
    }
}

/// The JVM `StationLiveHost`: the station this device's live mode follows, steered.
impl RemoteLiveHost for AppPlayer<'_> {
    fn state(&self) -> Option<RemoteLiveState> {
        let live = self.live.read(self.cx);
        let room = self.room.state();
        let station = room.room_id.clone().filter(|room_id| live.following() && YmixStation::is_station_id(room_id))?;
        Some(RemoteLiveState {
            out_of_sync: live.out_of_sync(),
            play: live.live_play().map(|play| RemoteLivePlay {
                video_id: play.video_id.clone(),
                seq: play.seq,
                starts_at: play.starts_at,
                duration_ms: play.duration_ms,
                skip_start_ms: play.skip_start_ms,
                skip_end_ms: play.skip_end_ms,
            }),
            failure: live
                .failed()
                .filter(|failed| failed.room_id == station)
                .map(|failed| RemoteLiveFailure { seq: failed.seq, error: player_error(&failed.failure) }),
            room: station,
        })
    }

    fn join(&mut self, room: &str) -> bool {
        if !YmixStation::is_station_id(room) {
            return false;
        }
        self.live.update(self.cx, |live, cx| live.join(room, cx));
        true
    }

    fn sync(&mut self) {
        self.live.update(self.cx, |live, cx| live.sync_with_everyone(cx));
    }

    fn pick(&mut self, room: &str, track: RemoteLiveTrack) -> bool {
        if !YmixStation::is_station_id(room) {
            return false;
        }
        let track = YmixTrack {
            video_id: track.video_id,
            title: track.title,
            channel: track.channel,
            duration_ms: track.duration_ms,
        };
        self.live.update(self.cx, |live, cx| live.pick(room, &track, cx));
        true
    }

    fn seek_to(&mut self, position_ms: i64) -> bool {
        self.live.update(self.cx, |live, cx| live.seek_to(position_ms, cx))
    }

    fn skip_next(&mut self) -> bool {
        self.live.update(self.cx, |live, cx| live.skip_next(cx))
    }

    fn skip_prev(&mut self) -> bool {
        self.live.update(self.cx, |live, cx| live.skip_prev(cx))
    }

    fn play_at(&mut self, index: usize) -> bool {
        self.live.update(self.cx, |live, cx| live.play_at(index, cx))
    }
}
