use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt;
use std::marker::PhantomData;

use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

pub(crate) type JsonObject = Map<String, Value>;

pub const GLOBAL_ROOM: &str = "global";

/// A track that has played, plays now, or plays next. `score` is the votes it won with; `None` for a
/// fallback pick. `duration_ms` is the whole media; the room plays it without its first
/// `skip_start_ms` and last `skip_end_ms` (a non-music intro or outro), so it lasts
/// [`Self::playable_ms`] from `starts_at` to [`Self::ends_at`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixPlay {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration_ms: i64,
    pub seq: i64,
    /// Server clock, epoch ms.
    pub starts_at: i64,
    pub score: Option<i32>,
    pub skip_start_ms: i64,
    pub skip_end_ms: i64,
}

impl YmixPlay {
    pub fn playable_ms(&self) -> i64 {
        (self.duration_ms - self.skip_start_ms - self.skip_end_ms).max(0)
    }

    /// Where the room's play of the media ends: the skipped outro's start.
    pub fn media_end_ms(&self) -> i64 {
        self.duration_ms - self.skip_end_ms
    }

    /// Server clock, epoch ms.
    pub fn ends_at(&self) -> i64 {
        self.starts_at + self.playable_ms()
    }
}

/// A video in the running for the next play, in the chart's order ([`chart_order`]): `score` down,
/// then `at` (the last vote) down, then `video_id`. `ver` goes up on every write to it; a copy with a
/// lower one is older.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixCandidate {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration_ms: i64,
    pub score: i32,
    pub at: i64,
    pub ver: i64,
}

/// The chart's order, the same on the service and every client (the JVM `YmixChartOrder`).
pub fn chart_order(left: &YmixCandidate, right: &YmixCandidate) -> Ordering {
    right.score.cmp(&left.score).then(right.at.cmp(&left.at)).then_with(|| left.video_id.cmp(&right.video_id))
}

/// A song the room follows outside the chart for this client (`watch`): its numbers, `score` 0 when
/// it has no votes. `cooldown_until` is `None` while it can be voted for (server clock). `known` false:
/// the service lacks fresh metadata for it, so a vote carries a claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YmixWatched {
    pub score: i32,
    pub ver: i64,
    pub cooldown_until: Option<i64>,
    pub known: bool,
}

/// A donor badge (the JVM `YmixBadge`). What each takes is the service's own and never reaches the
/// app; a name this build doesn't know reads as none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum YmixBadge {
    Silver,
    Gold,
    Platinum,
    Diamond,
    Crown,
}

impl YmixBadge {
    pub const ALL: [YmixBadge; 5] =
        [YmixBadge::Silver, YmixBadge::Gold, YmixBadge::Platinum, YmixBadge::Diamond, YmixBadge::Crown];

    pub fn wire(self) -> &'static str {
        match self {
            YmixBadge::Silver => "silver",
            YmixBadge::Gold => "gold",
            YmixBadge::Platinum => "platinum",
            YmixBadge::Diamond => "diamond",
            YmixBadge::Crown => "crown",
        }
    }

    pub fn of(wire: Option<&str>) -> Option<Self> {
        wire.and_then(|wire| Self::ALL.into_iter().find(|badge| badge.wire() == wire))
    }
}

/// The signed-in account, as a room or a call answered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixMe {
    /// Up one on every write to the account; of two copies, the higher is newer.
    pub ver: i64,
    /// The account's own nickname; `None` when the service didn't send it.
    pub nickname: Option<String>,
    /// When the free ticket is (or was) ready, server clock.
    pub free_ticket_at: i64,
    pub paid_tickets: i32,
    /// The account made a purchase (tickets or a coffee).
    pub premium: bool,
    pub badge: Option<YmixBadge>,
    /// The room is allowed from the caller's country and the account isn't vote-banned.
    pub can_vote: bool,
    /// Premium and not muted.
    pub can_chat: bool,
    /// A refund left the account owing tickets: the service refuses its votes, and the app offers no purchases.
    pub purchase_blocked: bool,
}

impl YmixMe {
    pub fn free_ticket_ready(&self, server_now: i64) -> bool {
        self.free_ticket_at <= server_now
    }

