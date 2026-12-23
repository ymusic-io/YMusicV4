use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::sync::oneshot;
use ym_common::log::Logger;

use crate::byte_pipe::BytePipe;
use crate::error::{PipeError, PipeResult};
use crate::identity::{RemoteDeviceIdentity, RemoteTransport, monotonic_ms, remote_device_name};
use crate::json::{self, JsonObject};
use crate::live::live_of;
use crate::outbox::Outbox;
use crate::player::RemotePlayer;
use crate::protocol::{
    RemoteCapability, RemoteCommand, RemoteEntries, RemoteRefusalReason, RemoteTone, RemoteVideoQuality, WirePlayback,
    WireQueueMeta, WireSleep, merge_arguments, message_type,
};
use crate::relay::BYTES_PER_SECOND;
use crate::secure_channel::{MAX_MESSAGE_BYTES, Role, SecureChannel, messages_of};

pub(crate) const PING_INTERVAL: Duration = Duration::from_secs(10);
pub(crate) const SILENCE_MS: i64 = 25_000;
/// How long the host's first `state` may take once the `hi` is out: the largest document a peer accepts at the relay
/// budget's byte rate, so a queue of any length gets through the relay.
pub(crate) const FIRST_STATE_TIMEOUT: Duration =
    Duration::from_millis((MAX_MESSAGE_BYTES as u64) * 1_000 / (BYTES_PER_SECOND as u64));
/// Commands a dragged slider makes many of: one is on its way at a time and only the newest of each field made
/// meanwhile follows it, so a drag costs the relay's frame allowance a few frames, not hundreds.
const LATEST_WINS: [&str; 6] = [
    RemoteCommand::SEEK,
    RemoteCommand::VOLUME,
    RemoteCommand::SPEED,
    RemoteCommand::PITCH,
    RemoteCommand::TONE,
    RemoteCommand::DEVICE_VOLUME,
];
/// Few enough that the host's answers to one document never outrun its own writer.
const MAX_BATCH: usize = 16;
const MAX_UNKNOWN_TYPES: usize = 16;
const CLOCK_BURST: usize = 3;
const CLOCK_BURST_GAP: Duration = Duration::from_millis(250);

/// A command's answer: the refusal's reason, or `None` once the host carried it out.
pub(crate) type Answer = oneshot::Sender<Option<String>>;

struct Command {
    name: &'static str,
    arguments: Map<String, Value>,
    answer: Option<Answer>,
}

enum Outgoing {
    Command(Command),
    /// A message that needs nothing more: a `sync`.
    Ready(String),
    Ping(i64),
    /// A command of a kind that has waiting ones was answered: those may go now.
    Release,
}

#[derive(Default)]
struct Pending {
    sent: HashMap<i64, Command>,
    /// Each [`LATEST_WINS`] kind's commands made while one of it is unanswered, merged, in the order last made.
    waiting: Vec<Command>,
    last_command_id: i64,
}

impl Pending {
    fn unanswered(&self, name: &str) -> bool {
        self.sent.values().any(|sent| sent.name == name)
    }

    /// `command` gets its id and waits for its answer.
    fn numbered(&mut self, command: Command) -> String {
        self.last_command_id += 1;
        let id = self.last_command_id;
        let message = command_message(id, &command);
        self.sent.insert(id, command);
        message
    }

    /// The waiting commands whose kind has none unanswered, or `all` of them, in the order made.
    fn send_waiting(&mut self, all: bool) -> Vec<String> {
        let mut messages = Vec::new();
        let mut index = 0;
        while index < self.waiting.len() {
            if all || !self.unanswered(self.waiting[index].name) {
                let command = self.waiting.remove(index);
                messages.push(self.numbered(command));
            } else {
                index += 1;
            }
        }
        messages
    }
}

/// What [`Handshake::first_state`] read before its session runs: the host's first `state`, what came in one
/// document with it after it, and when.
struct First {
    state: JsonObject,
    deltas: Vec<JsonObject>,
    at: i64,
}

