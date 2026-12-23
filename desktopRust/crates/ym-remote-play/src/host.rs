use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::sync::{oneshot, watch};
use ym_common::log::Logger;

use crate::byte_pipe::BytePipe;
use crate::error::PipeError;
use crate::identity::{RemoteController, RemoteDeviceIdentity, RemoteTransport, monotonic_ms, remote_device_name};
use crate::json::{self, JsonObject};
use crate::live::{RemoteLiveHost, RemoteLiveState, RemoteLiveTrack, RemotePlayerError};
use crate::outbox::{Outbox, TrySendError};
use crate::protocol::{
    QueueOp, QueueOrigin, RemoteCapability, RemoteCommand, RemoteItem, RemoteLoopMode, RemoteRefusalReason, RemoteTone,
    RemoteVideoQuality, RemoteYouTubeItem, WireError, WireMore, WirePlayback, WireQueueMeta, WireSleep, add_place,
    diff_entries, host_entry_json, message_type, status_name, to_host_item,
};
use crate::secure_channel::{Role, SecureChannel, messages_of};

/// How long a peer has to say hello and seal its first message.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// How far the play-head may leave what the last facts predict before new facts are sent.
pub const POSITION_TOLERANCE_MS: i64 = 1_000;
const PAUSED_POSITION_TOLERANCE_MS: i64 = 50;
const OUTBOX_CAPACITY: usize = 1024;
/// Well above what one document of a controller's commands makes this end answer.
const MAX_BATCH: usize = 256;
const MAX_UNKNOWN_TYPES: usize = 16;
pub(crate) const MAX_COMMAND_ENTRIES: usize = 5_000;

