//! The messages inside the sealed frames, as YMusicV4's `remote-play/README.md` specifies them. Every message is a
//! JSON object with a type "t"; a type or a field this build does not know is skipped.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::json::{self, JsonObject};

pub(crate) mod message_type {
    pub const HI: &str = "hi";
    pub const STATE: &str = "state";
    pub const QUEUE: &str = "queue";
    pub const PLAYBACK: &str = "playback";
    pub const PING: &str = "ping";
    pub const PONG: &str = "pong";
    pub const COMMAND: &str = "cmd";
    pub const ACK: &str = "ack";
    pub const REFUSAL: &str = "no";
    pub const SYNC: &str = "sync";
    pub const QUALITY: &str = "quality";
    pub const LIVE: &str = "live";
    pub const TONE: &str = "tone";
    pub const SLEEP: &str = "sleep";
    /// Another device controls the host, or the host plays on another itself (`on`), in place of the first `state`; or
    /// a newer connection of this device replaced this one, or the host started playing on another.
    pub const TAKEN: &str = "taken";
}

/// What a build can do beyond the first protocol, by stable wire names. Each end lists its own after the handshake
/// (a controller in its `hi`, a host in every `state`), and a feature is used only with a peer that lists it. A name
/// is never renamed or reused; one this build does not know is ignored.
pub struct RemoteCapability;

impl RemoteCapability {
    /// Reads a document that holds several messages (a JSON array).
    pub const BATCH: &str = "batch";
    /// A host that takes [`RemoteCommand::OFFER`].
    pub const OFFER: &str = "offer";
    /// A host that takes a [`RemoteCommand::MOVE`] of several entries at once.
    pub const MOVE_BLOCK: &str = "move-block";
    /// A host that takes [`RemoteCommand::VOLUME`] and reports its volume.
    pub const VOLUME: &str = "volume";
    /// A host that reports its own system volume ([`RemoteDeviceVolume`]) and takes [`RemoteCommand::DEVICE_VOLUME`].
    pub const DEVICE_VOLUME: &str = "device-volume";
    /// A host that reports its video qualities and takes [`RemoteCommand::QUALITY`].
    pub const QUALITY: &str = "quality";
    /// A host that follows live stations for a controller: it reports [`crate::RemoteLiveState`] and takes the
    /// `live…` commands.
    pub const LIVE: &str = "live";
    /// A host that reports its pitch, tone and sleep timer and takes [`RemoteCommand::PITCH`],
    /// [`RemoteCommand::TONE`], [`RemoteCommand::SLEEP`] and [`RemoteCommand::SLEEP_AFTER_CURRENT`].
    pub const SOUND: &str = "sound";

    pub(crate) const OF_HOST: [&str; 6] =
        [Self::BATCH, Self::OFFER, Self::MOVE_BLOCK, Self::VOLUME, Self::QUALITY, Self::SOUND];
    pub(crate) const OF_CONTROLLER: [&str; 1] = [Self::BATCH];

    /// The capabilities `message` lists; none when it lists none, as a build from before them does.
    pub(crate) fn of(message: &JsonObject) -> HashSet<String> {
        json::array(message, "caps").into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
    }

    pub(crate) fn to_json<'a>(capabilities: impl IntoIterator<Item = &'a str>) -> Value {
        Value::Array(capabilities.into_iter().map(Value::from).collect())
    }
}

/// The commands a controller sends, by their wire names.
pub struct RemoteCommand;

impl RemoteCommand {
    pub const PLAY: &str = "play";
    pub const PAUSE: &str = "pause";
    pub const STOP: &str = "stop";
    pub const SEEK: &str = "seek";
    pub const NEXT: &str = "next";
    pub const PREVIOUS: &str = "prev";
    pub const JUMP: &str = "jump";
    pub const LOOP: &str = "loop";
    pub const SHUFFLE: &str = "shuffle";
    pub const ADD: &str = "add";
    pub const REMOVE: &str = "remove";
    pub const MOVE: &str = "move";
    pub const SET_QUEUE: &str = "setQueue";
    /// [`Self::SET_QUEUE`] that the device takes only while it plays nothing itself.
    pub const OFFER: &str = "offer";
    pub const CLEAR: &str = "clear";
    pub const LOAD_MORE: &str = "loadMore";
    pub const VOLUME: &str = "volume";
    /// The device's own system volume, which the player's volume is a share of.
    pub const DEVICE_VOLUME: &str = "deviceVolume";
    pub const SPEED: &str = "speed";
    pub const QUALITY: &str = "quality";
    pub const PITCH: &str = "pitch";
    /// Any of the equalizer's bands, bass, virtualizer and preamp.
    pub const TONE: &str = "tone";
    /// Pauses after a time, or disarms both sleeps.
    pub const SLEEP: &str = "sleep";
    /// Pauses when the current song ends.
    pub const SLEEP_AFTER_CURRENT: &str = "sleepAfterCurrent";
    /// The device follows a live station, in sync.
    pub const LIVE_JOIN: &str = "liveJoin";
    /// The device goes back in sync with the station it follows.
    pub const LIVE_SYNC: &str = "liveSync";
    /// A song of a station plays on the device, out of sync.
    pub const LIVE_PICK: &str = "livePick";
}