    /// What the account can vote with now: the bought tickets, plus the free one once it is ready.
    pub fn tickets(&self, server_now: i64) -> i32 {
        self.paid_tickets.max(0) + i32::from(self.free_ticket_ready(server_now))
    }
}

/// The signed-in account's tickets per song in the watched room's current rounds, newest vote first,
/// at most [`Self::MAX`] songs: `me.votes.init` sets them, `me.votes.append` puts a song's new total in
/// front, and a song leaves when its round ends. A song not in it holds none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct YmixMyVotes {
    pub songs: Vec<YmixSongTickets>,
}

impl YmixMyVotes {
    /// The service sends the newest 100; a song beyond them reads as not voted.
    pub const MAX: usize = 100;

    pub fn tickets_on(&self, video_id: &str) -> i32 {
        self.songs.iter().find(|song| song.video_id == video_id).map_or(0, |song| song.tickets)
    }

    /// `video_id` at `tickets` in front; 0 or less takes it out. True when anything changed.
    pub fn with(&mut self, video_id: &str, tickets: i32) -> bool {
        let at = self.songs.iter().position(|song| song.video_id == video_id);
        if tickets <= 0 {
            return at.map(|at| self.songs.remove(at)).is_some();
        }
        if at == Some(0) && self.songs[0].tickets == tickets {
            return false;
        }
        if let Some(at) = at {
            self.songs.remove(at);
        }
        self.songs.insert(0, YmixSongTickets { video_id: video_id.to_owned(), tickets });
        self.songs.truncate(Self::MAX);
        true
    }

    /// True when any of `video_ids` was held.
    pub fn without(&mut self, video_ids: &[String]) -> bool {
        let before = self.songs.len();
        self.songs.retain(|song| !video_ids.contains(&song.video_id));
        self.songs.len() != before
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixSongTickets {
    pub video_id: String,
    pub tickets: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixChatMessage {
    pub id: i64,
    /// The author's account id (what a block takes); `None` when the service didn't send it.
    pub user_id: Option<i64>,
    /// The author's nickname; another account's username never leaves the service.
    pub nickname: String,
    /// The author's.
    pub badge: Option<YmixBadge>,
    pub text: String,
    pub at: i64,
}

/// A room's rules, from its `state`; [`Self::fallback`] stands in before the first one. `regions` are
/// the countries a song must play in for this room; a spent free ticket comes back `free_ticket_ms`
/// after the spend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixRules {
    pub min_duration_ms: i64,
    pub max_duration_ms: i64,
    pub lock_in_ms: i64,
    pub regions: Vec<String>,
    pub free_ticket_ms: i64,
}

impl YmixRules {
    /// The service's default, for a server that doesn't send `freeTicketS`.
    pub const DEFAULT_FREE_TICKET_MS: i64 = 600_000;

    /// A search result whose length the room takes; one without a length (live) doesn't fit.
    pub fn fits(&self, duration_ms: Option<i64>) -> bool {
        duration_ms.is_some_and(|duration| (self.min_duration_ms..=self.max_duration_ms).contains(&duration))
    }

    /// The service's defaults for `room_id`: Global needs its top audience countries, a country room
    /// its own.
    pub fn fallback(room_id: Option<&str>) -> Self {
        let regions = match room_id {
            None | Some(GLOBAL_ROOM) => ["ID", "IN", "BR", "MX", "US"].map(str::to_owned).to_vec(),
            Some(country) => vec![country.to_owned()],
        };
        Self {
            min_duration_ms: 120_000,
            max_duration_ms: 600_000,
            lock_in_ms: 20_000,
            regions,
            free_ticket_ms: Self::DEFAULT_FREE_TICKET_MS,
        }
    }
}

/// A room as the room list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixRoomInfo {
    /// `global` or an ISO country code in upper case.
    pub id: String,
    pub listeners: i32,
    pub now: Option<YmixPlay>,
    /// Votes from the caller's country are allowed here.
    pub can_vote: bool,
}

/// The room list, and where the live channel is served (the leaf pool); `None` = the API host's
/// `/v1/ymix/live`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixRoomList {
    pub rooms: Vec<YmixRoomInfo>,
    pub live_url: Option<String>,
    /// False: the service has ymix switched off, and `rooms` is empty.
    pub enabled: bool,
}