/// The player's state (the JVM `PlaybackState`, its failure in [`HostStatus::error`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostState {
    Uninitialized { is_initializing: bool },
    Idle,
    Error,
    Prepared { buffering: bool, ended: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostStatus {
    pub state: HostState,
    pub play_when_ready: bool,
    pub live: bool,
    pub error: Option<RemotePlayerError>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HostProgress {
    pub position_ms: i64,
    /// 0 or less while unknown.
    pub duration_ms: i64,
    pub seekable: bool,
    pub is_live: bool,
}

/// The source side of the queue (the JVM `QueueMore`); `error_code` is the failed page's code, when it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostMore {
    pub total_count: Option<i32>,
    pub has_more: bool,
    pub loading: bool,
    pub failed: bool,
    pub error_code: Option<String>,
}

/// A queue a controller sent (the JVM `Player.setQueue`'s arguments). `source_token` is the resume token of the
/// controller's queue source: the player rebuilds the source from it, so further pages load here.
#[derive(Debug, Clone, PartialEq)]
pub struct HostQueueRequest {
    pub items: Vec<RemoteYouTubeItem>,
    pub play_index: usize,
    pub start_position_ms: i64,
    pub play_when_ready: bool,
    pub queue_id: Option<String>,
    pub source_token: Option<String>,
    pub origin: QueueOrigin,
}

/// This device's player as [`RemoteHost`] reads and drives it (the JVM `Player`), on the player's thread. Indexes are
/// queue positions; `None` for "no current item".
pub trait HostPlayer {
    fn item_count(&self) -> usize;
    /// The ids naming the queue's items, in their order; empty for a player that names none.
    fn entry_ids(&self) -> Vec<i64>;
    fn item(&self, index: usize) -> RemoteItem;
    fn current_index(&self) -> Option<usize>;
    fn queue_id(&self) -> Option<String>;
    fn loop_mode(&self) -> RemoteLoopMode;
    fn shuffle(&self) -> bool;
    fn more(&self) -> Option<HostMore>;
    fn origin(&self) -> QueueOrigin;
    fn queue_locked(&self) -> bool;
    /// An order lock is set (the JVM `orderLock != null`).
    fn order_locked(&self) -> bool;
    fn rate_locked(&self) -> bool;
    fn status(&self) -> HostStatus;
    fn progress(&self) -> HostProgress;
    fn volume(&self) -> f32;
    /// The user's speed, as configured.
    fn speed(&self) -> f32;
    /// The user's pitch, as configured.
    fn pitch(&self) -> f32;
    /// The equalizer as applied, and whether this device's own effects are on (the JVM `inAppAudioFx`).
    fn tone(&self) -> RemoteTone;
    /// The sleep timer's time left; `None` while it is not armed.
    fn sleep_timer_ms(&self) -> Option<i64>;
    fn sleep_after_current(&self) -> bool;
    fn video_quality(&self) -> RemoteVideoQuality;
    /// This device's own live mode, when the host was made with one.
    fn live(&mut self) -> Option<&mut dyn RemoteLiveHost>;

    fn play(&mut self);
    fn pause(&mut self);
    fn stop(&mut self);
    fn seek_to(&mut self, position_ms: i64);
    fn skip_next(&mut self);
    fn skip_prev(&mut self);
    fn play_at(&mut self, index: usize);
    fn set_loop_mode(&mut self, mode: RemoteLoopMode);
    fn set_shuffle(&mut self, enabled: bool);
    /// `items` at `at`, the end when `None`, as the JVM `Player.add`: a queue that was empty gets them without
    /// starting them.
    fn add(&mut self, items: Vec<RemoteYouTubeItem>, at: Option<usize>);
    fn add_to_play_next(&mut self, items: Vec<RemoteYouTubeItem>);
    fn move_to_play_next(&mut self, index: usize);
    fn move_item(&mut self, from: usize, to: usize);
    fn remove_at(&mut self, index: usize);
    fn set_queue(&mut self, request: HostQueueRequest);
    /// The JVM `Player.setQueueAround`: `request` from its `play_index`, the current item playing on as it is unless it
    /// has ended or failed; `start_position_ms`, `play_when_ready` and `queue_id` are unused.
    fn set_queue_around(&mut self, request: HostQueueRequest);
    fn clear_queue(&mut self);
    fn load_more(&mut self);
    fn set_volume(&mut self, volume: f32);
    fn set_speed(&mut self, speed: f32);
    fn set_pitch(&mut self, pitch: f32);
    fn set_eq_bands(&mut self, bands: [f32; RemoteTone::EQ_BANDS]);
    fn set_bass_boost(&mut self, db: f32);
    fn set_virtualizer(&mut self, width: f32);
    fn set_preamp(&mut self, db: f32);
    /// Arms the timer for `duration_ms`, or disarms both sleeps; arming one sleep disarms the other.
    fn set_sleep_timer(&mut self, duration_ms: Option<i64>);
    fn set_sleep_after_current(&mut self, enabled: bool);
    fn select_video_quality(&mut self, quality: &str);

    /// A controller's command put a song up: it set or offered the queue, jumped, went to the next or previous entry,
    /// played from stopped, joined a station or picked a song of one, or an edit of its changed the current entry.
    fn play_taken(&mut self) {}
}

/// A job for the player's thread.
pub type PlayerJob = Box<dyn FnOnce(&mut dyn HostPlayer) + Send>;

/// Runs jobs on the player's thread, in order, with the player. A job it can no longer run (the app is quitting) is
/// dropped.
pub trait PlayerThread: Send + Sync {
    fn run(&self, job: PlayerJob);
}

/// `controller_id` is the id the controller's `hi` gave: its connections are one device's.
struct Connection {
    controller: RemoteController,
    controller_id: Option<String>,
    outbox: Outbox<HostMessage>,
    /// The controller sent something after its `hi`: this is the connection it runs.
    running: AtomicBool,
    log: Logger,
    /// Message types of this controller this build does not know, each logged once.
    unknown_types: Mutex<HashSet<Option<String>>>,
}

impl Connection {
    fn same_device(&self, other: &Connection) -> bool {
        self.controller_id.is_some() && self.controller_id == other.controller_id
    }

    /// A controller that does not drain its outbox is dropped: it reconnects to a fresh snapshot.
    fn offer(&self, message: HostMessage) {
        if let Err(TrySendError::Full) = self.outbox.try_send(message) {
            let behind = std::io::Error::other(format!("controller {OUTBOX_CAPACITY} messages behind"));
            self.outbox.close_with(Some(PipeError::Io(behind)));
        }
    }
}

#[derive(Default)]
struct Core {
    connections: Vec<Arc<Connection>>,
    revision: i64,
    sent_ids: Vec<i64>,
    sent_meta: WireQueueMeta,
    sent_playback: WirePlayback,
    sent_quality: RemoteVideoQuality,
    sent_live: Option<RemoteLiveState>,
    sent_tone: RemoteTone,
    sent_sleep: Option<WireSleep>,
    /// The ids given to the entries of a player that names none, for as long as its queue keeps its count.
    minted_for: Option<usize>,
    minted_ids: Vec<i64>,
    last_minted_id: i64,
    /// The device this one plays on: nobody controls this one meanwhile.
    playing_on: Option<String>,
}

struct Shared {
    core: Mutex<Core>,
    player_thread: Arc<dyn PlayerThread>,
    identity: Arc<dyn Fn() -> RemoteDeviceIdentity + Send + Sync>,
    capabilities: Vec<&'static str>,
    has_live: bool,
    controllers: watch::Sender<Vec<RemoteController>>,
}

/// The playing side of remote play: binds this device's player to the controllers connected through
/// [`Self::serve`]. The player and its queue stay the truth; a controller gets a snapshot, then a delta for every
/// change, and its commands are carried out on the player's thread ([`PlayerThread`]).
///
/// Nothing is read from the player and nothing is serialised while no controller is connected: the app calls
/// [`Self::player_changed`] on every change of its player or live mode, which does nothing then. The play-head is not
/// streamed: a controller extrapolates it from the last facts sent, and new facts go out only when playback changes
/// or the play-head leaves that prediction by [`POSITION_TOLERANCE_MS`].
///
/// With `has_live` the host lists [`RemoteCapability::LIVE`]: it reports the station its player follows
/// ([`HostPlayer::live`]) and a controller steers it. A followed station then takes a controller's seek, skip and
/// jump through it, as the host's own controls do, and is left by a new queue or a cleared one; its queue is still
/// nobody's to edit.
///
/// While this device plays on another ([`Self::set_playing_on`]), nobody controls it ([`Self::serve`]).
#[derive(Clone)]
pub struct RemoteHost {
    shared: Arc<Shared>,
}

impl RemoteHost {
    pub fn new(
        identity: Arc<dyn Fn() -> RemoteDeviceIdentity + Send + Sync>,
        player_thread: Arc<dyn PlayerThread>,
        has_live: bool,
    ) -> Self {
        let mut capabilities = RemoteCapability::OF_HOST.to_vec();
        if has_live {
            capabilities.push(RemoteCapability::LIVE);
        }
        let shared = Shared {
            core: Mutex::new(Core::default()),
            player_thread,
            identity,
            capabilities,
            has_live,
            controllers: watch::channel(Vec::new()).0,
        };
        Self { shared: Arc::new(shared) }
    }

    /// The controllers connected now.
    pub fn controllers(&self) -> watch::Receiver<Vec<RemoteController>> {
        self.shared.controllers.subscribe()
    }

    /// The player or its live mode changed: what a controller sees of it goes out. Call on the player's thread.
    pub fn player_changed(&self, player: &mut dyn HostPlayer) {
        let mut core = self.shared.core.lock().unwrap();
        if core.connections.is_empty() {
            return;
        }
        self.shared.refresh(&mut core, player);
    }

    /// This device plays on `device` (the JVM `playingOn`), `None` while it plays for itself: meanwhile every
    /// controller is turned away, the attached ones now. Call on the player's thread.
    pub fn set_playing_on(&self, device: Option<String>) {
        {
            let mut core = self.shared.core.lock().unwrap();
            if core.playing_on == device {
                return;
            }
            core.playing_on.clone_from(&device);
        }
        if let Some(device) = device {
            self.shared.turn_away(&device);
        }
    }

    /// `job` on the player's thread; `None` when it was dropped there.
    async fn on_player<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Arc<Shared>, &mut dyn HostPlayer) -> T + Send + 'static,
    ) -> Option<T> {
        let (sender, receiver) = oneshot::channel();
        let shared = self.shared.clone();
        self.shared.player_thread.run(Box::new(move |player| {
            let _ = sender.send(job(&shared, player));
        }));
        receiver.await.ok()
    }

    /// Serves one controller over `pipe` until it leaves, and closes the pipe. The peer has [`HANDSHAKE_TIMEOUT`] to
    /// say hello and seal a first message with `key`; `on_authenticated` runs once it has. False when it did not.
    ///
    /// One device controls this one at a time: a controller that comes while another device's is attached is told
    /// `taken`, with that one's name, and closed. The same device (the same id in its `hi`) is let in beside its own
    /// connections, and the one it runs, the first to send anything after its `hi`, has the others told `taken` and
    /// closed. While this device plays on another ([`Self::set_playing_on`]) every controller is told `taken`, `on`
    /// that device's name, and closed: a new one in place of its first `state`, an attached one as soon as it starts.
    pub(crate) async fn serve(
        &self,
        pipe: Arc<dyn BytePipe>,
        key: &[u8],
        transport: RemoteTransport,
        log: &Logger,
        on_authenticated: impl FnOnce(),
    ) -> bool {
        let _closing = ClosePipe(pipe.clone());
        let opened = tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
            let channel = SecureChannel::open(pipe.clone(), key, Role::Host).await?;
            let first = channel.receive().await?;
            Ok::<_, PipeError>((channel, first))
        })
        .await;
        let (channel, first) = match opened {
            Ok(Ok((channel, Some(first)))) => (channel, first),
            Ok(Err(error)) => {
                log.warn("remote play: a controller's handshake failed", Some(&error));
                return false;
            }
            Ok(Ok((_, None))) | Err(_) => {
                let timeout = HANDSHAKE_TIMEOUT.as_millis();
                log.warn(&format!("remote play: a controller sealed no message in {timeout} ms"), None);
                return false;
            }
        };
        on_authenticated();
        let messages = messages_logged(&first, log);
        let hi = messages.iter().find(|message| json::string(message, "t").as_deref() == Some(message_type::HI));
        let name = hi
            .and_then(|hi| json::string(hi, "name"))
            .map(|name| remote_device_name(&name, ""))
            .filter(|name| !name.is_empty());
        let connection = Arc::new(Connection {
            controller: RemoteController { name, transport },
            controller_id: hi.and_then(|hi| json::string(hi, "id")).filter(|id| !id.is_empty()),
            outbox: Outbox::new(Some(OUTBOX_CAPACITY)),
            running: AtomicBool::new(false),
            log: log.clone(),
            unknown_types: Mutex::new(HashSet::new()),
        });
        let _detach = Detach { host: self.clone(), connection: connection.clone() };
        let attaching = connection.clone();
        let Some(refusal) = self.on_player(move |shared, player| shared.attach(&attaching, player)).await else {
            return true;
        };
        if let Some(refusal) = refusal {
            log.info(if refusal.playing_on.is_some() {
                "remote play: this device plays on another, a controller is turned away"
            } else {
                "remote play: another device controls this one, a controller is turned away"
            });
            if let Some(taken) = HostMessage::Taken(refusal).encode()
                && let Err(error) = channel.send(&taken).await
            {
                log.warn("remote play: telling a controller it is turned away failed", Some(&error));
            }
            return true;
        }
        // A controller that never said it reads several messages in one document gets one in each.
        let batch =
            if hi.is_some_and(|hi| RemoteCapability::of(hi).contains(RemoteCapability::BATCH)) { MAX_BATCH } else { 1 };
        // Only `supersede` and `turn_away` close the outbox under a running writer: its last message is out, and
        // serving ends.
        let writer = channel.send_all(&connection.outbox, batch, |message| message.encode().into_iter().collect());
        let reader = async {
            for message in &messages {
                self.handle_message(&connection, message).await;
            }
            while let Some(document) = channel.receive().await? {
                if !connection.running.swap(true, Ordering::AcqRel) {
                    let superseding = connection.clone();
                    self.on_player(move |shared, _| shared.supersede(&superseding)).await;
                }
                for message in &messages_logged(&document, log) {
                    self.handle_message(&connection, message).await;
                }
            }
            Ok::<(), PipeError>(())
        };
        let ended = tokio::select! {
            ended = reader => ended,
            ended = writer => ended,
        };
        if let Err(error) = ended {
            log.warn("remote play: a controller's connection broke", Some(&error));
        }
        true
    }

    async fn handle_message(&self, connection: &Arc<Connection>, message: &JsonObject) {
        let kind = json::string(message, "t");
        match kind.as_deref() {
            Some(message_type::PING) => connection.offer(HostMessage::Pong {
                id: message.get("id").cloned(),
                sent_at: message.get("t0").cloned(),
                now: monotonic_ms(),
            }),
            Some(message_type::SYNC) => {
                let syncing = connection.clone();
                self.on_player(move |shared, player| {
                    let mut core = shared.core.lock().unwrap();
                    shared.refresh(&mut core, player);
                    syncing.offer(shared.snapshot(&core, player));
                })
                .await;
            }
            Some(message_type::COMMAND) => {
                let id = json::long(message, "id");
                let command = message.clone();
                let Some(refusal) = self.on_player(move |shared, player| shared.command(&command, player)).await else {
                    return;
                };
                if let Some(id) = id {
                    connection.offer(HostMessage::Answer { id, refusal });
                }
            }
            Some(message_type::HI) => {}
            _ => {
                let mut unknown = connection.unknown_types.lock().unwrap();
                if unknown.len() < MAX_UNKNOWN_TYPES && unknown.insert(kind.clone()) {
                    connection.log.info(&format!(
                        "remote play: skipping a controller's message of a type this build does not know: {}",
                        kind.as_deref().unwrap_or("null")
                    ));
                }
            }
        }
    }
}