/// Why a command was not carried out, by its wire name. A reason this build does not know is shown as
/// [`Self::FAILED`].
pub struct RemoteRefusalReason;

impl RemoteRefusalReason {
    /// The device's queue is its owner's (a followed voting room, or a station's for an edit), or its order or speed
    /// is.
    pub const LOCKED: &str = "locked";
    /// The entry named is no longer in the device's queue.
    pub const UNKNOWN_ENTRY: &str = "unknown_entry";
    /// The device does not know the command (an older build).
    pub const UNKNOWN_COMMAND: &str = "unknown_command";
    pub const BAD_REQUEST: &str = "bad_request";
    /// Nothing the device can play was in the command.
    pub const UNPLAYABLE: &str = "unplayable";
    pub const NOT_SEEKABLE: &str = "not_seekable";
    /// The device failed while carrying the command out.
    pub const FAILED: &str = "failed";
    /// The device plays a queue of its own and keeps it: an [`RemoteCommand::OFFER`] declined.
    pub const BUSY: &str = "busy";
    /// The device follows no station: [`RemoteCommand::LIVE_SYNC`] came after it left one.
    pub const NOT_LIVE: &str = "not_live";
    /// Never sent: an item that exists only on this device (a local file without a YouTube video).
    pub const LOCAL_ITEM: &str = "local_item";
    /// Never sent: no device is connected.
    pub const NOT_CONNECTED: &str = "not_connected";
}

pub(crate) mod status_name {
    pub const IDLE: &str = "idle";
    pub const LOADING: &str = "loading";
    pub const BUFFERING: &str = "buffering";
    pub const READY: &str = "ready";
    pub const ENDED: &str = "ended";
    pub const ERROR: &str = "error";
}

pub(crate) mod add_place {
    pub const END: &str = "end";
    pub const NEXT: &str = "next";
    pub const HEAD: &str = "head";
    pub const AFTER: &str = "after";
}

/// A host-only entry (a local file there) as the controller holds it: its uri is this prefix and the entry id.
pub const REMOTE_ENTRY_URI_PREFIX: &str = "remote-play:entry/";

/// The JVM player's `LoopMode`, by its wire name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RemoteLoopMode {
    #[default]
    None,
    One,
    All,
}

impl RemoteLoopMode {
    pub const ALL: [RemoteLoopMode; 3] = [RemoteLoopMode::None, RemoteLoopMode::One, RemoteLoopMode::All];

    pub fn wire(self) -> &'static str {
        match self {
            RemoteLoopMode::None => "none",
            RemoteLoopMode::One => "one",
            RemoteLoopMode::All => "all",
        }
    }

    pub(crate) fn of_wire(wire: Option<&str>) -> Option<RemoteLoopMode> {
        Self::ALL.into_iter().find(|mode| Some(mode.wire()) == wire)
    }
}

/// Where a queue came from (the JVM player's `QueueOrigin`), by its wire name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum QueueOrigin {
    #[default]
    Unknown,
    Library,
    Downloads,
    Single,
    Radio,
    Playlist,
    Resume,
    Link,
    File,
}

impl QueueOrigin {
    pub const ALL: [QueueOrigin; 9] = [
        QueueOrigin::Unknown,
        QueueOrigin::Library,
        QueueOrigin::Downloads,
        QueueOrigin::Single,
        QueueOrigin::Radio,
        QueueOrigin::Playlist,
        QueueOrigin::Resume,
        QueueOrigin::Link,
        QueueOrigin::File,
    ];

    pub fn wire(self) -> &'static str {
        match self {
            QueueOrigin::Unknown => "unknown",
            QueueOrigin::Library => "library",
            QueueOrigin::Downloads => "downloads",
            QueueOrigin::Single => "single",
            QueueOrigin::Radio => "radio",
            QueueOrigin::Playlist => "playlist",
            QueueOrigin::Resume => "resume",
            QueueOrigin::Link => "link",
            QueueOrigin::File => "file",
        }
    }

    pub fn of_wire(wire: Option<&str>) -> QueueOrigin {
        Self::ALL.into_iter().find(|origin| Some(origin.wire()) == wire).unwrap_or_default()
    }
}

