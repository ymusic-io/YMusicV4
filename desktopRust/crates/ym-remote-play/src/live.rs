use serde_json::{Map, Value};

use crate::json::{self, JsonObject};

/// A failure of a device's player as remote play reports it (the JVM `PlayerError` but its developer message): the
/// code the user is shown, and whether a retry may help.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemotePlayerError {
    pub code: String,
    pub user_message: Option<String>,
    pub can_retry: bool,
}

/// The live station a host's player follows, as the host reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLiveState {
    /// The station's id.
    pub room: String,
    /// The host goes its own way through the station's playlist, off everyone's.
    pub out_of_sync: bool,
    /// The station's play the host's player is on; `None` on a song that is not one.
    pub play: Option<RemoteLivePlay>,
    /// The station's play the host failed on, until the station plays a later one.
    pub failure: Option<RemoteLiveFailure>,
}

/// A station's play with the trim the host skips: `starts_at` is the station's clock, epoch ms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLivePlay {
    pub video_id: String,
    pub seq: i64,
    pub starts_at: i64,
    pub duration_ms: i64,
    pub skip_start_ms: i64,
    pub skip_end_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLiveFailure {
    pub seq: i64,
    pub error: RemotePlayerError,
}

/// A song of a station's playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLiveTrack {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration_ms: i64,
}

/// A host's own live mode, as [`crate::RemoteHost`] reports it and steers it for a controller. Everything is called on
/// the player's thread.
pub trait RemoteLiveHost {
    /// The station followed; `None` while none is.
    fn state(&self) -> Option<RemoteLiveState>;

    /// Follows station `room` from its live position, in sync; false when `room` is not a station.
    fn join(&mut self, room: &str) -> bool;

    /// Back to the followed station's live song, in sync.
    fn sync(&mut self);

    /// `track` of station `room` plays here from its start, out of sync; false when `room` is not a station.
    fn pick(&mut self, room: &str, track: RemoteLiveTrack) -> bool;

    /// A seek while a station is followed, which leaves sync; false when live mode did not take it.
    fn seek_to(&mut self, position_ms: i64) -> bool;

    /// As [`Self::seek_to`], for the next song.
    fn skip_next(&mut self) -> bool;

    /// As [`Self::seek_to`], for the previous song.
    fn skip_prev(&mut self) -> bool;

    /// As [`Self::seek_to`], for a jump to the queue's item `index`; the live song is back in sync.
    fn play_at(&mut self, index: usize) -> bool;
}

impl RemoteLiveState {
    pub(crate) fn to_json(&self) -> Value {
        let mut json = Map::new();
        json.insert("room".into(), Value::from(self.room.as_str()));
        json.insert("outOfSync".into(), Value::from(self.out_of_sync));
        if let Some(play) = &self.play {
            json.insert(
                "play".into(),
                serde_json::json!({
                    "videoId": play.video_id,
                    "seq": play.seq,
                    "startsAt": play.starts_at,
                    "duration": play.duration_ms,
                    "skipStart": play.skip_start_ms,
                    "skipEnd": play.skip_end_ms,
                }),
            );
        }
        if let Some(failure) = &self.failure {
            let mut failed = Map::new();
            failed.insert("seq".into(), Value::from(failure.seq));
            failed.insert("code".into(), Value::from(failure.error.code.as_str()));
            failed.insert("retry".into(), Value::from(failure.error.can_retry));
            if let Some(message) = &failure.error.user_message {
                failed.insert("message".into(), Value::from(message.as_str()));
            }
            json.insert("failure".into(), Value::Object(failed));
        }
        Value::Object(json)
    }
}

/// `None` for no station: an absent or null object, or one without a room.
pub(crate) fn live_of(json: Option<&JsonObject>) -> Option<RemoteLiveState> {
    let json = json?;
    let room = json::string(json, "room").filter(|room| !room.is_empty())?;
    let play = json::object(json, "play").and_then(|play| {
        Some(RemoteLivePlay {
            video_id: json::string(play, "videoId")?,
            seq: json::long(play, "seq")?,
            starts_at: json::long(play, "startsAt").unwrap_or(0),
            duration_ms: json::long(play, "duration").unwrap_or(0),
            skip_start_ms: json::long(play, "skipStart").unwrap_or(0),
            skip_end_ms: json::long(play, "skipEnd").unwrap_or(0),
        })
    });
    let failure = json::object(json, "failure").and_then(|failure| {
        Some(RemoteLiveFailure {
            seq: json::long(failure, "seq")?,
            error: RemotePlayerError {
                code: json::string(failure, "code").unwrap_or_default(),
                user_message: json::string(failure, "message"),
                can_retry: json::boolean(failure, "retry").unwrap_or(false),
            },
        })
    });
    Some(RemoteLiveState { room, out_of_sync: json::boolean(json, "outOfSync").unwrap_or(false), play, failure })
}