struct ClosePipe(Arc<dyn BytePipe>);

impl Drop for ClosePipe {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// Takes a served connection off the host however its serving ends.
struct Detach {
    host: RemoteHost,
    connection: Arc<Connection>,
}

impl Drop for Detach {
    fn drop(&mut self) {
        let connection = self.connection.clone();
        let shared = self.host.shared.clone();
        self.host.shared.player_thread.run(Box::new(move |_| shared.detach(&connection)));
    }
}

fn messages_logged(document: &str, log: &Logger) -> Vec<JsonObject> {
    messages_of(document).unwrap_or_else(|error| {
        log.warn("remote play: a message is not JSON", Some(&error));
        Vec::new()
    })
}

impl Shared {
    /// Lists `connection`, or answers the `taken` that keeps it out: this device plays on another, or another device's
    /// controller is attached.
    fn attach(&self, connection: &Arc<Connection>, player: &mut dyn HostPlayer) -> Option<TakenMessage> {
        let mut core = self.core.lock().unwrap();
        if let Some(device) = &core.playing_on {
            return Some(TakenMessage { controller: None, playing_on: Some(device.clone()) });
        }
        if let Some(holder) = core.connections.iter().find(|other| !other.same_device(connection)) {
            return Some(TakenMessage { controller: holder.controller.name.clone(), playing_on: None });
        }
        // Before the newcomer is listed: it gets the snapshot, not the deltas that lead up to it.
        self.refresh(&mut core, player);
        core.connections.push(connection.clone());
        connection.offer(self.snapshot(&core, player));
        self.publish_controllers(&core);
        connection.log.info(&format!("remote play: controller connected ({} now)", core.connections.len()));
        None
    }

