use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::sync::{broadcast, oneshot, watch};

use crate::controller_session::ControllerSession;
use crate::host::MAX_COMMAND_ENTRIES;
use crate::identity::{RemoteDeviceIdentity, monotonic_ms};
use crate::live::{RemoteLiveState, RemoteLiveTrack, RemotePlayerError};
use crate::protocol::{
    QueueOrigin, RemoteCapability, RemoteCommand, RemoteDeviceVolume, RemoteEntries, RemoteItem, RemoteLoopMode,
    RemoteRefusalReason, RemoteTone, RemoteVideoQuality, WirePlayback, WireQueueMeta, WireSleep, add_place,
    command_entry_json, float_json, status_name,
};

const PROGRESS_TICK: Duration = Duration::from_millis(500);
const SLEEP_TICK_MS: i64 = 1_000;
const REFUSALS_BUFFER: usize = 16;

/// A command the device did not carry out (`reason` is a [`RemoteRefusalReason`]), or one that was never sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteRefusal {
    pub command: String,
    pub reason: String,
}

/// The device's player state (the JVM `PlaybackState`).
#[derive(Debug, Clone, PartialEq)]
pub enum RemotePlaybackState {
    Uninitialized { is_initializing: bool },
    Idle,
    Prepared { play_when_ready: bool, buffering: bool, ended: bool },
    Error(RemotePlayerError),
}

/// The JVM `PlaybackStatus`.
#[derive(Debug, Clone, PartialEq)]
pub struct RemotePlaybackStatus {
    pub state: RemotePlaybackState,
    pub live: bool,
    pub play_when_ready: bool,
}

/// The JVM `Progress`; `duration_ms` is `None` while unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteProgress {
    pub position_ms: i64,
    pub duration_ms: Option<i64>,
    pub buffered_position_ms: i64,
    pub seekable: bool,
    pub is_live: bool,
}

/// The source side of the device's queue (the JVM `QueueMore`). `failed` when its last page failed there,
/// `error_code` the device's own code for it when it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteQueueMore {
    pub total_count: Option<i32>,
    pub has_more: bool,
    pub loading: bool,
    pub failed: bool,
    pub error_code: Option<String>,
}

/// The device's queue (the JVM `QueueState`). An entry only the device can play is a [`RemoteItem::Local`] for which
/// [`RemoteItem::is_remote_only`] holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RemoteQueue {
    pub items: Vec<RemoteItem>,
    pub current_index: Option<usize>,
    pub loop_mode: RemoteLoopMode,
    pub shuffle: bool,
    pub queue_id: Option<String>,
    pub more: Option<RemoteQueueMore>,
    pub origin: QueueOrigin,
    pub entry_ids: Vec<i64>,
}

impl RemoteQueue {
    pub fn current_item(&self) -> Option<&RemoteItem> {
        self.current_index.and_then(|index| self.items.get(index))
    }
}

/// The device's volume, speed, pitch and tone (the JVM `PlaybackConfig`'s).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RemoteConfig {
    pub volume: f32,
    /// Its own system volume, apart from `volume` (the JVM `RemotePlayer.deviceVolume`); `None` while it lists no
    /// [`RemoteCapability::DEVICE_VOLUME`].
    pub device_volume: Option<RemoteDeviceVolume>,
    pub speed: f32,
    pub pitch: f32,
    pub tone: RemoteTone,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self { volume: 1.0, device_volume: None, speed: 1.0, pitch: 1.0, tone: RemoteTone::default() }
    }
}

#[derive(Clone, Default)]
struct View {
    session: Option<Arc<ControllerSession>>,
    entries: RemoteEntries,
    meta: WireQueueMeta,
    playback: WirePlayback,
    clock_offset_ms: i64,
    tone: RemoteTone,
    sleep: Option<WireSleep>,
}

struct Inner {
    /// Written by the one running session, read by the mutators on any thread.
    view: Mutex<View>,
    views: watch::Sender<u64>,
    device: watch::Sender<Option<RemoteDeviceIdentity>>,
    capabilities: watch::Sender<HashSet<String>>,
    refusals: broadcast::Sender<RemoteRefusal>,
    status: watch::Sender<RemotePlaybackStatus>,
    progress: watch::Sender<RemoteProgress>,
    queue: watch::Sender<RemoteQueue>,
    config: watch::Sender<RemoteConfig>,
    rate_locked: watch::Sender<bool>,
    order_lock: watch::Sender<Option<RemoteLoopMode>>,
    queue_locked: watch::Sender<bool>,
    live: watch::Sender<Option<RemoteLiveState>>,
    video_quality: watch::Sender<RemoteVideoQuality>,
    sleep_timer_ms: watch::Sender<Option<i64>>,
    sleep_after_current: watch::Sender<bool>,
}