/// A short-lived pass for the live channel's upgrade (`Authorization: Ticket …`); `expires_at` is
/// server clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixLiveTicket {
    pub ticket: String,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YmixProductKind {
    Consumable,
    Subscription,
}

impl YmixProductKind {
    pub fn wire(self) -> &'static str {
        match self {
            YmixProductKind::Consumable => "consumable",
            YmixProductKind::Subscription => "subscription",
        }
    }
}

/// What a product is for: a ticket bundle, or a coffee (one-time or monthly) that gives tickets back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YmixProductGroup {
    Tickets,
    Coffee,
}

impl YmixProductGroup {
    pub fn wire(self) -> &'static str {
        match self {
            YmixProductGroup::Tickets => "tickets",
            YmixProductGroup::Coffee => "coffee",
        }
    }

    fn known(wire: Option<&str>) -> Option<Self> {
        [YmixProductGroup::Tickets, YmixProductGroup::Coffee].into_iter().find(|group| Some(group.wire()) == wire)
    }
}

/// A store product; its id is the Google Play product id. `tickets` is what one purchase (or a
/// subscription's renewal) grants, `value_cents` its catalog value in USD cents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixProduct {
    pub id: String,
    pub kind: YmixProductKind,
    pub group: YmixProductGroup,
    pub tickets: i32,
    pub value_cents: i32,
}

/// A verified purchase: the account after it and the tickets it `granted`; `premium_awarded` when it
/// made the account Premium, `badge_awarded` the badge it newly reached.
#[derive(Debug, Clone)]
pub struct YmixPurchaseResult {
    pub me: YmixMe,
    pub granted: i32,
    pub premium_awarded: bool,
    pub badge_awarded: Option<YmixBadge>,
}

// projectcommon.json's readers: a string is a JSON string, a number reads from a JSON number or its
// text, a boolean from `true` / `false` either way; a wrong-typed value reads as absent.

/// A wire value as those readers take a number or a string: text (borrowed when it can be), or an integral
/// number; anything else, a fraction or a number past i64 included, reads as neither.
pub(crate) enum Primitive<'a> {
    Text(Cow<'a, str>),
    Long(i64),
    Other,
}

impl Primitive<'_> {
    fn of(value: &Value) -> Primitive<'_> {
        match value {
            Value::String(text) => Primitive::Text(Cow::Borrowed(text)),
            Value::Number(number) => number.as_i64().map_or(Primitive::Other, Primitive::Long),
            _ => Primitive::Other,
        }
    }

    fn long(&self) -> Option<i64> {
        match self {
            Primitive::Text(text) => text.parse().ok(),
            Primitive::Long(value) => Some(*value),
            Primitive::Other => None,
        }
    }

    fn int(&self) -> Option<i32> {
        match self {
            Primitive::Text(text) => text.parse().ok(),
            Primitive::Long(value) => i32::try_from(*value).ok(),
            Primitive::Other => None,
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Primitive::Text(text) => Some(text),
            _ => None,
        }
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for Primitive<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PrimitiveVisitor<'a>(PhantomData<&'a ()>);

        impl<'de: 'a, 'a> Visitor<'de> for PrimitiveVisitor<'a> {
            type Value = Primitive<'a>;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a JSON value")
            }

            fn visit_borrowed_str<E: de::Error>(self, text: &'de str) -> Result<Self::Value, E> {
                Ok(Primitive::Text(Cow::Borrowed(text)))
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
                Ok(Primitive::Text(Cow::Owned(text.to_owned())))
            }

            fn visit_string<E: de::Error>(self, text: String) -> Result<Self::Value, E> {
                Ok(Primitive::Text(Cow::Owned(text)))
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(Primitive::Long(value))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(i64::try_from(value).map_or(Primitive::Other, Primitive::Long))
            }

            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(Primitive::Other)
            }

            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(Primitive::Other)
            }

            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(Primitive::Other)
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Primitive::Other)
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Primitive::Other)
            }
        }

        deserializer.deserialize_any(PrimitiveVisitor(PhantomData))
    }
}