/// A YouTube video (the JVM player's `PlayableItem.YtMedia`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RemoteYouTubeItem {
    pub video_id: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub thumbnail_url: Option<String>,
    /// The duration as its source wrote it ("3:45").
    pub duration: Option<String>,
    pub duration_ms: Option<i64>,
    pub live: bool,
    pub channel_url: Option<String>,
}

/// Anything else (the JVM player's `PlayableItem.LocalMedia`): a local file. `artist` is the line under the title.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RemoteLocalItem {
    pub uri: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub thumbnail_url: Option<String>,
    pub duration_ms: Option<i64>,
    /// The YouTube video it was downloaded from.
    pub video_id: Option<String>,
}

/// An item of a queue as remote play carries it.
#[derive(Debug, Clone, PartialEq)]
pub enum RemoteItem {
    YouTube(RemoteYouTubeItem),
    Local(RemoteLocalItem),
}

impl RemoteItem {
    /// An entry of the device's queue that only it can play: shown, jumped to, moved or removed, never sent back.
    pub fn is_remote_only(&self) -> bool {
        matches!(self, RemoteItem::Local(local) if local.uri.starts_with(REMOTE_ENTRY_URI_PREFIX) && local.video_id.is_none())
    }

    pub fn display_title(&self) -> String {
        match self {
            RemoteItem::YouTube(item) => item.title.clone().unwrap_or_else(|| item.video_id.clone()),
            RemoteItem::Local(item) => {
                item.title.clone().unwrap_or_else(|| item.uri.rsplit('/').next().unwrap_or_default().to_owned())
            }
        }
    }

    pub fn display_subtitle(&self) -> Option<&str> {
        match self {
            RemoteItem::YouTube(item) => item.artist.as_deref(),
            RemoteItem::Local(item) => item.artist.as_deref().filter(|artist| !artist.is_empty()),
        }
    }
}

/// A Float as the JVM app writes one: its shortest decimal.
pub(crate) fn float_json(value: f32) -> Value {
    value.to_string().parse::<f64>().map(Value::from).unwrap_or(Value::Null)
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WireError {
    pub code: String,
    pub can_retry: bool,
    pub user_message: Option<String>,
}

/// Playback as it crosses the wire. The play-head is not streamed: it was `position_ms` when the host's clock read
/// `at_ms`, and moves at `speed` while [`Self::advancing`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WirePlayback {
    pub status: String,
    pub playing: bool,
    pub position_ms: i64,
    pub at_ms: i64,
    pub speed: f32,
    pub duration_ms: Option<i64>,
    pub seekable: bool,
    pub live: bool,
    pub error: Option<WireError>,
    pub volume: f32,
    pub pitch: f32,
    pub device_volume: Option<RemoteDeviceVolume>,
}

impl Default for WirePlayback {
    fn default() -> Self {
        Self {
            status: status_name::IDLE.to_owned(),
            playing: false,
            position_ms: 0,
            at_ms: 0,
            speed: 1.0,
            duration_ms: None,
            seekable: false,
            live: false,
            error: None,
            volume: 1.0,
            pitch: 1.0,
            device_volume: None,
        }
    }
}

impl WirePlayback {
    pub fn advancing(&self) -> bool {
        self.status == status_name::READY && self.playing
    }

    /// The play-head when the host's clock reads `host_now_ms`.
    pub fn position_at(&self, host_now_ms: i64) -> i64 {
        if !self.advancing() {
            return self.position_ms;
        }
        let moved = self.position_ms + ((host_now_ms - self.at_ms).max(0) as f32 * self.speed) as i64;
        match self.duration_ms {
            Some(duration) => moved.min(duration),
            None => moved,
        }
    }

    /// Everything but the play-head: a change here is always sent.
    pub fn same_facts(&self, other: &WirePlayback) -> bool {
        WirePlayback { position_ms: 0, at_ms: 0, ..self.clone() }
            == WirePlayback { position_ms: 0, at_ms: 0, ..other.clone() }
    }