/// A player whose playback is another device's (the JVM `RemotePlayer`): [`Self::status`], [`Self::progress`] and
/// [`Self::queue`] are that device's state as its host reports it, and the mutators send it commands. Nothing plays
/// here. Made and connected by [`crate::RemoteDevices`]; while no device is connected it keeps the last state it was
/// told, the play-head standing still, and every command is refused [`RemoteRefusalReason::NOT_CONNECTED`].
///
/// A command's effect shows when the device reports it, not before. Queue positions are translated to the device's
/// entry ids as this player sees the queue when called, so a command made against a view the device has since
/// changed still names the entry meant.
///
/// [`Self::progress`] is extrapolated from the device's last play-head facts, about twice a second while it has a
/// receiver and the device plays.
///
/// [`Self::video_quality`] is the device's, and [`Self::select_video_quality`] asks it for another, where it lists
/// that capability. [`Self::live`] is the station the device follows; [`Self::live_join`], [`Self::live_sync`] and
/// [`Self::live_pick`] steer it, where it lists [`RemoteCapability::LIVE`]. Seeks, skips and jumps are the same
/// commands as ever: the device takes them out of sync. [`Self::queue_locked`], [`Self::order_lock`] and
/// [`Self::rate_locked`] mirror the device's own locks.
///
/// Where the device lists [`RemoteCapability::SOUND`], [`Self::config`] carries its pitch and tone, the tone's
/// `in_app` its own setting that nothing here changes; [`Self::set_pitch`], [`Self::set_eq_bands`],
/// [`Self::set_eq_band`], [`Self::set_bass_boost`], [`Self::set_virtualizer`] and [`Self::set_preamp`] set them there.
/// The device runs the sleep timer: [`Self::sleep_timer_ms`] counts down from what it last reported, each second
/// while it has a receiver, and [`Self::set_sleep_timer`] and [`Self::set_sleep_after_current`] arm and disarm it
/// there.
#[derive(Clone)]
pub struct RemotePlayer {
    inner: Arc<Inner>,
}

impl RemotePlayer {
    /// Ticks its progress on `runtime`.
    pub(crate) fn new(runtime: &tokio::runtime::Handle) -> Self {
        let inner = Arc::new(Inner {
            view: Mutex::new(View::default()),
            views: watch::channel(0).0,
            device: watch::channel(None).0,
            capabilities: watch::channel(HashSet::new()).0,
            refusals: broadcast::channel(REFUSALS_BUFFER).0,
            status: watch::channel(RemotePlaybackStatus {
                state: RemotePlaybackState::Idle,
                live: false,
                play_when_ready: false,
            })
            .0,
            progress: watch::channel(RemoteProgress {
                position_ms: 0,
                duration_ms: None,
                buffered_position_ms: 0,
                seekable: false,
                is_live: false,
            })
            .0,
            queue: watch::channel(RemoteQueue::default()).0,
            config: watch::channel(RemoteConfig::default()).0,
            rate_locked: watch::channel(false).0,
            order_lock: watch::channel(None).0,
            queue_locked: watch::channel(false).0,
            live: watch::channel(None).0,
            video_quality: watch::channel(RemoteVideoQuality::default_state()).0,
            sleep_timer_ms: watch::channel(None).0,
            sleep_after_current: watch::channel(false).0,
        });
        runtime.spawn(tick_progress(Arc::downgrade(&inner)));
        runtime.spawn(tick_sleep(Arc::downgrade(&inner)));
        Self { inner }
    }

    /// The connected device as it names itself; `None` before the first connection.
    pub fn device(&self) -> watch::Receiver<Option<RemoteDeviceIdentity>> {
        self.inner.device.subscribe()
    }

    /// What the connected device said it can do ([`RemoteCapability`]); what it lacks is not asked of it.
    pub fn capabilities(&self) -> watch::Receiver<HashSet<String>> {
        self.inner.capabilities.subscribe()
    }

    /// Commands that did not happen, for the UI to say why.
    pub fn refusals(&self) -> broadcast::Receiver<RemoteRefusal> {
        self.inner.refusals.subscribe()
    }

    pub fn status(&self) -> watch::Receiver<RemotePlaybackStatus> {
        self.inner.status.subscribe()
    }

    pub fn progress(&self) -> watch::Receiver<RemoteProgress> {
        self.inner.progress.subscribe()
    }

    pub fn queue(&self) -> watch::Receiver<RemoteQueue> {
        self.inner.queue.subscribe()
    }

    pub fn config(&self) -> watch::Receiver<RemoteConfig> {
        self.inner.config.subscribe()
    }

    pub fn rate_locked(&self) -> watch::Receiver<bool> {
        self.inner.rate_locked.subscribe()
    }

