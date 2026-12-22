use std::collections::HashSet;

use serde_json::Value;

use crate::models::{
    self, JsonObject, YmixBadge, YmixMe, YmixPlay, array_or_none, int, int_or_none, long, long_or_none, object_or_none,
    string, string_or_none,
};

/// A video as a station's order lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixTrack {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration_ms: i64,
}

/// Whoever made a station, by nickname (another account's username never leaves the service); `badge` as in
/// [`YmixMe`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStationCreator {
    pub user_id: Option<i64>,
    pub nickname: String,
    pub badge: Option<YmixBadge>,
}

/// A playlist its creator made, played in a fixed looping order to everyone who joins, in sync, while
/// `on_air`. `id` is also its live room id and chat room id. `ver` goes up on every write to it but
/// `listeners` and `now`, which the live channel sends on their own: of two copies, the higher is newer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStation {
    /// `s` + a decimal number.
    pub id: String,
    pub title: String,
    /// ISO 3166-1 alpha-2; `None` for none.
    pub country: Option<String>,
    pub creator: YmixStationCreator,
    /// Listed and playing; off air, the running play finishes and nothing follows.
    pub on_air: bool,
    /// People in it now.
    pub listeners: i32,
    /// People who ever stayed in it 30 s.
    pub listened: i32,
    /// Accounts that like it now.
    pub likes: i32,
    pub now: Option<YmixPlay>,
    pub ver: i64,
}

impl YmixStation {
    /// Whether a live room id names a station (`s42`) rather than a room (`global`, a country).
    pub fn is_station_id(room_id: &str) -> bool {
        let bytes = room_id.as_bytes();
        bytes.len() > 1 && bytes[0] == b's' && bytes[1..].iter().all(u8::is_ascii_digit)
    }
}

/// The station list's orders, [`Self::wire`] the service's `sort`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YmixStationSort {
    /// Featured stations, then the most listened-to now, then the newest; a later page may repeat a station.
    Recommended,
    Listening,
    Popular,
    Liked,
    Newest,
}

impl YmixStationSort {
    pub const ALL: [YmixStationSort; 5] = [
        YmixStationSort::Recommended,
        YmixStationSort::Listening,
        YmixStationSort::Popular,
        YmixStationSort::Liked,
        YmixStationSort::Newest,
    ];

    pub fn wire(self) -> &'static str {
        match self {
            YmixStationSort::Recommended => "recommended",
            YmixStationSort::Listening => "listening",
            YmixStationSort::Popular => "popular",
            YmixStationSort::Liked => "liked",
            YmixStationSort::Newest => "newest",
        }
    }
}

/// Why a station is off air; `Other` is a reason this build doesn't know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YmixStationOffReason {
    /// It never went live.
    New,
    /// Its creator stopped it.
    Stopped,
    /// ymix took it off; it can't go live until ymix puts it back.
    Admin,
    /// No video of it could play.
    Unplayable,
    /// Nobody listened to it for 30 days; going live again brings it back.
    Idle,
    Other,
}

impl YmixStationOffReason {
    const KNOWN: [YmixStationOffReason; 5] = [
        YmixStationOffReason::New,
        YmixStationOffReason::Stopped,
        YmixStationOffReason::Admin,
        YmixStationOffReason::Unplayable,
        YmixStationOffReason::Idle,
    ];

    pub fn wire(self) -> &'static str {
        match self {
            YmixStationOffReason::New => "new",
            YmixStationOffReason::Stopped => "stopped",
            YmixStationOffReason::Admin => "admin",
            YmixStationOffReason::Unplayable => "unplayable",
            YmixStationOffReason::Idle => "idle",
            YmixStationOffReason::Other => "",
        }
    }

    pub fn of(wire: Option<&str>) -> Option<Self> {
        wire.map(|reason| {
            Self::KNOWN.into_iter().find(|known| known.wire() == reason).unwrap_or(YmixStationOffReason::Other)
        })
    }
}