    pub fn to_json(&self) -> Value {
        let mut json = Map::new();
        json.insert("status".into(), Value::from(self.status.as_str()));
        json.insert("playing".into(), Value::from(self.playing));
        json.insert("pos".into(), Value::from(self.position_ms));
        json.insert("at".into(), Value::from(self.at_ms));
        json.insert("speed".into(), float_json(self.speed));
        if let Some(duration) = self.duration_ms {
            json.insert("duration".into(), Value::from(duration));
        }
        json.insert("seekable".into(), Value::from(self.seekable));
        json.insert("live".into(), Value::from(self.live));
        if let Some(failure) = &self.error {
            let mut error = Map::new();
            error.insert("code".into(), Value::from(failure.code.as_str()));
            error.insert("retry".into(), Value::from(failure.can_retry));
            if let Some(message) = &failure.user_message {
                error.insert("message".into(), Value::from(message.as_str()));
            }
            json.insert("error".into(), Value::Object(error));
        }
        json.insert("volume".into(), float_json(self.volume));
        json.insert("pitch".into(), float_json(self.pitch));
        if let Some(device) = self.device_volume {
            let mut volume = Map::new();
            volume.insert("value".into(), Value::from(device.value));
            volume.insert("max".into(), Value::from(device.max));
            json.insert("deviceVolume".into(), Value::Object(volume));
        }
        Value::Object(json)
    }

    pub fn of(json: &JsonObject) -> WirePlayback {
        WirePlayback {
            status: json::string(json, "status").unwrap_or_else(|| status_name::IDLE.to_owned()),
            playing: json::boolean(json, "playing").unwrap_or(false),
            position_ms: json::long(json, "pos").unwrap_or(0),
            at_ms: json::long(json, "at").unwrap_or(0),
            speed: json::double(json, "speed").map(|speed| speed as f32).unwrap_or(1.0),
            duration_ms: json::long(json, "duration"),
            seekable: json::boolean(json, "seekable").unwrap_or(false),
            live: json::boolean(json, "live").unwrap_or(false),
            error: json::object(json, "error").map(|failure| WireError {
                code: json::string(failure, "code").unwrap_or_default(),
                can_retry: json::boolean(failure, "retry").unwrap_or(false),
                user_message: json::string(failure, "message"),
            }),
            volume: json::double(json, "volume").map(|volume| (volume as f32).clamp(0.0, 1.0)).unwrap_or(1.0),
            pitch: json::double(json, "pitch").map(|pitch| pitch as f32).unwrap_or(1.0),
            device_volume: json::object(json, "deviceVolume").and_then(|device| {
                let max = json::long(device, "max").filter(|max| *max > 0)?;
                Some(RemoteDeviceVolume { value: json::long(device, "value")?.clamp(0, max), max })
            }),
        }
    }
}

/// A host's own system volume, 0..=`max`: what its player's volume is a share of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteDeviceVolume {
    pub value: i64,
    pub max: i64,
}

/// A device's equalizer (the JVM `WireTone`): `eq_db` the ten bands, `bass_db`, `virtualizer` and `preamp_db`;
/// `in_app` false while its system audio effects take over and bypass its own, which it keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RemoteTone {
    pub eq_db: [f32; RemoteTone::EQ_BANDS],
    pub bass_db: f32,
    pub virtualizer: f32,
    pub preamp_db: f32,
    pub in_app: bool,
}

impl Default for RemoteTone {
    fn default() -> Self {
        Self { eq_db: [0.0; Self::EQ_BANDS], bass_db: 0.0, virtualizer: 1.0, preamp_db: 0.0, in_app: true }
    }
}

impl RemoteTone {
    pub const EQ_BANDS: usize = 10;
    pub const GAIN_DB: std::ops::RangeInclusive<f64> = -12.0..=12.0;
    pub const VIRTUALIZER: std::ops::RangeInclusive<f64> = 0.0..=2.0;

    pub(crate) fn to_json(self) -> Value {
        let mut json = Map::new();
        json.insert("eq".into(), Value::Array(self.eq_db.iter().copied().map(float_json).collect()));
        json.insert("bass".into(), float_json(self.bass_db));
        json.insert("virtualizer".into(), float_json(self.virtualizer));
        json.insert("preamp".into(), float_json(self.preamp_db));
        json.insert("inApp".into(), Value::from(self.in_app));
        Value::Object(json)
    }