    /// `connection` is the one its device runs: the device's other connections are stale, and are told `taken` and
    /// closed. One that is not stale is another app with the same id, and stops instead of coming back.
    fn supersede(&self, connection: &Arc<Connection>) {
        let stale: Vec<Arc<Connection>> = {
            let core = self.core.lock().unwrap();
            let stale = |other: &&Arc<Connection>| !Arc::ptr_eq(other, connection) && other.same_device(connection);
            core.connections.iter().filter(stale).cloned().collect()
        };
        for stale in stale {
            stale.log.info("remote play: the controller runs a newer connection, closing this one");
            stale.offer(HostMessage::Taken(TakenMessage {
                controller: connection.controller.name.clone(),
                playing_on: None,
            }));
            self.detach(&stale);
        }
    }

    /// This device plays on `device`: every controller is told `taken` and closed.
    fn turn_away(&self, device: &str) {
        let attached = self.core.lock().unwrap().connections.clone();
        for connection in attached {
            connection.log.info("remote play: this device plays on another, closing its controller");
            connection
                .offer(HostMessage::Taken(TakenMessage { controller: None, playing_on: Some(device.to_owned()) }));
            self.detach(&connection);
        }
    }

    fn detach(&self, connection: &Arc<Connection>) {
        let mut core = self.core.lock().unwrap();
        let Some(index) = core.connections.iter().position(|other| Arc::ptr_eq(other, connection)) else { return };
        core.connections.remove(index);
        connection.outbox.close();
        self.publish_controllers(&core);
        connection.log.info(&format!("remote play: controller left ({} now)", core.connections.len()));
        if core.connections.is_empty() {
            core.sent_ids = Vec::new();
            core.sent_quality = RemoteVideoQuality::default_state();
            core.sent_live = None;
            core.sent_tone = RemoteTone::default();
            core.sent_sleep = None;
            core.minted_for = None;
            core.minted_ids = Vec::new();
        }
    }

    fn publish_controllers(&self, core: &Core) {
        let controllers = core.connections.iter().map(|connection| connection.controller.clone()).collect();
        self.controllers.send_replace(controllers);
    }

    fn refresh(&self, core: &mut Core, player: &mut dyn HostPlayer) {
        self.refresh_queue(core, player);
        self.refresh_playback(core, player);
        self.refresh_quality(core, player);
        self.refresh_live(core, player);
        self.refresh_tone(core, player);
        self.refresh_sleep(core, player);
    }

    fn refresh_tone(&self, core: &mut Core, player: &dyn HostPlayer) {
        let tone = player.tone();
        if tone == core.sent_tone {
            return;
        }
        core.sent_tone = tone;
        broadcast(core, || HostMessage::Tone(tone));
    }

    fn refresh_sleep(&self, core: &mut Core, player: &dyn HostPlayer) {
        let now = monotonic_ms();
        let remaining = player.sleep_timer_ms();
        let sleep = match remaining {
            Some(remaining) => Some(WireSleep { remaining_ms: Some(remaining), at_ms: now, after_current: false }),
            None if player.sleep_after_current() => {
                Some(WireSleep { remaining_ms: None, at_ms: 0, after_current: true })
            }
            None => None,
        };
        let same = match (sleep, core.sent_sleep) {
            (Some(_), Some(sent)) => match remaining {
                None => sent.after_current,
                Some(remaining) => sent
                    .remaining_at(now)
                    .is_some_and(|predicted| (predicted - remaining).abs() <= POSITION_TOLERANCE_MS),
            },
            (sleep, sent) => sleep == sent,
        };
        if same {
            return;
        }
        core.sent_sleep = sleep;
        broadcast(core, || HostMessage::Sleep(sleep));
    }

    fn refresh_live(&self, core: &mut Core, player: &mut dyn HostPlayer) {
        let state = player.live().and_then(|live| live.state());
        if state == core.sent_live {
            return;
        }
        core.sent_live = state.clone();
        broadcast(core, || HostMessage::Live(state.clone()));
    }

    fn refresh_quality(&self, core: &mut Core, player: &dyn HostPlayer) {
        let quality = player.video_quality();
        if quality == core.sent_quality {
            return;
        }
        core.sent_quality = quality.clone();
        broadcast(core, || HostMessage::Quality(quality.clone()));
    }

    fn refresh_queue(&self, core: &mut Core, player: &dyn HostPlayer) {
        let ids = entry_ids(core, player);
        let meta = WireQueueMeta {
            queue_id: player.queue_id(),
            current: player.current_index().and_then(|index| ids.get(index).copied()),
            loop_mode: player.loop_mode(),
            shuffle: player.shuffle(),
            queue_locked: player.queue_locked(),
            order_locked: player.order_locked(),
            rate_locked: player.rate_locked(),
            more: player.more().map(|more| WireMore {
                total: more.total_count,
                has_more: more.has_more,
                loading: more.loading,
                failed: more.failed,
                error_code: more.error_code,
            }),
            origin: player.origin(),
        };
        let ops = diff_entries(&core.sent_ids, &ids, |index| player.item(index));
        if ops.is_empty() && meta == core.sent_meta {
            return;
        }
        core.sent_ids = ids;
        core.sent_meta = meta.clone();
        core.revision += 1;
        let revision = core.revision;
        broadcast(core, || HostMessage::QueueDelta { revision, ops: ops.clone(), meta: meta.clone() });
    }

    fn refresh_playback(&self, core: &mut Core, player: &dyn HostPlayer) {
        let now = monotonic_ms();
        let playback = playback_now(player, now);
        let sent = &core.sent_playback;
        let tolerance = if sent.advancing() { POSITION_TOLERANCE_MS } else { PAUSED_POSITION_TOLERANCE_MS };
        // A live stream's play-head is its window's, which moves with the clock: only its facts are sent.
        let moved = !playback.live && (sent.position_at(now) - playback.position_ms).abs() > tolerance;
        if sent.same_facts(&playback) && !moved {
            return;
        }
        core.sent_playback = playback.clone();
        core.revision += 1;
        let revision = core.revision;
        broadcast(core, || HostMessage::PlaybackDelta { revision, playback: playback.clone() });
    }