/// A live frame's kind (`t`), read without building the frame's tree.
#[derive(Deserialize)]
pub(crate) struct FrameKind<'a> {
    #[serde(borrow, default)]
    t: Option<Primitive<'a>>,
}

impl FrameKind<'_> {
    pub(crate) fn is(&self, kind: &str) -> bool {
        self.t.as_ref().and_then(Primitive::text) == Some(kind)
    }
}

/// A `rank` frame: chart entries in order, the frame linked to its stream's previous one by `ev` and `p`.
#[derive(Deserialize)]
pub(crate) struct RankFrame<'a> {
    #[serde(borrow)]
    pub c: Vec<ChartEntry<'a>>,
    #[serde(borrow)]
    ev: Primitive<'a>,
    #[serde(borrow)]
    p: Primitive<'a>,
}

impl RankFrame<'_> {
    pub(crate) fn ev(&self) -> Result<i64, String> {
        self.ev.long().ok_or_else(|| "Missing long key ev".to_owned())
    }

    pub(crate) fn p(&self) -> Result<i64, String> {
        self.p.long().ok_or_else(|| "Missing long key p".to_owned())
    }
}

/// A `chart` / `rank` entry: `[videoId, score, at, ver, title, channel, durationMs]` for a song entering the
/// chart (`whole`), `[videoId, score, at, ver]` for one held. The whole entry's last three are read only when
/// it applies ([`Self::candidate`]).
pub(crate) struct ChartEntry<'a> {
    pub video_id: Cow<'a, str>,
    pub score: i32,
    pub at: i64,
    pub ver: i64,
    whole: Option<[Primitive<'a>; 3]>,
}

impl ChartEntry<'_> {
    pub(crate) fn whole(&self) -> bool {
        self.whole.is_some()
    }

    /// The song a whole entry describes.
    pub(crate) fn candidate(&self) -> Result<YmixCandidate, String> {
        let [title, channel, duration] = self.whole.as_ref().ok_or("no value at 4")?;
        Ok(YmixCandidate {
            video_id: self.video_id.clone().into_owned(),
            title: title.text().ok_or("not a string at 4")?.to_owned(),
            channel: channel.text().unwrap_or_default().to_owned(),
            duration_ms: duration.long().ok_or("not a long at 6")?,
            score: self.score,
            at: self.at,
            ver: self.ver,
        })
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for ChartEntry<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EntryVisitor<'a>(PhantomData<&'a ()>);

        impl<'de: 'a, 'a> Visitor<'de> for EntryVisitor<'a> {
            type Value = ChartEntry<'a>;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a chart entry array")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut next = |index: usize| -> Result<Primitive<'a>, A::Error> {
                    seq.next_element()?.ok_or_else(|| de::Error::custom(format!("no value at {index}")))
                };
                let Primitive::Text(video_id) = next(0)? else { return Err(de::Error::custom("not a string at 0")) };
                let score = next(1)?.int().ok_or_else(|| de::Error::custom("not an int at 1"))?;
                let at = next(2)?.long().ok_or_else(|| de::Error::custom("not a long at 2"))?;
                let ver = next(3)?.long().ok_or_else(|| de::Error::custom("not a long at 3"))?;
                let whole = match seq.next_element::<Primitive<'a>>()? {
                    None => None,
                    Some(title) => match seq.next_element::<Primitive<'a>>()? {
                        None => None,
                        Some(channel) => {
                            seq.next_element::<Primitive<'a>>()?.map(|duration| [title, channel, duration])
                        }
                    },
                };
                if whole.is_some() {
                    while seq.next_element::<IgnoredAny>()?.is_some() {}
                }
                Ok(ChartEntry { video_id, score, at, ver, whole })
            }
        }

        deserializer.deserialize_seq(EntryVisitor(PhantomData))
    }
}

/// A `chart` / `state` frame's entry, read from its tree.
pub(crate) fn chart_entry(value: &Value) -> Result<ChartEntry<'_>, String> {
    ChartEntry::deserialize(value).map_err(|error| error.to_string())
}