    pub(crate) fn of(json: Option<&JsonObject>) -> RemoteTone {
        let Some(json) = json else { return RemoteTone::default() };
        let bands = json::array(json, "eq");
        let band = |index: usize| bands.and_then(|bands| bands.get(index)).and_then(json::double_of);
        RemoteTone {
            eq_db: std::array::from_fn(|index| band(index).map(|db| db as f32).unwrap_or(0.0)),
            bass_db: json::double(json, "bass").map(|db| db as f32).unwrap_or(0.0),
            virtualizer: json::double(json, "virtualizer").map(|width| width as f32).unwrap_or(1.0),
            preamp_db: json::double(json, "preamp").map(|db| db as f32).unwrap_or(0.0),
            in_app: json::boolean(json, "inApp").unwrap_or(true),
        }
    }
}

/// An armed sleep as it crosses the wire: a timer with `remaining_ms` left when the host's clock read `at_ms`, or,
/// with `after_current`, the end of the current song. Not streamed: the time left counts down from those facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WireSleep {
    pub remaining_ms: Option<i64>,
    pub at_ms: i64,
    pub after_current: bool,
}

impl WireSleep {
    /// The longest timer a host takes: a day.
    pub const MAX_MS: i64 = 86_400_000;

    /// The time left when the host's clock reads `host_now_ms`; `None` for `after_current`.
    pub fn remaining_at(&self, host_now_ms: i64) -> Option<i64> {
        self.remaining_ms.map(|remaining| (remaining - (host_now_ms - self.at_ms).max(0)).max(0))
    }

    pub fn to_json(self) -> Value {
        match self.remaining_ms {
            Some(remaining) => json!({"ms": remaining, "at": self.at_ms}),
            None => json!({"afterCurrent": true}),
        }
    }

    pub fn of(json: Option<&JsonObject>) -> Option<WireSleep> {
        let json = json?;
        if let Some(remaining) = json::long(json, "ms") {
            return Some(WireSleep {
                remaining_ms: Some(remaining.max(0)),
                at_ms: json::long(json, "at").unwrap_or(0),
                after_current: false,
            });
        }
        (json::boolean(json, "afterCurrent") == Some(true)).then_some(WireSleep {
            remaining_ms: None,
            at_ms: 0,
            after_current: true,
        })
    }
}

/// `newer` taken into `older`, a waiting command of the same kind: each field `newer` carries replaces `older`'s, and
/// in a list of the same length `newer`'s nulls keep `older`'s entries.
pub(crate) fn merge_arguments(older: Map<String, Value>, newer: Map<String, Value>) -> Map<String, Value> {
    let mut merged = older;
    for (key, value) in newer {
        let value = match (value, merged.get(&key)) {
            (Value::Array(entries), Some(Value::Array(kept))) if entries.len() == kept.len() => Value::Array(
                entries
                    .into_iter()
                    .zip(kept)
                    .map(|(entry, kept)| if entry.is_null() { kept.clone() } else { entry })
                    .collect(),
            ),
            (value, _) => value,
        };
        merged.insert(key, value);
    }
    merged
}

/// One video quality a device offers: `quality` its id, `label` what the user sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteQualityOption {
    pub quality: String,
    pub label: String,
}

/// A device's video qualities for what it plays (the JVM player's `VideoQualityState`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteVideoQuality {
    pub options: Vec<RemoteQualityOption>,
    pub actual_quality: String,
    pub preferred_quality: String,
}

impl RemoteVideoQuality {
    pub const AUTO: &str = "auto";
    pub const AUDIO_ONLY: &str = "zero";

    pub fn default_state() -> Self {
        Self { options: Vec::new(), actual_quality: Self::AUTO.to_owned(), preferred_quality: Self::AUTO.to_owned() }
    }

    pub(crate) fn to_json(&self) -> Value {
        json!({
            "options": self.options.iter().map(|option| json!({"id": option.quality, "label": option.label})).collect::<Vec<_>>(),
            "actual": self.actual_quality,
            "preferred": self.preferred_quality,
        })
    }

    pub(crate) fn of(json: Option<&JsonObject>) -> Self {
        let Some(json) = json else { return Self::default_state() };
        let options = json::objects(json, "options")
            .filter_map(|option| {
                let id = json::string(option, "id").filter(|id| !id.is_empty())?;
                let label = json::string(option, "label").unwrap_or_else(|| id.clone());
                Some(RemoteQualityOption { quality: id, label })
            })
            .collect();
        Self {
            options,
            actual_quality: json::string(json, "actual").unwrap_or_else(|| Self::AUTO.to_owned()),
            preferred_quality: json::string(json, "preferred").unwrap_or_else(|| Self::AUTO.to_owned()),
        }
    }
}

impl Default for RemoteVideoQuality {
    fn default() -> Self {
        Self::default_state()
    }
}