/// One connection of this device, as the controller, to a host: made by [`Self::handshake`] (hello, this device's
/// first sealed message) and [`Handshake::first_state`] (the host's first `state`), then [`Self::run`] feeds a
/// [`RemotePlayer`] from it and sends its commands.
pub(crate) struct ControllerSession {
    channel: SecureChannel,
    pub transport: RemoteTransport,
    log: Logger,
    first: Mutex<Option<First>>,
    /// Everything this end sends after its `hi`, for its one writer: the reader and the pinger never wait on the pipe.
    outbox: Outbox<Outgoing>,
    pending: Mutex<Pending>,
    last_heard_at: AtomicI64,
    /// What the host said it can do, in its first `state`.
    pub capabilities: HashSet<String>,
}

/// What only the session's reader touches.
struct Reading {
    revision: i64,
    entries: RemoteEntries,
    /// A delta was missed: the ones that follow are skipped until the `state` asked for arrives.
    awaiting_state: bool,
    clock: ClockOffset,
    /// Message types of the host this build does not know, each logged once.
    unknown_types: HashSet<Option<String>>,
}

impl ControllerSession {
    /// Queues `name` for the host. A refusal comes back through the player's refusals; `answer`, when given,
    /// completes with the refusal's reason, or `None` once the host carried the command out.
    pub fn command(&self, name: &'static str, arguments: Map<String, Value>, answer: Option<Answer>) {
        let _ = self.outbox.try_send(Outgoing::Command(Command { name, arguments, answer }));
    }

    pub fn close(&self) {
        self.channel.close();
    }

    /// Runs until the host ends the connection; fails when it breaks or falls silent, with [`PipeError::Taken`] when a
    /// newer connection of this device's id replaced this one or the host started playing on another device.
    pub async fn run(self: &Arc<Self>, player: &RemotePlayer) -> PipeResult<()> {
        let ended = self.serve(player).await;
        self.channel.close();
        player.on_disconnected(self);
        ended
    }

    async fn serve(self: &Arc<Self>, player: &RemotePlayer) -> PipeResult<()> {
        let mut reading = Reading {
            revision: 0,
            entries: RemoteEntries::default(),
            awaiting_state: false,
            clock: ClockOffset::default(),
            unknown_types: HashSet::new(),
        };
        if let Some(first) = self.first.lock().unwrap().take() {
            self.apply_state(&mut reading, player, &first.state, first.at);
            for message in &first.deltas {
                self.handle(&mut reading, player, message, first.at)?;
            }
        }
        let batch = if self.capabilities.contains(RemoteCapability::BATCH) { MAX_BATCH } else { 1 };
        let writer = self.channel.send_all(&self.outbox, batch, |item| self.encode(item));
        let pinger = async {
            let mut id = 0;
            for _ in 0..CLOCK_BURST {
                id += 1;
                let _ = self.outbox.try_send(Outgoing::Ping(id));
                tokio::time::sleep(CLOCK_BURST_GAP).await;
            }
            loop {
                tokio::time::sleep(PING_INTERVAL).await;
                if monotonic_ms() - self.last_heard_at.load(Ordering::Acquire) > SILENCE_MS {
                    let silent = format!("the device has been silent for {SILENCE_MS} ms");
                    return Err::<(), _>(PipeError::Io(std::io::Error::new(std::io::ErrorKind::TimedOut, silent)));
                }
                id += 1;
                let _ = self.outbox.try_send(Outgoing::Ping(id));
            }
        };
        let reader = async {
            while let Some(document) = self.channel.receive().await? {
                let now = monotonic_ms();
                self.last_heard_at.store(now, Ordering::Release);
                let messages = match messages_of(&document) {
                    Ok(messages) => messages,
                    Err(error) => {
                        self.log.warn("remote play: a message is not JSON", Some(&error));
                        continue;
                    }
                };
                for message in &messages {
                    self.handle(&mut reading, player, message, now)?;
                }
            }
            Ok(())
        };
        tokio::select! {
            ended = reader => ended,
            ended = writer => ended,
            ended = pinger => ended,
        }
    }