pub(crate) fn string_or_none(object: &JsonObject, key: &str) -> Option<String> {
    object.get(key).and_then(Value::as_str).map(str::to_owned)
}

pub(crate) fn string(object: &JsonObject, key: &str) -> Result<String, String> {
    string_or_none(object, key).ok_or_else(|| format!("Missing string key {key}"))
}

pub(crate) fn long_or_none(object: &JsonObject, key: &str) -> Option<i64> {
    object.get(key).and_then(|value| Primitive::of(value).long())
}

pub(crate) fn long(object: &JsonObject, key: &str) -> Result<i64, String> {
    long_or_none(object, key).ok_or_else(|| format!("Missing long key {key}"))
}

pub(crate) fn int_or_none(object: &JsonObject, key: &str) -> Option<i32> {
    object.get(key).and_then(|value| Primitive::of(value).int())
}

pub(crate) fn int(object: &JsonObject, key: &str) -> Result<i32, String> {
    int_or_none(object, key).ok_or_else(|| format!("Missing int key {key}"))
}

pub(crate) fn bool_or_none(object: &JsonObject, key: &str) -> Option<bool> {
    match object.get(key)? {
        Value::Bool(flag) => Some(*flag),
        Value::String(text) if text.eq_ignore_ascii_case("true") => Some(true),
        Value::String(text) if text.eq_ignore_ascii_case("false") => Some(false),
        _ => None,
    }
}

fn boolean(object: &JsonObject, key: &str) -> Result<bool, String> {
    bool_or_none(object, key).ok_or_else(|| format!("Missing bool key {key}"))
}

pub(crate) fn object_or_none<'a>(object: &'a JsonObject, key: &str) -> Option<&'a JsonObject> {
    object.get(key).and_then(Value::as_object)
}

pub(crate) fn objects<'a>(object: &'a JsonObject, key: &str) -> impl Iterator<Item = &'a JsonObject> {
    object.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object)
}

pub(crate) fn play(object: &JsonObject) -> Result<YmixPlay, String> {
    Ok(YmixPlay {
        video_id: string(object, "videoId")?,
        title: string(object, "title")?,
        channel: string_or_none(object, "channel").unwrap_or_default(),
        duration_ms: long(object, "durationMs")?,
        seq: long(object, "seq")?,
        starts_at: long(object, "startsAt")?,
        score: int_or_none(object, "score"),
        skip_start_ms: long_or_none(object, "skipStartMs").unwrap_or(0),
        skip_end_ms: long_or_none(object, "skipEndMs").unwrap_or(0),
    })
}

// The live channel's array entries: a value at an index, read as the JVM `JsonArray` helpers do.

fn element(array: &[Value], index: usize) -> Result<&Value, String> {
    array
        .get(index)
        .filter(|value| !value.is_array() && !value.is_object())
        .ok_or_else(|| format!("no value at {index}"))
}

pub(crate) fn element_string(array: &[Value], index: usize) -> Result<String, String> {
    element(array, index)?.as_str().map(str::to_owned).ok_or_else(|| format!("not a string at {index}"))
}

pub(crate) fn element_int(array: &[Value], index: usize) -> Result<i32, String> {
    Primitive::of(element(array, index)?).int().ok_or_else(|| format!("not an int at {index}"))
}

pub(crate) fn element_long(array: &[Value], index: usize) -> Result<i64, String> {
    Primitive::of(element(array, index)?).long().ok_or_else(|| format!("not a long at {index}"))
}

pub(crate) fn element_long_or_none(array: &[Value], index: usize) -> Option<i64> {
    array.get(index).and_then(|value| Primitive::of(value).long())
}

pub(crate) fn array_or_none<'a>(object: &'a JsonObject, key: &str) -> Option<&'a Vec<Value>> {
    object.get(key).and_then(Value::as_array)
}