/// The source side of a device's queue. `error_code` is set only for a failed page whose failure carries a code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WireMore {
    pub total: Option<i32>,
    pub has_more: bool,
    pub loading: bool,
    pub failed: bool,
    pub error_code: Option<String>,
}

/// The queue but its entries.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct WireQueueMeta {
    pub queue_id: Option<String>,
    pub current: Option<i64>,
    pub loop_mode: RemoteLoopMode,
    pub shuffle: bool,
    pub queue_locked: bool,
    pub order_locked: bool,
    pub rate_locked: bool,
    pub more: Option<WireMore>,
    pub origin: QueueOrigin,
}

impl WireQueueMeta {
    pub fn write_to(&self, json: &mut JsonObject) {
        json.insert("id".into(), self.queue_id.clone().map(Value::from).unwrap_or(Value::Null));
        json.insert("current".into(), self.current.map(Value::from).unwrap_or(Value::Null));
        json.insert("loop".into(), Value::from(self.loop_mode.wire()));
        json.insert("shuffle".into(), Value::from(self.shuffle));
        json.insert(
            "locked".into(),
            json!({"queue": self.queue_locked, "order": self.order_locked, "rate": self.rate_locked}),
        );
        let more = match &self.more {
            Some(state) => {
                let mut more = Map::new();
                more.insert("total".into(), state.total.map(Value::from).unwrap_or(Value::Null));
                more.insert("hasMore".into(), Value::from(state.has_more));
                more.insert("loading".into(), Value::from(state.loading));
                if state.failed {
                    more.insert("error".into(), json!({"code": state.error_code}));
                }
                Value::Object(more)
            }
            None => Value::Null,
        };
        json.insert("more".into(), more);
        json.insert("origin".into(), Value::from(self.origin.wire()));
    }

    pub fn of(json: &JsonObject) -> WireQueueMeta {
        let locked = json::object(json, "locked");
        let lock = |key: &str| locked.and_then(|locked| json::boolean(locked, key)).unwrap_or(false);
        WireQueueMeta {
            queue_id: json::string(json, "id"),
            current: json::long(json, "current"),
            loop_mode: RemoteLoopMode::of_wire(json::string(json, "loop").as_deref()).unwrap_or_default(),
            shuffle: json::boolean(json, "shuffle").unwrap_or(false),
            queue_locked: lock("queue"),
            order_locked: lock("order"),
            rate_locked: lock("rate"),
            more: json::object(json, "more").map(|state| {
                let failure = json::object(state, "error");
                WireMore {
                    total: json::int(state, "total"),
                    has_more: json::boolean(state, "hasMore").unwrap_or(false),
                    loading: json::boolean(state, "loading").unwrap_or(false),
                    failed: failure.is_some(),
                    error_code: failure.and_then(|failure| json::string(failure, "code")),
                }
            }),
            origin: QueueOrigin::of_wire(json::string(json, "origin").as_deref()),
        }
    }
}

fn is_network_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// `item` as the host describes it to a controller: a YouTube item in full, anything else as a display row.
pub(crate) fn host_entry_json(id: i64, item: &RemoteItem) -> Value {
    let mut json = Map::new();
    json.insert("id".into(), Value::from(id));
    match item {
        RemoteItem::YouTube(item) => write_youtube(&mut json, item),
        RemoteItem::Local(local) => {
            json.insert("kind".into(), Value::from("local"));
            json.insert("title".into(), Value::from(item.display_title()));
            if let Some(subtitle) = item.display_subtitle() {
                json.insert("subtitle".into(), Value::from(subtitle));
            }
            if let Some(thumb) = local.thumbnail_url.as_deref().filter(|url| is_network_url(url)) {
                json.insert("thumb".into(), Value::from(thumb));
            }
            if let Some(duration) = local.duration_ms {
                json.insert("durationMs".into(), Value::from(duration));
            }
            if let Some(video_id) = &local.video_id {
                json.insert("videoId".into(), Value::from(video_id.as_str()));
            }
        }
    }
    Value::Object(json)
}

/// `item` as a controller sends it for the host to play; `None` for one only this device can play.
pub(crate) fn command_entry_json(item: &RemoteItem) -> Option<Value> {
    let mut json = Map::new();
    match item {
        RemoteItem::YouTube(item) => write_youtube(&mut json, item),
        RemoteItem::Local(local) => {
            let video_id = local.video_id.clone()?;
            let item = RemoteYouTubeItem {
                video_id,
                title: local.title.clone(),
                artist: local.artist.clone(),
                thumbnail_url: local.thumbnail_url.clone().filter(|url| is_network_url(url)),
                duration_ms: local.duration_ms,
                ..RemoteYouTubeItem::default()
            };
            write_youtube(&mut json, &item);
        }
    }
    Some(Value::Object(json))
}