    pub fn order_lock(&self) -> watch::Receiver<Option<RemoteLoopMode>> {
        self.inner.order_lock.subscribe()
    }

    pub fn queue_locked(&self) -> watch::Receiver<bool> {
        self.inner.queue_locked.subscribe()
    }

    /// The live station the device follows, as it reports it; `None` while it follows none or reports none.
    pub fn live(&self) -> watch::Receiver<Option<RemoteLiveState>> {
        self.inner.live.subscribe()
    }

    pub fn video_quality(&self) -> watch::Receiver<RemoteVideoQuality> {
        self.inner.video_quality.subscribe()
    }

    /// The device's sleep timer's time left; `None` while it is not armed.
    pub fn sleep_timer_ms(&self) -> watch::Receiver<Option<i64>> {
        self.inner.sleep_timer_ms.subscribe()
    }

    pub fn sleep_after_current(&self) -> watch::Receiver<bool> {
        self.inner.sleep_after_current.subscribe()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn on_state(
        &self,
        session: Arc<ControllerSession>,
        device: RemoteDeviceIdentity,
        entries: RemoteEntries,
        meta: WireQueueMeta,
        playback: WirePlayback,
        clock_offset_ms: i64,
        capabilities: HashSet<String>,
        tone: RemoteTone,
        sleep: Option<WireSleep>,
    ) {
        self.inner.capabilities.send_replace(capabilities);
        self.inner.device.send_replace(Some(device));
        let view = View { session: Some(session), entries, meta, playback, clock_offset_ms, tone, sleep };
        self.show(view, true, true);
    }

    pub(crate) fn on_queue(&self, entries: RemoteEntries, meta: WireQueueMeta) {
        let view = View { entries, meta, ..self.view() };
        self.show(view, true, false);
    }

    pub(crate) fn on_playback(&self, playback: WirePlayback) {
        let view = View { playback, ..self.view() };
        self.show(view, false, true);
    }

    pub(crate) fn on_quality(&self, quality: RemoteVideoQuality) {
        self.inner.video_quality.send_replace(quality);
    }

    pub(crate) fn on_live(&self, live: Option<RemoteLiveState>) {
        self.inner.live.send_replace(live);
    }

    pub(crate) fn on_tone(&self, tone: RemoteTone) {
        let view = View { tone, ..self.view() };
        self.show(view, false, true);
    }

    pub(crate) fn on_sleep(&self, sleep: Option<WireSleep>) {
        let view = View { sleep, ..self.view() };
        self.show(view, false, false);
    }

    pub(crate) fn on_clock(&self, clock_offset_ms: i64) {
        let view = self.view();
        if clock_offset_ms != view.clock_offset_ms {
            self.show(View { clock_offset_ms, ..view }, false, false);
        }
    }

    pub(crate) fn on_refused(&self, command: &str, reason: &str) {
        let _ = self.inner.refusals.send(RemoteRefusal { command: command.to_owned(), reason: reason.to_owned() });
    }

    /// `session` ended: the last state stays on show, the play-head stands still.
    pub(crate) fn on_disconnected(&self, session: &Arc<ControllerSession>) {
        let current = self.view();
        if !current.session.as_ref().is_some_and(|shown| Arc::ptr_eq(shown, session)) {
            return;
        }
        let status = if current.playback.advancing() {
            status_name::BUFFERING.to_owned()
        } else {
            current.playback.status.clone()
        };
        let stood_still =
            WirePlayback { position_ms: position_now(&current), at_ms: 0, status, ..current.playback.clone() };
        let sleep_still = current.sleep.map(|sleep| WireSleep { remaining_ms: sleep_now(&current), at_ms: 0, ..sleep });
        let view = View { session: None, playback: stood_still, clock_offset_ms: 0, sleep: sleep_still, ..current };
        self.show(view, false, true);
    }

    /// Tells the device to stop and to empty its queue, and waits up to `timeout` for its answers; nothing when none
    /// is connected. A locked queue stays, stopped.
    pub(crate) async fn stop_and_clear(&self, timeout: Duration) {
        let Some(session) = self.view().session else { return };
        let answers: Vec<_> = [RemoteCommand::STOP, RemoteCommand::CLEAR]
            .into_iter()
            .map(|command| {
                let (answer, answered) = oneshot::channel();
                session.command(command, Map::new(), Some(answer));
                answered
            })
            .collect();
        let _ = tokio::time::timeout(timeout, futures::future::join_all(answers)).await;
    }

    /// Back to nothing known: the mode was left.
    pub(crate) fn clear(&self) {
        self.inner.capabilities.send_replace(HashSet::new());
        self.inner.device.send_replace(None);
        self.inner.video_quality.send_replace(RemoteVideoQuality::default_state());
        self.inner.live.send_replace(None);
        self.show(View::default(), true, true);
    }

    fn view(&self) -> View {
        self.inner.view.lock().unwrap().clone()
    }

    fn show(&self, next: View, queue_changed: bool, playback_changed: bool) {
        let inner = &self.inner;
        let mut view = inner.view.lock().unwrap();
        *view = next;
        let next = &*view;
        if queue_changed {
            let meta = &next.meta;
            let current_index = meta.current.and_then(|current| next.entries.ids.iter().position(|id| *id == current));
            inner.queue.send_replace(RemoteQueue {
                items: next.entries.items.clone(),
                current_index,
                loop_mode: meta.loop_mode,
                shuffle: meta.shuffle,
                queue_id: meta.queue_id.clone(),
                more: meta.more.as_ref().map(|more| RemoteQueueMore {
                    total_count: more.total,
                    has_more: more.has_more,
                    loading: more.loading,
                    failed: more.failed,
                    error_code: more.error_code.clone(),
                }),
                origin: meta.origin,
                entry_ids: next.entries.ids.clone(),
            });
            inner.queue_locked.send_replace(meta.queue_locked);
            inner.order_lock.send_replace(meta.order_locked.then_some(RemoteLoopMode::None));
            inner.rate_locked.send_replace(meta.rate_locked);
        }
        if playback_changed {
            let playback = &next.playback;
            let state = match playback.status.as_str() {
                status_name::LOADING => RemotePlaybackState::Uninitialized { is_initializing: true },
                status_name::BUFFERING => {
                    RemotePlaybackState::Prepared { play_when_ready: playback.playing, buffering: true, ended: false }
                }
                status_name::READY => {
                    RemotePlaybackState::Prepared { play_when_ready: playback.playing, buffering: false, ended: false }
                }
                status_name::ENDED => {
                    RemotePlaybackState::Prepared { play_when_ready: playback.playing, buffering: false, ended: true }
                }
                status_name::ERROR => RemotePlaybackState::Error(RemotePlayerError {
                    code: playback.error.as_ref().map(|error| error.code.clone()).unwrap_or_default(),
                    user_message: playback.error.as_ref().and_then(|error| error.user_message.clone()),
                    can_retry: playback.error.as_ref().is_some_and(|error| error.can_retry),
                }),
                _ => RemotePlaybackState::Idle,
            };
            inner.status.send_replace(RemotePlaybackStatus {
                state,
                live: playback.live,
                play_when_ready: playback.playing,
            });
            inner.config.send_replace(RemoteConfig {
                volume: playback.volume,
                device_volume: playback.device_volume,
                speed: playback.speed,
                pitch: playback.pitch,
                tone: next.tone,
            });
        }
        drop(view);
        inner.views.send_modify(|generation| *generation += 1);
    }

    fn send(&self, command: &'static str, arguments: Map<String, Value>) {
        match self.view().session {
            Some(session) => session.command(command, arguments, None),
            None => self.refuse(command, RemoteRefusalReason::NOT_CONNECTED),
        }
    }

    fn refuse(&self, command: &str, reason: &str) {
        self.on_refused(command, reason);
    }

    fn has(&self, capability: &str) -> bool {
        self.inner.capabilities.borrow().contains(capability)
    }

    /// `items` as the device can play them; `None`, refused, when one exists only on this device.
    fn sendable(&self, command: &str, items: &[RemoteItem]) -> Option<Vec<Value>> {
        let mut entries = Vec::with_capacity(items.len());
        for item in items {
            match command_entry_json(item) {
                Some(entry) => entries.push(entry),
                None => {
                    self.refuse(command, RemoteRefusalReason::LOCAL_ITEM);
                    return None;
                }
            }
        }
        Some(entries)
    }

    /// `entries` as `add` commands of at most [`MAX_COMMAND_ENTRIES`] each, landing in their order: to the end in
    /// order, to one place (`to_end` false) the last command first, as each lands in front of the one before.
    fn send_add(&self, entries: &[Value], to_end: bool, place: Map<String, Value>) {
        let mut chunks: Vec<&[Value]> = entries.chunks(MAX_COMMAND_ENTRIES).collect();
        if !to_end {
            chunks.reverse();
        }
        for chunk in chunks {
            let mut arguments = place.clone();
            arguments.insert("entries".into(), Value::Array(chunk.to_vec()));
            self.send(RemoteCommand::ADD, arguments);
        }
    }

    /// The device plays `items` from `play_index`, `start_position_ms` into it; `source_token` is the resume token of
    /// the queue's source, which the device grows the queue from.
    #[allow(clippy::too_many_arguments)]
    pub fn set_queue(
        &self,
        items: &[RemoteItem],
        play_index: usize,
        start_position_ms: i64,
        play_when_ready: bool,
        queue_id: Option<&str>,
        source_token: Option<&str>,
        origin: QueueOrigin,
    ) {
        self.send_queue(items, play_index, start_position_ms, play_when_ready, queue_id, source_token, origin, None);
    }

    /// The JVM `RemotePlayer.setQueueAround`: [`Self::set_queue`] from `current_index`, the device playing on its
    /// current entry when it is still the one this controller saw playing.
    pub fn set_queue_around(
        &self,
        items: &[RemoteItem],
        current_index: usize,
        source_token: Option<&str>,
        origin: QueueOrigin,
    ) {
        let keep = self.view().meta.current;
        self.send_queue(items, current_index, 0, true, None, source_token, origin, keep);
    }

    #[allow(clippy::too_many_arguments)]
    fn send_queue(
        &self,
        items: &[RemoteItem],
        play_index: usize,
        start_position_ms: i64,
        play_when_ready: bool,
        queue_id: Option<&str>,
        source_token: Option<&str>,
        origin: QueueOrigin,
        keep: Option<i64>,
    ) {
        if items.is_empty() {
            return self.clear_queue();
        }
        let Some(mut entries) = self.sendable(RemoteCommand::SET_QUEUE, items) else { return };
        let start = play_index.min(items.len() - 1);
        let from = window_start(entries.len(), start);
        let sent: Vec<Value> = entries.drain(from..entries.len().min(from + MAX_COMMAND_ENTRIES)).collect();
        let mut arguments = Map::new();
        arguments.insert("entries".into(), Value::Array(sent));
        arguments.insert("start".into(), Value::from(start - from));
        arguments.insert("pos".into(), Value::from(start_position_ms.max(0)));
        arguments.insert("play".into(), Value::from(play_when_ready));
        if let Some(queue_id) = queue_id {
            arguments.insert("queueId".into(), Value::from(queue_id));
        }
        if let Some(token) = source_token {
            arguments.insert("source".into(), Value::from(token));
        }
        arguments.insert("origin".into(), Value::from(origin.wire()));
        if let Some(keep) = keep {
            arguments.insert("keep".into(), Value::from(keep));
        }
        self.send(RemoteCommand::SET_QUEUE, arguments);
    }

    /// Offers this device's queue (`items`, playing `current_index`), at `position_ms` into its current item, to the
    /// device: it takes and plays the queue only while it plays nothing of its own, and answers
    /// [`RemoteRefusalReason::BUSY`] otherwise. Entries that exist only on this device are left out, and nothing is
    /// offered when the current one is among them.
    pub fn offer(
        &self,
        items: &[RemoteItem],
        current_index: Option<usize>,
        position_ms: i64,
        source_token: Option<&str>,
        origin: QueueOrigin,
    ) {
        if !self.has(RemoteCapability::OFFER) {
            return;
        }
        let Some(current_index) = current_index.filter(|index| *index < items.len()) else { return };
        let Some(current) = command_entry_json(&items[current_index]) else { return };
        let mut entries = Vec::with_capacity(items.len());
        let mut start = 0;
        let mut current = Some(current);
        for (index, item) in items.iter().enumerate() {
            if index == current_index {
                start = entries.len();
                entries.extend(current.take());
            } else if let Some(entry) = command_entry_json(item) {
                entries.push(entry);
            }
        }
        let from = window_start(entries.len(), start);
        let sent: Vec<Value> = entries.drain(from..entries.len().min(from + MAX_COMMAND_ENTRIES)).collect();
        let mut arguments = Map::new();
        arguments.insert("entries".into(), Value::Array(sent));
        arguments.insert("start".into(), Value::from(start - from));
        arguments.insert("pos".into(), Value::from(position_ms.max(0)));
        arguments.insert("play".into(), Value::from(true));
        if let Some(token) = source_token {
            arguments.insert("source".into(), Value::from(token));
        }
        arguments.insert("origin".into(), Value::from(origin.wire()));
        self.send(RemoteCommand::OFFER, arguments);
    }

    /// The device follows station `room` from its live position. With `if_idle` only while it plays nothing of its
    /// own ([`RemoteRefusalReason::BUSY`] otherwise), as [`Self::offer`].
    pub fn live_join(&self, room: &str, if_idle: bool) {
        if !self.has(RemoteCapability::LIVE) {
            return;
        }
        let mut arguments = Map::new();
        arguments.insert("room".into(), Value::from(room));
        if if_idle {
            arguments.insert("ifIdle".into(), Value::from(true));
        }
        self.send(RemoteCommand::LIVE_JOIN, arguments);
    }

    /// The device goes back to the live song of the station it follows.
    pub fn live_sync(&self) {
        if self.has(RemoteCapability::LIVE) {
            self.send(RemoteCommand::LIVE_SYNC, Map::new());
        }
    }

    /// `track` of station `room` plays on the device from its start, out of sync.
    pub fn live_pick(&self, room: &str, track: &RemoteLiveTrack) {
        if !self.has(RemoteCapability::LIVE) {
            return;
        }
        let mut arguments = Map::new();
        arguments.insert("room".into(), Value::from(room));
        arguments.insert(
            "video".into(),
            json!({
                "videoId": track.video_id,
                "title": track.title,
                "channel": track.channel,
                "durationMs": track.duration_ms,
            }),
        );
        self.send(RemoteCommand::LIVE_PICK, arguments);
    }

    pub fn load_more(&self) {
        self.send(RemoteCommand::LOAD_MORE, Map::new());
    }

    /// `items` at `at`, the end when `None`.
    pub fn add(&self, items: &[RemoteItem], at: Option<usize>) {
        if items.is_empty() {
            return;
        }
        let Some(entries) = self.sendable(RemoteCommand::ADD, items) else { return };
        let ids = self.view().entries.ids;
        let (name, after) = match at {
            None => (add_place::END, None),
            Some(at) if at >= ids.len() => (add_place::END, None),
            Some(0) => (add_place::HEAD, None),
            Some(at) => (add_place::AFTER, Some(ids[at - 1])),
        };
        let mut place = Map::new();
        place.insert("place".into(), Value::from(name));
        if let Some(after) = after {
            place.insert("entry".into(), Value::from(after));
        }
        self.send_add(&entries, name == add_place::END, place);
    }

    pub fn add_to_play_next(&self, items: &[RemoteItem]) {
        if items.is_empty() {
            return;
        }
        let Some(entries) = self.sendable(RemoteCommand::ADD, items) else { return };
        let mut place = Map::new();
        place.insert("place".into(), Value::from(add_place::NEXT));
        self.send_add(&entries, false, place);
    }

    pub fn move_to_play_next(&self, index: usize) {
        let Some(id) = self.view().entries.ids.get(index).copied() else { return };
        let mut arguments = Map::new();
        arguments.insert("entry".into(), Value::from(id));
        arguments.insert("place".into(), Value::from(add_place::NEXT));
        self.send(RemoteCommand::MOVE, arguments);
    }

    /// The entry at `from` moves to `to`.
    pub fn move_item(&self, from: usize, to: usize) {
        let ids = self.view().entries.ids;
        if from >= ids.len() || to >= ids.len() || from == to {
            return;
        }
        let moving = ids[from];
        let rest: Vec<i64> = ids.iter().copied().filter(|id| *id != moving).collect();
        self.move_after(moving, to.checked_sub(1).and_then(|before| rest.get(before).copied()));
    }

    /// The entries `from_index..to_index` move together to `new_index` of the rest. Arguments out of the queue's
    /// range do nothing.
    pub fn move_block(&self, from_index: usize, to_index: usize, new_index: usize) {
        let ids = self.view().entries.ids;
        if from_index > to_index || to_index > ids.len() {
            return;
        }
        let block: Vec<i64> = ids[from_index..to_index].to_vec();
        let rest: Vec<i64> = ids[..from_index].iter().chain(&ids[to_index..]).copied().collect();
        if new_index > rest.len() || block.is_empty() || new_index == from_index {
            return;
        }
        let after = new_index.checked_sub(1).map(|before| rest[before]);
        if !self.has(RemoteCapability::MOVE_BLOCK) {
            let mut anchor = after;
            for id in block {
                self.move_after(id, anchor);
                anchor = Some(id);
            }
            return;
        }
        let mut arguments = Map::new();
        arguments.insert("entries".into(), json!(block));
        arguments.insert("after".into(), json!(after));
        self.send(RemoteCommand::MOVE, arguments);
    }

    fn move_after(&self, id: i64, after: Option<i64>) {
        let mut arguments = Map::new();
        arguments.insert("entry".into(), Value::from(id));
        arguments.insert("after".into(), json!(after));
        self.send(RemoteCommand::MOVE, arguments);
    }

    pub fn remove_at(&self, index: usize) {
        let Some(id) = self.view().entries.ids.get(index).copied() else { return };
        let mut arguments = Map::new();
        arguments.insert("entries".into(), json!([id]));
        self.send(RemoteCommand::REMOVE, arguments);
    }

    /// The entries `from_index..to_index` go. Arguments out of the queue's range do nothing.
    pub fn remove(&self, from_index: usize, to_index: usize) {
        let ids = self.view().entries.ids;
        if from_index > to_index || to_index > ids.len() || from_index == to_index {
            return;
        }
        let mut arguments = Map::new();
        arguments.insert("entries".into(), json!(ids[from_index..to_index]));
        self.send(RemoteCommand::REMOVE, arguments);
    }

    pub fn clear_queue(&self) {
        self.send(RemoteCommand::CLEAR, Map::new());
    }

    pub fn play_at(&self, index: usize) {
        let Some(id) = self.view().entries.ids.get(index).copied() else { return };
        let mut arguments = Map::new();
        arguments.insert("entry".into(), Value::from(id));
        self.send(RemoteCommand::JUMP, arguments);
    }

    pub fn play(&self) {
        self.send(RemoteCommand::PLAY, Map::new());
    }

    pub fn pause(&self) {
        self.send(RemoteCommand::PAUSE, Map::new());
    }

    pub fn toggle_play(&self) {
        let status = self.inner.status.borrow().clone();
        if matches!(status.state, RemotePlaybackState::Prepared { ended: true, .. }) {
            self.seek_to(0);
            self.play();
        } else if status.play_when_ready {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn stop(&self) {
        self.send(RemoteCommand::STOP, Map::new());
    }

    pub fn seek_to(&self, position_ms: i64) {
        let mut arguments = Map::new();
        arguments.insert("pos".into(), Value::from(position_ms.max(0)));
        self.send(RemoteCommand::SEEK, arguments);
    }

    pub fn skip_next(&self) {
        self.send(RemoteCommand::NEXT, Map::new());
    }

    pub fn skip_prev(&self) {
        self.send(RemoteCommand::PREVIOUS, Map::new());
    }

    pub fn fast_forward(&self, ms: i64) {
        self.seek_to(position_now(&self.view()) + ms);
    }

    pub fn rewind(&self, ms: i64) {
        self.seek_to(position_now(&self.view()) - ms);
    }

    pub fn set_loop_mode(&self, mode: RemoteLoopMode) {
        let mut arguments = Map::new();
        arguments.insert("mode".into(), Value::from(mode.wire()));
        self.send(RemoteCommand::LOOP, arguments);
    }

    pub fn set_shuffle(&self, enabled: bool) {
        let mut arguments = Map::new();
        arguments.insert("on".into(), Value::from(enabled));
        self.send(RemoteCommand::SHUFFLE, arguments);
    }

    /// The device's volume, where it takes one.
    pub fn set_volume(&self, volume: f32) {
        if self.has(RemoteCapability::VOLUME) {
            let mut arguments = Map::new();
            arguments.insert("value".into(), float_json(volume.clamp(0.0, 1.0)));
            self.send(RemoteCommand::VOLUME, arguments);
        }
    }

    /// Sets the device's own system volume, where it lists [`RemoteCapability::DEVICE_VOLUME`].
    pub fn set_device_volume(&self, value: i64) {
        if self.has(RemoteCapability::DEVICE_VOLUME) {
            let mut arguments = Map::new();
            arguments.insert("value".into(), Value::from(value));
            self.send(RemoteCommand::DEVICE_VOLUME, arguments);
        }
    }

    /// The device's speed; refused while its speed is locked.
    pub fn set_speed(&self, speed: f32) {
        let mut arguments = Map::new();
        arguments.insert("value".into(), float_json(speed.clamp(0.25, 4.0)));
        self.send(RemoteCommand::SPEED, arguments);
    }

    /// The device's pitch; refused while its speed is locked.
    pub fn set_pitch(&self, pitch: f32) {
        if self.has(RemoteCapability::SOUND) {
            let mut arguments = Map::new();
            arguments.insert("value".into(), float_json(pitch.clamp(0.5, 2.0)));
            self.send(RemoteCommand::PITCH, arguments);
        }
    }

    pub fn set_eq_bands(&self, bands: &[f32]) {
        let bands = (0..RemoteTone::EQ_BANDS).map(|index| float_json(gain(bands.get(index).copied().unwrap_or(0.0))));
        self.send_tone("eq", Value::Array(bands.collect()));
    }

    /// Only `index`'s band crosses: a band set before it that the device has not reported yet is kept.
    pub fn set_eq_band(&self, index: usize, db: f32) {
        if index >= RemoteTone::EQ_BANDS {
            return;
        }
        let bands =
            (0..RemoteTone::EQ_BANDS).map(|band| if band == index { float_json(gain(db)) } else { Value::Null });
        self.send_tone("eq", Value::Array(bands.collect()));
    }

    pub fn set_bass_boost(&self, db: f32) {
        self.send_tone("bass", float_json(gain(db)));
    }

    pub fn set_virtualizer(&self, width: f32) {
        self.send_tone("virtualizer", float_json(width.clamp(0.0, 2.0)));
    }

    pub fn set_preamp(&self, db: f32) {
        self.send_tone("preamp", float_json(gain(db)));
    }

    fn send_tone(&self, field: &str, value: Value) {
        if self.has(RemoteCapability::SOUND) {
            let mut arguments = Map::new();
            arguments.insert(field.into(), value);
            self.send(RemoteCommand::TONE, arguments);
        }
    }

    /// Arms the device's timer for `duration_ms`, or disarms both of its sleeps.
    pub fn set_sleep_timer(&self, duration_ms: Option<i64>) {
        if self.has(RemoteCapability::SOUND) {
            let mut arguments = Map::new();
            arguments.insert("ms".into(), json!(duration_ms.map(|duration| duration.clamp(1, WireSleep::MAX_MS))));
            self.send(RemoteCommand::SLEEP, arguments);
        }
    }

    pub fn set_sleep_after_current(&self, enabled: bool) {
        if self.has(RemoteCapability::SOUND) {
            let mut arguments = Map::new();
            arguments.insert("on".into(), Value::from(enabled));
            self.send(RemoteCommand::SLEEP_AFTER_CURRENT, arguments);
        }
    }

    pub fn select_video_quality(&self, quality: &str) {
        if self.has(RemoteCapability::QUALITY) {
            let mut arguments = Map::new();
            arguments.insert("value".into(), Value::from(quality));
            self.send(RemoteCommand::QUALITY, arguments);
        }
    }
}

/// Where the [`MAX_COMMAND_ENTRIES`] of `len` entries a command carries begin, `start` in the middle.
fn window_start(len: usize, start: usize) -> usize {
    start.saturating_sub(MAX_COMMAND_ENTRIES / 2).min(len.saturating_sub(MAX_COMMAND_ENTRIES))
}

fn position_now(view: &View) -> i64 {
    view.playback.position_at(monotonic_ms() + view.clock_offset_ms)
}

fn gain(db: f32) -> f32 {
    db.clamp(-12.0, 12.0)
}

/// The sleep timer's time left, standing still while no device is connected.
fn sleep_now(view: &View) -> Option<i64> {
    let sleep = view.sleep?;
    if view.session.is_none() { sleep.remaining_ms } else { sleep.remaining_at(monotonic_ms() + view.clock_offset_ms) }
}

fn publish_sleep(inner: &Inner, view: &View) {
    inner.sleep_timer_ms.send_replace(sleep_now(view));
    inner.sleep_after_current.send_replace(view.sleep.is_some_and(|sleep| sleep.after_current));
}

async fn tick_sleep(inner: std::sync::Weak<Inner>) {
    let Some(mut views) = inner.upgrade().map(|inner| inner.views.subscribe()) else { return };
    loop {
        let Some(strong) = inner.upgrade() else { return };
        let view = strong.view.lock().unwrap().clone();
        publish_sleep(&strong, &view);
        let ticking = view.session.is_some() && view.sleep.is_some_and(|sleep| sleep.remaining_ms.is_some());
        drop(strong);
        if ticking {
            loop {
                let Some(left) = sleep_now(&view).filter(|left| *left > 0) else {
                    if views.changed().await.is_err() {
                        return;
                    }
                    break;
                };
                // To the next whole second left, as the device's own timer ticks.
                let wait = Some(left % SLEEP_TICK_MS).filter(|wait| *wait > 0).unwrap_or(SLEEP_TICK_MS);
                tokio::select! {
                    changed = views.changed() => {
                        if changed.is_err() {
                            return;
                        }
                        break;
                    }
                    () = tokio::time::sleep(Duration::from_millis(wait as u64)) => {
                        let Some(strong) = inner.upgrade() else { return };
                        if strong.sleep_timer_ms.receiver_count() > 0 {
                            publish_sleep(&strong, &view);
                        }
                    }
                }
            }
        } else if views.changed().await.is_err() {
            return;
        }
    }
}

fn publish_progress(inner: &Inner, view: &View) {
    let position = position_now(view);
    inner.progress.send_replace(RemoteProgress {
        position_ms: position,
        duration_ms: view.playback.duration_ms,
        buffered_position_ms: position,
        seekable: view.playback.seekable,
        is_live: view.playback.live,
    });
}

async fn tick_progress(inner: std::sync::Weak<Inner>) {
    let Some(mut views) = inner.upgrade().map(|inner| inner.views.subscribe()) else { return };
    loop {
        let Some(strong) = inner.upgrade() else { return };
        let view = strong.view.lock().unwrap().clone();
        publish_progress(&strong, &view);
        let ticking = view.session.is_some() && view.playback.advancing();
        drop(strong);
        if ticking {
            loop {
                tokio::select! {
                    changed = views.changed() => {
                        if changed.is_err() {
                            return;
                        }
                        break;
                    }
                    () = tokio::time::sleep(PROGRESS_TICK) => {
                        let Some(strong) = inner.upgrade() else { return };
                        if strong.progress.receiver_count() > 0 {
                            publish_progress(&strong, &view);
                        }
                    }
                }
            }
        } else if views.changed().await.is_err() {
            return;
        }
    }
}