/// The creator's view of their own `station`: `video_count` videos in its playlist, why it is off air (`off_reason`,
/// `None` on air), and the bought tickets going live would take now (`live_cost`: 1 while another of the account's
/// stations is on air, for a station that hasn't paid before; else 0. It changes as the others go on and off air).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixMyStation {
    pub station: YmixStation,
    pub video_count: i32,
    pub off_reason: Option<YmixStationOffReason>,
    pub live_cost: i32,
}

/// Every station of the account, on air first, and what going live would take for one not yet created (`live_cost`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixMyStations {
    pub stations: Vec<YmixMyStation>,
    pub live_cost: i32,
}

/// What the creator's app read about a video from YouTube, sent as an unverified claim; `live` a running or
/// upcoming broadcast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixVideoClaim {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration_ms: i64,
    pub live: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YmixStationVideoState {
    /// Not checked yet (or the check couldn't answer): it plays on the creator's claim.
    Unknown,
    Ok,
    /// It can't play anywhere: skipped.
    Unavailable,
    /// The check found it isn't music: skipped like `Unavailable`.
    NotMusic,
}

impl YmixStationVideoState {
    const KNOWN: [YmixStationVideoState; 4] = [
        YmixStationVideoState::Unknown,
        YmixStationVideoState::Ok,
        YmixStationVideoState::Unavailable,
        YmixStationVideoState::NotMusic,
    ];

    pub fn wire(self) -> &'static str {
        match self {
            YmixStationVideoState::Unknown => "unknown",
            YmixStationVideoState::Ok => "ok",
            YmixStationVideoState::Unavailable => "unavailable",
            YmixStationVideoState::NotMusic => "not_music",
        }
    }

    /// It counts toward the videos a station needs on air.
    pub fn playable(self) -> bool {
        !matches!(self, YmixStationVideoState::Unavailable | YmixStationVideoState::NotMusic)
    }
}

/// A row of the creator's playlist: `state` from the check when it last came up to play, and the countries
/// it can't play in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStationVideo {
    pub track: YmixTrack,
    pub state: YmixStationVideoState,
    pub blocked_in: Vec<String>,
}

/// A station's whole playlist in order, as its creator edits it. `pver` goes up on every change to it (a
/// video's state included), and a reorder must name the one it was made on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStationPlaylist {
    pub pver: i64,
    pub videos: Vec<YmixStationVideo>,
}

/// A creator's change to a station: a `title` left `None` stays; `country` sets it, `clear_country` takes it
/// off.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct YmixStationEdit {
    pub title: Option<String>,
    pub country: Option<String>,
    pub clear_country: bool,
}

/// A station's `title` and its playlist in order, without the videos it skips (unavailable, not music).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStationVideos {
    pub title: String,
    pub videos: Vec<YmixTrack>,
}

/// A station and whether the signed-in account likes it (false signed out).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStationDetail {
    pub station: YmixStation,
    pub liked: bool,
}

/// A station's likes after a like or unlike, and the account's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YmixStationLike {
    pub likes: i32,
    pub liked: bool,
}

/// A station gone live: the creator's view of it, and the account after the ticket it took, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStationLive {
    pub station: YmixMyStation,
    pub me: YmixMe,
}

/// A country with `on_air` stations on air.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStationCountry {
    pub country: String,
    pub on_air: i32,
}

/// The station list's countries, most stations first, and the caller's own (`yours`, `None` when unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStationCountries {
    pub yours: Option<String>,
    pub countries: Vec<YmixStationCountry>,
}

impl YmixStationCountries {
    /// The country the list opens on: `yours` when it has stations; `None` for all countries.
    pub fn opens_on(&self) -> Option<&str> {
        self.yours.as_deref().filter(|yours| self.countries.iter().any(|country| country.country == *yours))
    }
}

/// Search results: stations by title or creator, and stations holding a song by that title (`with_song`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStationSearch {
    pub stations: Vec<YmixStation>,
    pub with_song: Vec<YmixStation>,
}