    fn snapshot(&self, core: &Core, player: &dyn HostPlayer) -> HostMessage {
        let entries = core.sent_ids.iter().enumerate().map(|(index, id)| (*id, player.item(index))).collect();
        HostMessage::State(Box::new(StateMessage {
            revision: core.revision,
            device: (self.identity)(),
            capabilities: self.capabilities.clone(),
            entries,
            meta: core.sent_meta.clone(),
            playback: core.sent_playback.clone(),
            quality: core.sent_quality.clone(),
            live: core.sent_live.clone(),
            reports_live: self.has_live,
            tone: core.sent_tone,
            sleep: core.sent_sleep,
            now: monotonic_ms(),
        }))
    }

    fn command(&self, command: &JsonObject, player: &mut dyn HostPlayer) -> Option<String> {
        let mut core = self.core.lock().unwrap();
        let entry_before = current_entry(&mut core, player);
        let stopped_before = !matches!(player.status().state, HostState::Prepared { ended: false, .. });
        let reason = self.execute(&mut core, command, player);
        // What the command changed goes out before its answer.
        self.refresh(&mut core, player);
        if reason.is_none() {
            let entry = current_entry(&mut core, player);
            // The player may publish its new queue later: the commands that always put a song up do not wait for it.
            let taken = match json::string(command, "c").as_deref() {
                Some(
                    RemoteCommand::SET_QUEUE
                    | RemoteCommand::OFFER
                    | RemoteCommand::JUMP
                    | RemoteCommand::LIVE_JOIN
                    | RemoteCommand::LIVE_PICK,
                ) => true,
                Some(RemoteCommand::NEXT | RemoteCommand::PREVIOUS) => entry_before.is_some(),
                Some(RemoteCommand::PLAY) => stopped_before && entry_before.is_some(),
                _ => entry.is_some() && entry != entry_before,
            };
            if taken {
                drop(core);
                player.play_taken();
            }
        }
        reason.map(str::to_owned)
    }