pub(crate) fn me(object: &JsonObject) -> Result<YmixMe, String> {
    Ok(YmixMe {
        ver: long(object, "ver")?,
        nickname: string_or_none(object, "nickname"),
        free_ticket_at: long(object, "freeTicketAt")?,
        paid_tickets: int(object, "paidTickets")?,
        premium: bool_or_none(object, "premium").unwrap_or(false),
        badge: YmixBadge::of(string_or_none(object, "badge").as_deref()),
        can_vote: boolean(object, "canVote")?,
        can_chat: bool_or_none(object, "canChat").unwrap_or(false),
        purchase_blocked: bool_or_none(object, "purchaseBlocked").unwrap_or(false),
    })
}

/// A `me.votes.*` frame's `v`: `[[videoId, tickets], …]`, each total the account's on that song this round.
pub(crate) fn song_tickets(object: &JsonObject) -> Result<Vec<YmixSongTickets>, String> {
    array_or_none(object, "v")
        .ok_or("no v")?
        .iter()
        .map(|element| {
            let pair = element.as_array().ok_or("song tickets not a pair")?;
            Ok(YmixSongTickets { video_id: element_string(pair, 0)?, tickets: element_int(pair, 1)? })
        })
        .collect()
}

pub(crate) fn rules(object: &JsonObject) -> Result<YmixRules, String> {
    let regions = array_or_none(object, "regions")
        .ok_or("no regions")?
        .iter()
        .map(|region| region.as_str().map(str::to_owned).ok_or_else(|| "region not a string".to_owned()))
        .collect::<Result<_, _>>()?;
    Ok(YmixRules {
        min_duration_ms: long(object, "minDurationS")? * 1000,
        max_duration_ms: long(object, "maxDurationS")? * 1000,
        lock_in_ms: long(object, "lockInS")? * 1000,
        regions,
        free_ticket_ms: long_or_none(object, "freeTicketS")
            .map_or(YmixRules::DEFAULT_FREE_TICKET_MS, |seconds| seconds * 1000),
    })
}

pub(crate) fn chat_message(object: &JsonObject) -> Result<YmixChatMessage, String> {
    Ok(YmixChatMessage {
        id: long(object, "id")?,
        user_id: long_or_none(object, "userId"),
        nickname: string(object, "nickname")?,
        badge: YmixBadge::of(string_or_none(object, "badge").as_deref()),
        text: string(object, "text")?,
        at: long(object, "at")?,
    })
}

pub(crate) fn room(object: &JsonObject) -> Result<YmixRoomInfo, String> {
    Ok(YmixRoomInfo {
        id: string(object, "id")?,
        listeners: int_or_none(object, "listeners").unwrap_or(0),
        now: object_or_none(object, "now").map(play).transpose()?,
        can_vote: boolean(object, "canVote")?,
    })
}

/// A product of a kind or group this build doesn't know is `None`, left out of the catalog.
pub(crate) fn product(object: &JsonObject) -> Result<Option<YmixProduct>, String> {
    let kind = string(object, "kind")?;
    let Some(kind) =
        [YmixProductKind::Consumable, YmixProductKind::Subscription].into_iter().find(|known| known.wire() == kind)
    else {
        return Ok(None);
    };
    let Some(group) = YmixProductGroup::known(string_or_none(object, "group").as_deref()) else { return Ok(None) };
    Ok(Some(YmixProduct {
        id: string(object, "id")?,
        kind,
        group,
        tickets: int_or_none(object, "tickets").unwrap_or(0),
        value_cents: int_or_none(object, "valueCents").unwrap_or(0),
    }))
}

pub(crate) fn purchase_result(object: &JsonObject) -> Result<YmixPurchaseResult, String> {
    Ok(YmixPurchaseResult {
        me: me(object_or_none(object, "me").ok_or("no me")?)?,
        granted: int_or_none(object, "granted").unwrap_or(0),
        premium_awarded: bool_or_none(object, "premiumAwarded").unwrap_or(false),
        badge_awarded: YmixBadge::of(string_or_none(object, "badgeAwarded").as_deref()),
    })
}

/// One page of an account's history, newest first; `next` asks for the page after it, `None` at the end.
#[derive(Debug, Clone)]
pub struct YmixPage<T> {
    pub items: Vec<T>,
    pub next: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YmixTicketKind {
    Vote,
    Purchase,
    Refund,
    Admin,
}

impl YmixTicketKind {
    pub fn wire(self) -> &'static str {
        match self {
            YmixTicketKind::Vote => "vote",
            YmixTicketKind::Purchase => "purchase",
            YmixTicketKind::Refund => "refund",
            YmixTicketKind::Admin => "admin",
        }
    }
}