impl YmixStationSearch {
    /// Every station found, once: those by title or creator first, then those holding a song.
    pub fn all(&self) -> Vec<&YmixStation> {
        let mut seen = HashSet::new();
        self.stations.iter().chain(&self.with_song).filter(|station| seen.insert(station.id.as_str())).collect()
    }
}

/// A `station` whose playlist holds songs a search matched: `video_ids`, the soonest to start there first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixStationSongs {
    pub station: YmixStation,
    pub video_ids: Vec<String>,
}

pub(crate) fn station_songs(object: &JsonObject) -> Result<YmixStationSongs, String> {
    Ok(YmixStationSongs {
        station: station(object_or_none(object, "station").ok_or("no station")?)?,
        video_ids: models::objects(object, "songs").map(|song| string(song, "videoId")).collect::<Result<_, _>>()?,
    })
}

pub(crate) fn track(object: &JsonObject) -> Result<YmixTrack, String> {
    Ok(YmixTrack {
        video_id: string(object, "videoId")?,
        title: string(object, "title")?,
        channel: string_or_none(object, "channel").unwrap_or_default(),
        duration_ms: long(object, "durationMs")?,
    })
}

pub(crate) fn station(object: &JsonObject) -> Result<YmixStation, String> {
    let creator = object_or_none(object, "creator").ok_or("no creator")?;
    Ok(YmixStation {
        id: string(object, "id")?,
        title: string(object, "title")?,
        country: string_or_none(object, "country"),
        creator: YmixStationCreator {
            user_id: long_or_none(creator, "userId"),
            nickname: string(creator, "nickname")?,
            badge: YmixBadge::of(string_or_none(creator, "badge").as_deref()),
        },
        on_air: models::boolean(object, "onAir")?,
        listeners: int_or_none(object, "listeners").unwrap_or(0),
        listened: int_or_none(object, "listened").unwrap_or(0),
        likes: int_or_none(object, "likes").unwrap_or(0),
        now: object_or_none(object, "now").map(models::play).transpose()?,
        ver: long(object, "ver")?,
    })
}

pub(crate) fn my_station(object: &JsonObject) -> Result<YmixMyStation, String> {
    Ok(YmixMyStation {
        station: station(object)?,
        video_count: int_or_none(object, "videoCount").unwrap_or(0),
        off_reason: YmixStationOffReason::of(string_or_none(object, "offReason").as_deref()),
        live_cost: int(object, "liveCost")?,
    })
}

pub(crate) fn station_video(object: &JsonObject) -> Result<YmixStationVideo, String> {
    let state = string_or_none(object, "state");
    Ok(YmixStationVideo {
        track: track(object)?,
        state: YmixStationVideoState::KNOWN
            .into_iter()
            .find(|known| Some(known.wire()) == state.as_deref())
            .unwrap_or(YmixStationVideoState::Unknown),
        blocked_in: strings(array_or_none(object, "blockedIn")).unwrap_or_default(),
    })
}

/// An array's string elements, the rest left out.
pub(crate) fn strings(array: Option<&Vec<Value>>) -> Option<Vec<String>> {
    array.map(|array| array.iter().filter_map(Value::as_str).map(str::to_owned).collect())
}

/// A page cursor, a JSON string or number, as the next call sends it back.
pub(crate) fn cursor_or_none(object: &JsonObject, key: &str) -> Option<String> {
    match object.get(key)? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

/// The joined station's playlist in its own order, without the videos it skips; `pver` goes up as it changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixPlaylist {
    pub pver: i64,
    pub items: Vec<YmixTrack>,
}

/// A `playlist` frame's (or `state.playlist`'s) `{pver, items}`.
pub(crate) fn playlist(object: &JsonObject) -> Result<YmixPlaylist, String> {
    Ok(YmixPlaylist {
        pver: long(object, "pver")?,
        items: array_or_none(object, "items")
            .ok_or("no items")?
            .iter()
            .map(|item| track(item.as_object().ok_or("playlist item not an object")?))
            .collect::<Result<_, _>>()?,
    })
}