fn write_youtube(json: &mut JsonObject, item: &RemoteYouTubeItem) {
    json.insert("kind".into(), Value::from("yt"));
    json.insert("videoId".into(), Value::from(item.video_id.as_str()));
    let mut text = |key: &str, value: &Option<String>| {
        if let Some(value) = value {
            json.insert(key.into(), Value::from(value.as_str()));
        }
    };
    text("title", &item.title);
    text("artist", &item.artist);
    text("thumb", &item.thumbnail_url);
    text("duration", &item.duration);
    if let Some(duration) = item.duration_ms {
        json.insert("durationMs".into(), Value::from(duration));
    }
    if item.live {
        json.insert("live".into(), Value::from(true));
    }
    if let Some(channel) = &item.channel_url {
        json.insert("channelUrl".into(), Value::from(channel.as_str()));
    }
}

const MAX_VIDEO_ID_CHARS: usize = 64;

fn youtube_or_none(json: &JsonObject) -> Option<RemoteYouTubeItem> {
    if json::string(json, "kind").as_deref() != Some("yt") {
        return None;
    }
    let video_id = json::string(json, "videoId")
        .filter(|id| !id.trim().is_empty() && id.encode_utf16().count() <= MAX_VIDEO_ID_CHARS)?;
    Some(RemoteYouTubeItem {
        video_id,
        title: json::string(json, "title"),
        artist: json::string(json, "artist"),
        thumbnail_url: json::string(json, "thumb"),
        duration: json::string(json, "duration"),
        duration_ms: json::long(json, "durationMs"),
        live: json::boolean(json, "live").unwrap_or(false),
        channel_url: json::string(json, "channelUrl"),
    })
}

/// What the host plays for a command's entry; `None` for a kind it cannot play.
pub(crate) fn to_host_item(json: &JsonObject) -> Option<RemoteYouTubeItem> {
    youtube_or_none(json)
}

/// A host's entry as the controller holds it; `None` without an id. A kind this build does not know is a display row.
pub(crate) fn to_controller_entry(json: &JsonObject) -> Option<(i64, RemoteItem)> {
    let id = json::long(json, "id")?;
    let item = match youtube_or_none(json) {
        Some(item) => RemoteItem::YouTube(item),
        None => RemoteItem::Local(RemoteLocalItem {
            uri: format!("{REMOTE_ENTRY_URI_PREFIX}{id}"),
            title: json::string(json, "title"),
            artist: json::string(json, "subtitle"),
            thumbnail_url: json::string(json, "thumb"),
            duration_ms: json::long(json, "durationMs"),
            video_id: json::string(json, "videoId"),
        }),
    };
    Some((id, item))
}

/// A change to the entry list, in the order a controller applies them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum QueueOp {
    Remove(Vec<i64>),
    /// `id` now sits right after `after`; first when `None`.
    Move {
        id: i64,
        after: Option<i64>,
    },
    /// The entries, all of them, in a new order.
    Order(Vec<i64>),
    /// New entries right after `after`; first when `None`.
    Add {
        after: Option<i64>,
        ids: Vec<i64>,
        items: Vec<RemoteItem>,
    },
}

impl QueueOp {
    pub fn to_json(&self) -> Value {
        match self {
            QueueOp::Remove(ids) => json!({"op": "remove", "ids": ids}),
            QueueOp::Move { id, after } => json!({"op": "move", "id": id, "after": after}),
            QueueOp::Order(ids) => json!({"op": "order", "ids": ids}),
            QueueOp::Add { after, ids, items } => json!({
                "op": "add",
                "after": after,
                "entries": ids.iter().zip(items).map(|(id, item)| host_entry_json(*id, item)).collect::<Vec<_>>(),
            }),
        }
    }
}