    /// What the writer sends for `item`, in order: nothing for a command that waits behind one of its kind
    /// ([`LATEST_WINS`]), merged into the one already waiting ([`merge_arguments`]). Any other command first sends
    /// what waits, so nothing overtakes a command made before it.
    fn encode(&self, item: Outgoing) -> Vec<String> {
        match item {
            Outgoing::Ready(message) => vec![message],
            Outgoing::Ping(id) => vec![json!({"t": message_type::PING, "id": id, "t0": monotonic_ms()}).to_string()],
            Outgoing::Release => self.pending.lock().unwrap().send_waiting(false),
            Outgoing::Command(command) => {
                let mut pending = self.pending.lock().unwrap();
                if LATEST_WINS.contains(&command.name) {
                    let held = pending.waiting.iter().position(|held| held.name == command.name);
                    let merged = match held.map(|index| pending.waiting.remove(index)) {
                        Some(held) => Command {
                            name: command.name,
                            arguments: merge_arguments(held.arguments, command.arguments),
                            answer: command.answer,
                        },
                        None => command,
                    };
                    if pending.unanswered(merged.name) {
                        pending.waiting.push(merged);
                        return Vec::new();
                    }
                    return vec![pending.numbered(merged)];
                }
                let mut messages = pending.send_waiting(true);
                messages.push(pending.numbered(command));
                messages
            }
        }
    }

    fn handle(
        self: &Arc<Self>,
        reading: &mut Reading,
        player: &RemotePlayer,
        message: &JsonObject,
        now: i64,
    ) -> PipeResult<()> {
        let kind = json::string(message, "t");
        match kind.as_deref() {
            Some(message_type::STATE) => self.apply_state(reading, player, message, now),
            Some(message_type::QUEUE) => {
                if self.next_revision(reading, message) {
                    let meta = json::object(message, "queue");
                    let next = reading.entries.apply(json::objects(message, "ops"));
                    match (meta, next) {
                        (Some(meta), Some(next)) => {
                            reading.entries = next.clone();
                            player.on_queue(next, WireQueueMeta::of(meta));
                        }
                        _ => {
                            self.log.warn("remote play: a queue delta does not apply, asking for the state", None);
                            self.resync(reading);
                        }
                    }
                }
            }
            Some(message_type::PLAYBACK) => {
                if self.next_revision(reading, message)
                    && let Some(playback) = json::object(message, "playback")
                {
                    player.on_playback(WirePlayback::of(playback));
                }
            }
            Some(message_type::QUALITY) => player.on_quality(RemoteVideoQuality::of(json::object(message, "quality"))),
            Some(message_type::LIVE) => player.on_live(live_of(json::object(message, "live"))),
            Some(message_type::TONE) => player.on_tone(RemoteTone::of(json::object(message, "tone"))),
            Some(message_type::SLEEP) => player.on_sleep(WireSleep::of(json::object(message, "sleep"))),
            Some(message_type::PONG) => {
                let (Some(sent_at), Some(host_now)) = (json::long(message, "t0"), json::long(message, "now")) else {
                    return Ok(());
                };
                reading.clock.sample(host_now, sent_at, now);
                player.on_clock(reading.clock.offset_ms());
            }
            Some(message_type::ACK) => {
                let Some(id) = json::long(message, "id") else { return Ok(()) };
                if let Some(answer) = self.answered(id).and_then(|command| command.answer) {
                    let _ = answer.send(None);
                }
            }
            Some(message_type::TAKEN) => return Err(taken_by(message)),
            Some(message_type::REFUSAL) => {
                let Some(id) = json::long(message, "id") else { return Ok(()) };
                let Some(command) = self.answered(id) else { return Ok(()) };
                let reason = json::string(message, "reason").unwrap_or_else(|| RemoteRefusalReason::FAILED.to_owned());
                if let Some(answer) = command.answer {
                    let _ = answer.send(Some(reason.clone()));
                }
                player.on_refused(command.name, &reason);
            }
            _ => {
                if reading.unknown_types.len() < MAX_UNKNOWN_TYPES && reading.unknown_types.insert(kind.clone()) {
                    self.log.info(&format!(
                        "remote play: skipping the device's message of a type this build does not know: {}",
                        kind.as_deref().unwrap_or("null")
                    ));
                }
            }
        }
        Ok(())
    }