    /// Carries `command` out on the player; a [`RemoteRefusalReason`] when it is not.
    fn execute(&self, core: &mut Core, command: &JsonObject, player: &mut dyn HostPlayer) -> Option<&'static str> {
        use RemoteRefusalReason as Refusal;
        let ids = entry_ids(core, player);
        let index_of = |key: &str| json::long(command, key).and_then(|id| ids.iter().position(|other| *other == id));
        let current_entry = player.current_index().and_then(|index| ids.get(index).copied());
        let station = player.live().is_some_and(|live| live.state().is_some());
        // A followed station's queue is locked to edits only: its listener may go their own way through it, or leave
        // it.
        let queue_locked = player.queue_locked();
        let transport_locked = queue_locked && !station;
        let has_live = self.has_live;
        let live = |player: &mut dyn HostPlayer, steer: &dyn Fn(&mut dyn RemoteLiveHost) -> bool| {
            station && player.live().is_some_and(steer)
        };
        match json::string(command, "c").as_deref() {
            Some(RemoteCommand::PLAY) => player.play(),
            Some(RemoteCommand::PAUSE) => player.pause(),
            Some(RemoteCommand::STOP) => player.stop(),
            Some(RemoteCommand::SEEK) => {
                if transport_locked {
                    return Some(Refusal::LOCKED);
                }
                let Some(position) = json::long(command, "pos").filter(|position| *position >= 0) else {
                    return Some(Refusal::BAD_REQUEST);
                };
                let progress = player.progress();
                if !progress.seekable || progress.is_live {
                    return Some(Refusal::NOT_SEEKABLE);
                }
                if !live(player, &|live| live.seek_to(position)) {
                    player.seek_to(position);
                }
            }
            Some(RemoteCommand::NEXT) => {
                if transport_locked {
                    return Some(Refusal::LOCKED);
                }
                if !live(player, &|live| live.skip_next()) {
                    player.skip_next();
                }
            }
            Some(RemoteCommand::PREVIOUS) => {
                if transport_locked {
                    return Some(Refusal::LOCKED);
                }
                if !live(player, &|live| live.skip_prev()) {
                    player.skip_prev();
                }
            }
            Some(RemoteCommand::JUMP) => {
                if transport_locked {
                    return Some(Refusal::LOCKED);
                }
                let Some(index) = index_of("entry") else { return Some(Refusal::UNKNOWN_ENTRY) };
                if !live(player, &|live| live.play_at(index)) {
                    player.play_at(index);
                }
            }
            Some(RemoteCommand::LOOP) => {
                if player.order_locked() {
                    return Some(Refusal::LOCKED);
                }
                let Some(mode) = RemoteLoopMode::of_wire(json::string(command, "mode").as_deref()) else {
                    return Some(Refusal::BAD_REQUEST);
                };
                player.set_loop_mode(mode);
            }
            Some(RemoteCommand::SHUFFLE) => {
                if player.order_locked() {
                    return Some(Refusal::LOCKED);
                }
                let Some(on) = json::boolean(command, "on") else { return Some(Refusal::BAD_REQUEST) };
                player.set_shuffle(on);
            }
            Some(RemoteCommand::ADD) => {
                if queue_locked {
                    return Some(Refusal::LOCKED);
                }
                let entries: Vec<&JsonObject> = json::objects(command, "entries").collect();
                if entries.len() > MAX_COMMAND_ENTRIES {
                    return Some(Refusal::BAD_REQUEST);
                }
                let items: Vec<RemoteYouTubeItem> = entries.into_iter().filter_map(to_host_item).collect();
                if items.is_empty() {
                    return Some(Refusal::UNPLAYABLE);
                }
                match json::string(command, "place").as_deref().unwrap_or(add_place::END) {
                    add_place::END => player.add(items, None),
                    add_place::NEXT => player.add_to_play_next(items),
                    add_place::HEAD => player.add(items, Some(0)),
                    add_place::AFTER => {
                        let Some(index) = index_of("entry") else { return Some(Refusal::UNKNOWN_ENTRY) };
                        player.add(items, Some(index + 1));
                    }
                    _ => return Some(Refusal::BAD_REQUEST),
                }
            }
            Some(RemoteCommand::REMOVE) => {
                if queue_locked {
                    return Some(Refusal::LOCKED);
                }
                let Some(wanted) = json::longs(command, "entries") else { return Some(Refusal::BAD_REQUEST) };
                let mut indices: Vec<usize> =
                    wanted.iter().filter_map(|id| ids.iter().position(|other| other == id)).collect();
                indices.sort_unstable_by(|left, right| right.cmp(left));
                indices.dedup();
                if indices.is_empty() {
                    return Some(Refusal::UNKNOWN_ENTRY);
                }
                for index in indices {
                    player.remove_at(index);
                }
            }
            Some(RemoteCommand::MOVE) => {
                if queue_locked {
                    return Some(Refusal::LOCKED);
                }
                if let Some(block) = json::longs(command, "entries") {
                    if block.len() > MAX_COMMAND_ENTRIES {
                        return Some(Refusal::BAD_REQUEST);
                    }
                    // The player's own order after each move, kept here: its queue may publish later.
                    let mut order = ids.clone();
                    let mut anchor = if json::is_absent(command, "after") {
                        None
                    } else {
                        match json::long(command, "after").filter(|after| order.contains(after)) {
                            Some(after) => Some(after),
                            None => return Some(Refusal::UNKNOWN_ENTRY),
                        }
                    };
                    let mut seen = HashSet::new();
                    let moving: Vec<i64> = block
                        .into_iter()
                        .filter(|id| seen.insert(*id))
                        .filter(|id| order.contains(id) && Some(*id) != anchor)
                        .collect();
                    if moving.is_empty() {
                        return Some(Refusal::UNKNOWN_ENTRY);
                    }
                    for id in moving {
                        let from = order.iter().position(|other| *other == id).unwrap_or(0) as i64;
                        let after = anchor.and_then(|anchor| order.iter().position(|other| *other == anchor));
                        let after = after.map(|after| after as i64).unwrap_or(-1);
                        let to = if from < after { after } else { after + 1 };
                        if from != to {
                            player.move_item(from as usize, to as usize);
                            let moved = order.remove(from as usize);
                            order.insert(to as usize, moved);
                        }
                        anchor = Some(id);
                    }
                    return None;
                }
                let Some(from) = index_of("entry") else { return Some(Refusal::UNKNOWN_ENTRY) };
                if json::string(command, "place").as_deref() == Some(add_place::NEXT) {
                    player.move_to_play_next(from);
                } else {
                    let after = if json::is_absent(command, "after") {
                        -1
                    } else {
                        match index_of("after") {
                            Some(after) => after as i64,
                            None => return Some(Refusal::UNKNOWN_ENTRY),
                        }
                    };
                    let from = from as i64;
                    if after == from {
                        return Some(Refusal::BAD_REQUEST);
                    }
                    let to = if from < after { after } else { after + 1 };
                    player.move_item(from as usize, to as usize);
                }
            }
            Some(RemoteCommand::SET_QUEUE) => {
                if transport_locked {
                    return Some(Refusal::LOCKED);
                }
                return replace_queue(command, current_entry, player);
            }
            Some(RemoteCommand::OFFER) => {
                if queue_locked {
                    return Some(Refusal::LOCKED);
                }
                if player.current_index().is_some() && player.status().play_when_ready {
                    return Some(Refusal::BUSY);
                }
                return replace_queue(command, current_entry, player);
            }
            Some(RemoteCommand::CLEAR) => {
                if transport_locked {
                    return Some(Refusal::LOCKED);
                }
                player.clear_queue();
            }
            Some(RemoteCommand::LIVE_JOIN) => {
                if !has_live {
                    return Some(Refusal::UNKNOWN_COMMAND);
                }
                let Some(room) = json::string(command, "room") else { return Some(Refusal::BAD_REQUEST) };
                let playing = player.current_index().is_some() && player.status().play_when_ready;
                if json::boolean(command, "ifIdle") == Some(true) && playing {
                    return Some(Refusal::BUSY);
                }
                if !player.live().is_some_and(|live| live.join(&room)) {
                    return Some(Refusal::BAD_REQUEST);
                }
            }
            Some(RemoteCommand::LIVE_SYNC) => {
                if !has_live {
                    return Some(Refusal::UNKNOWN_COMMAND);
                }
                if !station {
                    return Some(Refusal::NOT_LIVE);
                }
                if let Some(live) = player.live() {
                    live.sync();
                }
            }
            Some(RemoteCommand::LIVE_PICK) => {
                if !has_live {
                    return Some(Refusal::UNKNOWN_COMMAND);
                }
                let Some(room) = json::string(command, "room") else { return Some(Refusal::BAD_REQUEST) };
                let video = json::object(command, "video");
                let Some(video_id) = video.and_then(|video| json::string(video, "videoId")).filter(|id| !id.is_empty())
                else {
                    return Some(Refusal::BAD_REQUEST);
                };
                let video = video.cloned().unwrap_or_default();
                let track = RemoteLiveTrack {
                    video_id,
                    title: json::string(&video, "title").unwrap_or_default(),
                    channel: json::string(&video, "channel").unwrap_or_default(),
                    duration_ms: json::long(&video, "durationMs").unwrap_or(0),
                };
                if !player.live().is_some_and(|live| live.pick(&room, track)) {
                    return Some(Refusal::BAD_REQUEST);
                }
            }
            Some(RemoteCommand::LOAD_MORE) => player.load_more(),
            Some(RemoteCommand::VOLUME) => {
                let Some(volume) = json::double(command, "value").filter(|volume| (0.0..=1.0).contains(volume)) else {
                    return Some(Refusal::BAD_REQUEST);
                };
                player.set_volume(volume as f32);
            }
            Some(RemoteCommand::QUALITY) => {
                let Some(quality) = json::string(command, "value") else { return Some(Refusal::BAD_REQUEST) };
                let offered = quality == RemoteVideoQuality::AUTO
                    || quality == RemoteVideoQuality::AUDIO_ONLY
                    || player.video_quality().options.iter().any(|option| option.quality == quality);
                if !offered {
                    return Some(Refusal::BAD_REQUEST);
                }
                player.select_video_quality(&quality);
            }
            Some(RemoteCommand::SPEED) => {
                if player.rate_locked() {
                    return Some(Refusal::LOCKED);
                }
                let Some(speed) = json::double(command, "value").filter(|speed| (0.25..=4.0).contains(speed)) else {
                    return Some(Refusal::BAD_REQUEST);
                };
                player.set_speed(speed as f32);
            }
            Some(RemoteCommand::PITCH) => {
                if player.rate_locked() {
                    return Some(Refusal::LOCKED);
                }
                let Some(pitch) = json::double(command, "value").filter(|pitch| (0.5..=2.0).contains(pitch)) else {
                    return Some(Refusal::BAD_REQUEST);
                };
                player.set_pitch(pitch as f32);
            }
            Some(RemoteCommand::TONE) => return apply_tone(command, player),
            Some(RemoteCommand::SLEEP) => {
                if json::is_absent(command, "ms") {
                    player.set_sleep_timer(None);
                } else {
                    let Some(duration) =
                        json::long(command, "ms").filter(|duration| (1..=WireSleep::MAX_MS).contains(duration))
                    else {
                        return Some(Refusal::BAD_REQUEST);
                    };
                    player.set_sleep_timer(Some(duration));
                }
            }
            Some(RemoteCommand::SLEEP_AFTER_CURRENT) => {
                let Some(enabled) = json::boolean(command, "on") else { return Some(Refusal::BAD_REQUEST) };
                player.set_sleep_after_current(enabled);
            }
            _ => return Some(Refusal::UNKNOWN_COMMAND),
        }
        None
    }
}