/// The ops that turn the entry list `old` into `new` (`new_items` beside it): entries gone, then the survivors' new
/// order (one [`QueueOp::Move`] when a single entry moved, else [`QueueOp::Order`]), then runs of new entries.
pub(crate) fn diff_entries(old: &[i64], new: &[i64], new_items: impl Fn(usize) -> RemoteItem) -> Vec<QueueOp> {
    if old == new {
        return Vec::new();
    }
    let mut ops = Vec::new();
    let new_set: HashSet<i64> = new.iter().copied().collect();
    let old_set: HashSet<i64> = old.iter().copied().collect();
    let kept: Vec<i64> = old.iter().copied().filter(|id| new_set.contains(id)).collect();
    if kept.len() != old.len() {
        ops.push(QueueOp::Remove(old.iter().copied().filter(|id| !new_set.contains(id)).collect()));
    }
    let survivors: Vec<i64> = if kept.len() == new.len() {
        new.to_vec()
    } else {
        new.iter().copied().filter(|id| old_set.contains(id)).collect()
    };
    if kept != survivors {
        ops.push(reorder(&kept, &survivors));
    }
    let mut index = 0;
    while index < new.len() {
        if old_set.contains(&new[index]) {
            index += 1;
            continue;
        }
        let start = index;
        while index < new.len() && !old_set.contains(&new[index]) {
            index += 1;
        }
        let after = start.checked_sub(1).map(|before| new[before]);
        ops.push(QueueOp::Add {
            after,
            ids: new[start..index].to_vec(),
            items: (start..index).map(&new_items).collect(),
        });
    }
    ops
}

fn reorder(from: &[i64], to: &[i64]) -> QueueOp {
    let first = (0..from.len()).find(|&index| from[index] != to[index]).unwrap_or(0);
    let without = |list: &[i64], id: i64| list.iter().copied().filter(|other| *other != id).collect::<Vec<_>>();
    let up = to[first];
    if without(from, up) == without(to, up) {
        return QueueOp::Move { id: up, after: first.checked_sub(1).map(|before| to[before]) };
    }
    let down = from[first];
    if without(from, down) == without(to, down) {
        let at = to.iter().position(|id| *id == down).unwrap_or(0);
        return QueueOp::Move { id: down, after: at.checked_sub(1).map(|before| to[before]) };
    }
    QueueOp::Order(to.to_vec())
}

/// The controller's copy of the host's entries.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct RemoteEntries {
    pub ids: Vec<i64>,
    pub items: Vec<RemoteItem>,
}

impl RemoteEntries {
    /// This list after `ops`; `None` when an op names an entry this copy lacks or is one this build does not know.
    pub fn apply<'a>(&self, ops: impl IntoIterator<Item = &'a JsonObject>) -> Option<RemoteEntries> {
        let mut ids = self.ids.clone();
        let mut items = self.items.clone();
        for op in ops {
            match json::string(op, "op").as_deref() {
                Some("remove") => {
                    let gone: HashSet<i64> = json::longs(op, "ids")?.into_iter().collect();
                    let keep: Vec<usize> = (0..ids.len()).filter(|&index| !gone.contains(&ids[index])).collect();
                    if ids.len() - keep.len() != gone.len() {
                        return None;
                    }
                    ids = keep.iter().map(|&index| ids[index]).collect();
                    items = keep.iter().map(|&index| items[index].clone()).collect();
                }
                Some("move") => {
                    let id = json::long(op, "id")?;
                    let from = ids.iter().position(|other| *other == id)?;
                    let id = ids.remove(from);
                    let item = items.remove(from);
                    let at = insertion_index(&ids, op)?;
                    ids.insert(at, id);
                    items.insert(at, item);
                }
                Some("order") => {
                    let order = json::longs(op, "ids")?;
                    if order.len() != ids.len() {
                        return None;
                    }
                    let mut by_id: HashMap<i64, RemoteItem> = ids.iter().copied().zip(items.drain(..)).collect();
                    let ordered = order.iter().map(|id| by_id.remove(id)).collect::<Option<Vec<_>>>()?;
                    ids = order;
                    items = ordered;
                }
                Some("add") => {
                    let at = insertion_index(&ids, op)?;
                    let entries = json::objects(op, "entries").map(to_controller_entry).collect::<Option<Vec<_>>>()?;
                    let (new_ids, new_items): (Vec<i64>, Vec<RemoteItem>) = entries.into_iter().unzip();
                    ids.splice(at..at, new_ids);
                    items.splice(at..at, new_items);
                }
                _ => return None,
            }
        }
        Some(RemoteEntries { ids, items })
    }

    pub fn of<'a>(entries: impl IntoIterator<Item = &'a JsonObject>) -> RemoteEntries {
        let (ids, items) = entries.into_iter().filter_map(to_controller_entry).unzip();
        RemoteEntries { ids, items }
    }
}

fn insertion_index(ids: &[i64], op: &JsonObject) -> Option<usize> {
    match op.get("after") {
        None | Some(Value::Null) => Some(0),
        Some(after) => {
            let id = json::long_of(after)?;
            ids.iter().position(|other| *other == id).map(|index| index + 1)
        }
    }
}