    /// The command `id` answers; one of its kind that waited behind it goes next ([`Outgoing::Release`]).
    fn answered(&self, id: i64) -> Option<Command> {
        let mut pending = self.pending.lock().unwrap();
        let done = pending.sent.remove(&id)?;
        if pending.waiting.iter().any(|held| held.name == done.name) {
            let _ = self.outbox.try_send(Outgoing::Release);
        }
        Some(done)
    }

    /// Whether `delta` is the one after the last applied; a gap asks for the state again.
    fn next_revision(&self, reading: &mut Reading, delta: &JsonObject) -> bool {
        if reading.awaiting_state {
            return false;
        }
        let revision = json::long(delta, "rev");
        if revision == Some(reading.revision + 1) {
            reading.revision += 1;
            return true;
        }
        let shown = revision.map(|revision| revision.to_string()).unwrap_or_else(|| "null".to_owned());
        self.log.warn(&format!("remote play: delta {shown} after {}, asking for the state", reading.revision), None);
        self.resync(reading);
        false
    }

    fn resync(&self, reading: &mut Reading) {
        reading.awaiting_state = true;
        let _ = self.outbox.try_send(Outgoing::Ready(json!({"t": message_type::SYNC}).to_string()));
    }

    fn apply_state(
        self: &Arc<Self>,
        reading: &mut Reading,
        player: &RemotePlayer,
        state: &JsonObject,
        received_at: i64,
    ) {
        reading.awaiting_state = false;
        reading.revision = json::long(state, "rev").unwrap_or(0);
        let empty = JsonObject::new();
        let queue = json::object(state, "queue").unwrap_or(&empty);
        reading.entries = RemoteEntries::of(json::objects(queue, "entries"));
        if let Some(now) = json::long(state, "now") {
            reading.clock.seed(now - received_at);
        }
        let device = json::object(state, "device");
        let field = |key: &str| device.and_then(|device| json::string(device, key)).unwrap_or_default();
        player.on_state(
            self.clone(),
            RemoteDeviceIdentity { name: field("name"), kind: field("kind") },
            reading.entries.clone(),
            WireQueueMeta::of(queue),
            json::object(state, "playback").map(WirePlayback::of).unwrap_or_default(),
            reading.clock.offset_ms(),
            self.capabilities.clone(),
            RemoteTone::of(json::object(state, "tone")),
            WireSleep::of(json::object(state, "sleep")),
        );
        player.on_quality(RemoteVideoQuality::of(json::object(state, "quality")));
        player.on_live(live_of(json::object(state, "live")));
    }

    /// The controller's handshake over `pipe`: hello, then a sealed `hi` naming this device (`name`, `id`). The caller
    /// bounds the wait and closes `pipe` when it fails.
    pub async fn handshake(
        pipe: Arc<dyn BytePipe>,
        key: &[u8],
        name: Option<String>,
        id: Option<String>,
    ) -> PipeResult<Handshake> {
        let channel = SecureChannel::open(pipe, key, Role::Controller).await?;
        let hi = json!({
            "t": message_type::HI,
            "name": name,
            "id": id,
            "caps": RemoteCapability::to_json(RemoteCapability::OF_CONTROLLER),
        });
        channel.send(&hi.to_string()).await?;
        Ok(Handshake { channel })
    }
}