fn broadcast(core: &Core, message: impl Fn() -> HostMessage) {
    for connection in &core.connections {
        connection.offer(message());
    }
}

fn entry_ids(core: &mut Core, player: &dyn HostPlayer) -> Vec<i64> {
    let count = player.item_count();
    let ids = player.entry_ids();
    if ids.len() == count {
        return ids;
    }
    if core.minted_for != Some(count) {
        core.minted_for = Some(count);
        core.minted_ids = (0..count)
            .map(|_| {
                core.last_minted_id -= 1;
                core.last_minted_id
            })
            .collect();
    }
    core.minted_ids.clone()
}

fn current_entry(core: &mut Core, player: &dyn HostPlayer) -> Option<i64> {
    let ids = entry_ids(core, player);
    player.current_index().and_then(|index| ids.get(index).copied())
}

fn playback_now(player: &dyn HostPlayer, now: i64) -> WirePlayback {
    let status = player.status();
    let progress = player.progress();
    let loading = status.play_when_ready && player.current_index().is_some();
    let name = match status.state {
        HostState::Uninitialized { is_initializing } => {
            if is_initializing || loading {
                status_name::LOADING
            } else {
                status_name::IDLE
            }
        }
        HostState::Idle => {
            if loading {
                status_name::LOADING
            } else {
                status_name::IDLE
            }
        }
        HostState::Error => status_name::ERROR,
        HostState::Prepared { ended: true, .. } => status_name::ENDED,
        HostState::Prepared { buffering: true, .. } => status_name::BUFFERING,
        HostState::Prepared { .. } => status_name::READY,
    };
    let live = status.live || progress.is_live;
    WirePlayback {
        status: name.to_owned(),
        playing: status.play_when_ready,
        position_ms: progress.position_ms,
        at_ms: now,
        speed: if player.rate_locked() { 1.0 } else { player.speed() },
        duration_ms: Some(progress.duration_ms).filter(|duration| *duration > 0 && !live),
        seekable: progress.seekable && !live,
        live,
        error: status.error.map(|error| WireError {
            code: error.code,
            can_retry: error.can_retry,
            user_message: error.user_message,
        }),
        volume: player.volume(),
        pitch: if player.rate_locked() { 1.0 } else { player.pitch() },
        device_volume: None,
    }
}

/// Sets what a `tone` command carries, nothing when any of it is out of range; the refusal reason then.
fn apply_tone(command: &JsonObject, player: &mut dyn HostPlayer) -> Option<&'static str> {
    let level = |key: &str, range: std::ops::RangeInclusive<f64>| -> Result<Option<f32>, &'static str> {
        if json::is_absent(command, key) {
            return Ok(None);
        }
        let value = json::double(command, key).filter(|value| range.contains(value));
        value.map(|value| Some(value as f32)).ok_or(RemoteRefusalReason::BAD_REQUEST)
    };
    let bands: Option<Vec<Option<f32>>> = match command.get("eq") {
        None | Some(Value::Null) => None,
        Some(Value::Array(eq)) if eq.len() == RemoteTone::EQ_BANDS => {
            let mut bands = Vec::with_capacity(eq.len());
            for band in eq {
                if band.is_null() {
                    bands.push(None);
                    continue;
                }
                let Some(db) = json::double_of(band).filter(|db| RemoteTone::GAIN_DB.contains(db)) else {
                    return Some(RemoteRefusalReason::BAD_REQUEST);
                };
                bands.push(Some(db as f32));
            }
            Some(bands)
        }
        Some(_) => return Some(RemoteRefusalReason::BAD_REQUEST),
    };
    let (bass, virtualizer, preamp) = match (
        level("bass", RemoteTone::GAIN_DB),
        level("virtualizer", RemoteTone::VIRTUALIZER),
        level("preamp", RemoteTone::GAIN_DB),
    ) {
        (Ok(bass), Ok(virtualizer), Ok(preamp)) => (bass, virtualizer, preamp),
        _ => return Some(RemoteRefusalReason::BAD_REQUEST),
    };
    if bands.is_none() && bass.is_none() && virtualizer.is_none() && preamp.is_none() {
        return Some(RemoteRefusalReason::BAD_REQUEST);
    }
    if let Some(bands) = bands.filter(|bands| bands.iter().any(Option::is_some)) {
        let current = player.tone().eq_db;
        player.set_eq_bands(std::array::from_fn(|index| bands[index].unwrap_or(current[index])));
    }
    if let Some(bass) = bass {
        player.set_bass_boost(bass);
    }
    if let Some(virtualizer) = virtualizer {
        player.set_virtualizer(virtualizer);
    }
    if let Some(preamp) = preamp {
        player.set_preamp(preamp);
    }
    None
}