/// A ticket coming or going (`at`, server clock). `Vote`: one run of taps on `video_id` in `room_id`
/// (the service groups taps a minute apart at most), `tickets` its total and `at` its last tap; `paid`
/// false when the free ticket alone paid for it. `Purchase`: `delta` tickets bought. `Refund`: -tickets
/// when Google refunded a purchase. `Admin`: tickets given or taken by ymix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixTicketEntry {
    pub kind: YmixTicketKind,
    pub at: i64,
    pub delta: Option<i32>,
    pub room_id: Option<String>,
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub paid: bool,
    pub tickets: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YmixPurchaseState {
    Credited,
    Active,
    Expired,
    Refunded,
}

impl YmixPurchaseState {
    pub fn wire(self) -> &'static str {
        match self {
            YmixPurchaseState::Credited => "credited",
            YmixPurchaseState::Active => "active",
            YmixPurchaseState::Expired => "expired",
            YmixPurchaseState::Refunded => "refunded",
        }
    }
}

/// A Google Play purchase: a ticket bundle or a coffee, one-time or monthly (renewing until
/// `expires_at`), bought `at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixPurchaseEntry {
    pub product_id: String,
    pub kind: YmixProductKind,
    pub group: YmixProductGroup,
    pub tickets: Option<i32>,
    pub order_id: Option<String>,
    pub state: YmixPurchaseState,
    pub expires_at: Option<i64>,
    pub at: i64,
}

pub(crate) fn page<T>(
    body: &JsonObject,
    entry: fn(&JsonObject) -> Result<Option<T>, String>,
) -> Result<YmixPage<T>, String> {
    let mut items = Vec::new();
    for object in objects(body, "items") {
        items.extend(entry(object)?);
    }
    Ok(YmixPage { items, next: string_or_none(body, "next") })
}

pub(crate) fn ticket_entry(object: &JsonObject) -> Result<Option<YmixTicketEntry>, String> {
    let kind = string(object, "t")?;
    let known = [YmixTicketKind::Vote, YmixTicketKind::Purchase, YmixTicketKind::Refund, YmixTicketKind::Admin];
    let Some(kind) = known.into_iter().find(|known| known.wire() == kind) else { return Ok(None) };
    Ok(Some(YmixTicketEntry {
        kind,
        at: long(object, "at")?,
        delta: int_or_none(object, "delta"),
        room_id: string_or_none(object, "roomId"),
        video_id: string_or_none(object, "videoId"),
        title: string_or_none(object, "title"),
        channel: string_or_none(object, "channel"),
        paid: bool_or_none(object, "paid").unwrap_or(true),
        tickets: int_or_none(object, "tickets").unwrap_or(1),
    }))
}

pub(crate) fn purchase_entry(object: &JsonObject) -> Result<Option<YmixPurchaseEntry>, String> {
    let kind = string(object, "kind")?;
    let state = string(object, "state")?;
    let kinds = [YmixProductKind::Consumable, YmixProductKind::Subscription];
    let states = [
        YmixPurchaseState::Credited,
        YmixPurchaseState::Active,
        YmixPurchaseState::Expired,
        YmixPurchaseState::Refunded,
    ];
    let (Some(kind), Some(state)) =
        (kinds.into_iter().find(|known| known.wire() == kind), states.into_iter().find(|known| known.wire() == state))
    else {
        return Ok(None);
    };
    let product_id = string(object, "productId")?;
    let group = YmixProductGroup::known(string_or_none(object, "group").as_deref())
        .unwrap_or(if product_id.starts_with("coffee") { YmixProductGroup::Coffee } else { YmixProductGroup::Tickets });
    Ok(Some(YmixPurchaseEntry {
        product_id,
        kind,
        group,
        tickets: int_or_none(object, "tickets"),
        order_id: string_or_none(object, "orderId"),
        state,
        expires_at: long_or_none(object, "expiresAt"),
        at: long(object, "at")?,
    }))
}