/// A connection whose hellos and `hi` are through, before the host's first `state`.
pub(crate) struct Handshake {
    channel: SecureChannel,
}

impl Handshake {
    /// The session, once the host's first `state` came, which proves the host holds the key. [`PipeError::Taken`] when
    /// another device controls the host or the host plays on another. The caller bounds the wait
    /// ([`FIRST_STATE_TIMEOUT`]) and closes the pipe when it fails.
    pub async fn first_state(self, transport: RemoteTransport, log: Logger) -> PipeResult<Arc<ControllerSession>> {
        let channel = self.channel;
        loop {
            let Some(document) = channel.receive().await? else {
                return Err(PipeError::protocol("closed before the first state"));
            };
            let messages = messages_of(&document)
                .map_err(|error| PipeError::protocol(format!("the host's first message is not JSON: {error}")))?;
            let Some(index) =
                messages.iter().position(|message| json::string(message, "t").as_deref() == Some(message_type::STATE))
            else {
                if let Some(taken) =
                    messages.iter().find(|message| json::string(message, "t").as_deref() == Some(message_type::TAKEN))
                {
                    return Err(taken_by(taken));
                }
                continue;
            };
            let mut messages = messages;
            let deltas = messages.split_off(index + 1);
            let state = messages.pop().unwrap_or_default();
            let at = monotonic_ms();
            return Ok(Arc::new(ControllerSession {
                channel,
                transport,
                log,
                capabilities: RemoteCapability::of(&state),
                first: Mutex::new(Some(First { state, deltas, at })),
                outbox: Outbox::new(None),
                pending: Mutex::new(Pending::default()),
                last_heard_at: AtomicI64::new(at),
            }));
        }
    }
}

fn taken_by(taken: &JsonObject) -> PipeError {
    PipeError::Taken { controller: device_name(taken, "by"), playing_on: device_name(taken, "on") }
}

fn device_name(message: &JsonObject, key: &str) -> Option<String> {
    json::string(message, key).map(|name| remote_device_name(&name, "")).filter(|name| !name.is_empty())
}

fn command_message(id: i64, command: &Command) -> String {
    let mut message = Map::new();
    message.insert("t".into(), Value::from(message_type::COMMAND));
    message.insert("id".into(), Value::from(id));
    message.insert("c".into(), Value::from(command.name));
    for (key, value) in &command.arguments {
        message.insert(key.clone(), value.clone());
    }
    Value::Object(message).to_string()
}

const KEPT: usize = 6;
const JUMP_MS: i64 = 500;

/// The host's clock minus this device's, from ping round trips: each `pong` is a sample, and the offset is that of
/// the quickest round trip among the last [`KEPT`]. A sample far from it means one clock stood still (this device
/// slept) and starts over.
#[derive(Default)]
pub(crate) struct ClockOffset {
    samples: Vec<(i64, i64)>,
    seed_ms: i64,
}

impl ClockOffset {
    fn best(&self) -> Option<(i64, i64)> {
        self.samples.iter().copied().min_by_key(|(_, round_trip)| *round_trip)
    }

    pub fn offset_ms(&self) -> i64 {
        self.best().map(|(offset, _)| offset).unwrap_or(self.seed_ms)
    }

    /// What the first `state` suggests, late by its one-way trip; used until the first sample.
    pub fn seed(&mut self, offset_ms: i64) {
        self.seed_ms = offset_ms;
    }

    pub fn sample(&mut self, host_now_ms: i64, sent_at_ms: i64, received_at_ms: i64) {
        let round_trip = (received_at_ms - sent_at_ms).max(0);
        let offset = host_now_ms + round_trip / 2 - received_at_ms;
        if let Some((best_offset, best_round_trip)) = self.best()
            && (offset - best_offset).abs() > JUMP_MS.max(best_round_trip + round_trip)
        {
            self.samples.clear();
        }
        self.samples.push((offset, round_trip));
        if self.samples.len() > KEPT {
            self.samples.remove(0);
        }
    }
}