/// The player's queue becomes the command's entries; the refusal reason when it cannot. `current_entry` is the player's
/// current entry id.
fn replace_queue(
    command: &JsonObject,
    current_entry: Option<i64>,
    player: &mut dyn HostPlayer,
) -> Option<&'static str> {
    let entries: Vec<&JsonObject> = json::objects(command, "entries").collect();
    if entries.len() > MAX_COMMAND_ENTRIES {
        return Some(RemoteRefusalReason::BAD_REQUEST);
    }
    let start = json::int(command, "start").unwrap_or(0);
    let mut items = Vec::with_capacity(entries.len());
    let mut play_index = 0;
    let mut start_kept = false;
    for (index, entry) in entries.into_iter().enumerate() {
        let at_start = index as i64 == i64::from(start);
        if at_start {
            play_index = items.len();
        }
        if let Some(item) = to_host_item(entry) {
            start_kept |= at_start;
            items.push(item);
        }
    }
    if items.is_empty() {
        return Some(RemoteRefusalReason::UNPLAYABLE);
    }
    let last = items.len() - 1;
    let keep = json::long(command, "keep");
    let request = HostQueueRequest {
        items,
        play_index: play_index.min(last),
        start_position_ms: json::long(command, "pos").map(|position| position.max(0)).unwrap_or(0),
        play_when_ready: json::boolean(command, "play").unwrap_or(true),
        queue_id: json::string(command, "queueId"),
        source_token: json::string(command, "source"),
        origin: QueueOrigin::of_wire(json::string(command, "origin").as_deref()),
    };
    if start_kept && keep.is_some() && keep == current_entry {
        player.set_queue_around(request);
    } else {
        player.set_queue(request);
    }
    None
}

struct StateMessage {
    revision: i64,
    device: RemoteDeviceIdentity,
    capabilities: Vec<&'static str>,
    entries: Vec<(i64, RemoteItem)>,
    meta: WireQueueMeta,
    playback: WirePlayback,
    quality: RemoteVideoQuality,
    live: Option<RemoteLiveState>,
    reports_live: bool,
    tone: RemoteTone,
    sleep: Option<WireSleep>,
    now: i64,
}

/// `controller` is the name the controlling device gave; `playing_on` the device this one plays on, when that is why.
struct TakenMessage {
    controller: Option<String>,
    playing_on: Option<String>,
}

/// What a host sends, encoded off the player's thread by the connection's writer.
enum HostMessage {
    State(Box<StateMessage>),
    /// As [`HostMessage::Quality`]: the whole of it, outside the revisions. `None` once no station is followed.
    Live(Option<RemoteLiveState>),
    /// The whole of it each time, outside the revisions: a controller that does not know it loses nothing.
    Quality(RemoteVideoQuality),
    /// As [`HostMessage::Quality`]: the whole of it, outside the revisions.
    Tone(RemoteTone),
    /// As [`HostMessage::Quality`]: the whole of it, outside the revisions. `None` once neither sleep is armed.
    Sleep(Option<WireSleep>),
    QueueDelta {
        revision: i64,
        ops: Vec<QueueOp>,
        meta: WireQueueMeta,
    },
    PlaybackDelta {
        revision: i64,
        playback: WirePlayback,
    },
    /// `id` and `sent_at` are the ping's own, echoed as they came.
    Pong {
        id: Option<Value>,
        sent_at: Option<Value>,
        now: i64,
    },
    Answer {
        id: i64,
        refusal: Option<String>,
    },
    Taken(TakenMessage),
}

impl HostMessage {
    fn encode(self) -> Option<String> {
        let json = match self {
            HostMessage::State(state) => {
                let StateMessage {
                    revision,
                    device,
                    capabilities,
                    entries,
                    meta,
                    playback,
                    quality,
                    live,
                    reports_live,
                    tone,
                    sleep,
                    now,
                } = *state;
                let mut queue = Map::new();
                meta.write_to(&mut queue);
                let entries: Vec<Value> = entries.iter().map(|(id, item)| host_entry_json(*id, item)).collect();
                queue.insert("entries".into(), Value::Array(entries));
                let mut state = Map::new();
                state.insert("t".into(), Value::from(message_type::STATE));
                state.insert("rev".into(), Value::from(revision));
                state.insert("now".into(), Value::from(now));
                state.insert("caps".into(), RemoteCapability::to_json(capabilities));
                state.insert("device".into(), json!({"name": device.name, "kind": device.kind}));
                state.insert("queue".into(), Value::Object(queue));
                state.insert("playback".into(), playback.to_json());
                state.insert("quality".into(), quality.to_json());
                if reports_live {
                    state.insert("live".into(), live.map(|live| live.to_json()).unwrap_or(Value::Null));
                }
                state.insert("tone".into(), tone.to_json());
                state.insert("sleep".into(), sleep.map(WireSleep::to_json).unwrap_or(Value::Null));
                Value::Object(state)
            }
            HostMessage::Live(live) => {
                json!({"t": message_type::LIVE, "live": live.map(|live| live.to_json()).unwrap_or(Value::Null)})
            }
            HostMessage::Quality(quality) => json!({"t": message_type::QUALITY, "quality": quality.to_json()}),
            HostMessage::Tone(tone) => json!({"t": message_type::TONE, "tone": tone.to_json()}),
            HostMessage::Sleep(sleep) => {
                json!({"t": message_type::SLEEP, "sleep": sleep.map(WireSleep::to_json).unwrap_or(Value::Null)})
            }
            HostMessage::QueueDelta { revision, ops, meta } => {
                let mut queue = Map::new();
                meta.write_to(&mut queue);
                let mut delta = Map::new();
                delta.insert("t".into(), Value::from(message_type::QUEUE));
                delta.insert("rev".into(), Value::from(revision));
                delta.insert("queue".into(), Value::Object(queue));
                if !ops.is_empty() {
                    delta.insert("ops".into(), Value::Array(ops.iter().map(QueueOp::to_json).collect()));
                }
                Value::Object(delta)
            }
            HostMessage::PlaybackDelta { revision, playback } => {
                json!({"t": message_type::PLAYBACK, "rev": revision, "playback": playback.to_json()})
            }
            HostMessage::Pong { id, sent_at, now } => json!({
                "t": message_type::PONG,
                "id": id.unwrap_or(Value::Null),
                "t0": sent_at.unwrap_or(Value::Null),
                "now": now,
            }),
            HostMessage::Answer { id, refusal } => {
                let mut answer = Map::new();
                let kind = if refusal.is_none() { message_type::ACK } else { message_type::REFUSAL };
                answer.insert("t".into(), Value::from(kind));
                answer.insert("id".into(), Value::from(id));
                if let Some(reason) = refusal {
                    answer.insert("reason".into(), Value::from(reason));
                }
                Value::Object(answer)
            }
            HostMessage::Taken(TakenMessage { controller, playing_on }) => {
                let mut taken = Map::new();
                taken.insert("t".into(), Value::from(message_type::TAKEN));
                taken.insert("by".into(), controller.map_or(Value::Null, Value::from));
                if let Some(device) = playing_on {
                    taken.insert("on".into(), Value::from(device));
                }
                Value::Object(taken)
            }
        };
        Some(json.to_string())
    }
}
