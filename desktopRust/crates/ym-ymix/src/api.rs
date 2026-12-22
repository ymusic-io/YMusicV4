use std::error::Error;
use std::fmt;
use std::future::Future;
use std::sync::{Arc, OnceLock};

use reqwest::Method;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream, tungstenite};

use crate::filter::YmixVideoMeta;
use crate::models::{
    self, JsonObject, YmixChatMessage, YmixLiveTicket, YmixMe, YmixPage, YmixProduct, YmixPurchaseEntry,
    YmixPurchaseResult, YmixRoomList, YmixTicketEntry, object_or_none, string_or_none,
};
use crate::station_models::{
    self, YmixMyStation, YmixMyStations, YmixStation, YmixStationCountries, YmixStationCountry, YmixStationDetail,
    YmixStationEdit, YmixStationLike, YmixStationLive, YmixStationPlaylist, YmixStationSearch, YmixStationSort,
    YmixStationVideos, YmixVideoClaim,
};

type BoxError = Box<dyn Error + Send + Sync>;

/// The live channel's socket.
pub type LiveSocket = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub const REFUSAL_PREFIX: &str = "ymix:";

/// The video filter's reasons, answered to a vote on a video that can't be a candidate.
pub const VIDEO_REASONS: [&str; 8] =
    ["not_found", "not_music", "too_short", "too_long", "live", "age", "region", "blocked"];

pub const KNOWN_REASONS: [&str; 30] = [
    "unknown_room",
    "unauthorized",
    "no_ticket",
    "refund_blocked",
    "room_not_allowed",
    "vote_banned",
    "locked",
    "cooldown",
    "not_premium",
    "muted",
    "too_fast",
    "empty",
    "unknown_message",
    "too_many",
    "unavailable",
    "not_leader",
    "invalid_purchase",
    "purchase_other_account",
    "billing_unavailable",
    "meta_required",
    "unknown_station",
    "not_owner",
    "title_length",
    "title_not_allowed",
    "stale",
    "too_few",
    "off_air",
    "unknown_video",
    "video_unavailable",
    "unpublished",
];

const UNKNOWN_REFUSAL_CODE: &str = "R33003";
const SHAPE_CODE: &str = "R33005";
const BILLING_SHAPE_CODE: &str = "R33008";
const STATION_SHAPE_CODE: &str = "R33011";

/// The service turned the call down for a reason the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixRefusal {
    pub reason: String,
    pub status: u16,
    /// `cooldown`: when the video can be voted for again (server clock).
    pub until: Option<i64>,
    /// `live` (a station's videos): the videos that are live streams.
    pub video_ids: Option<Vec<String>>,
    /// `too_few`: the videos a station needs on air.
    pub min: Option<i32>,
    /// `too_many`: the most videos a station holds.
    pub max: Option<i32>,
}

impl YmixRefusal {
    pub fn new(reason: &str, status: u16) -> Self {
        Self { reason: reason.to_owned(), status, until: None, video_ids: None, min: None, max: None }
    }

    /// `ymix:<reason>` for the reasons this build words; a reason it doesn't know is a site code instead.
    pub fn code(&self) -> String {
        if self.known() { format!("{REFUSAL_PREFIX}{}", self.reason) } else { UNKNOWN_REFUSAL_CODE.to_owned() }
    }

    fn known(&self) -> bool {
        let reason = self.reason.as_str();
        VIDEO_REASONS.contains(&reason) || KNOWN_REASONS.contains(&reason)
    }
}

/// Every way a ymix call fails.
#[derive(Debug)]
pub enum YmixError {
    /// The guarded call needs a slider solved for this ticket before it is repeated.
    CaptchaRequired(String),
    Refusal(YmixRefusal),
    /// The service was never reached, or the connection broke: the network category.
    Network(reqwest::Error),
    /// A gateway or proxy answered `status` (502–504) for the service, without the service's own reason:
    /// the service is away (a deploy, a restart). The network category: the user can only try again.
    Gateway {
        status: u16,
    },
    /// An answer that is not what the contract says.
    Technical {
        code: &'static str,
        message: String,
        cause: Option<BoxError>,
    },
    /// The service's base url does not parse.
    InvalidUrl(String),
    /// The live channel failed; `status` is the answer to a refused upgrade.
    Socket {
        status: Option<u16>,
        source: tungstenite::Error,
    },
    /// A call the room cannot make in its state (no room joined, a message without its author).
    Precondition(&'static str),
}

impl YmixError {
    pub(crate) fn technical(code: &'static str, message: String, cause: Option<BoxError>) -> Self {
        YmixError::Technical { code, message, cause }
    }

    /// The code the user is shown: a refusal's category or site code, `network`, or the site code of an
    /// answer off the contract; `None` when the failure carries none.
    pub fn code(&self) -> Option<String> {
        match self {
            YmixError::CaptchaRequired(_) | YmixError::InvalidUrl(_) | YmixError::Precondition(_) => None,
            YmixError::Refusal(refusal) => Some(refusal.code()),
            YmixError::Network(_) | YmixError::Gateway { .. } | YmixError::Socket { .. } => Some("network".to_owned()),
            YmixError::Technical { code, .. } => Some((*code).to_owned()),
        }
    }

    pub fn is_network(&self) -> bool {
        matches!(self, YmixError::Network(_) | YmixError::Gateway { .. } | YmixError::Socket { .. })
    }

    pub fn refusal(&self) -> Option<&YmixRefusal> {
        match self {
            YmixError::Refusal(refusal) => Some(refusal),
            _ => None,
        }
    }
}

impl fmt::Display for YmixError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            YmixError::CaptchaRequired(_) => write!(formatter, "captcha required"),
            YmixError::Refusal(refusal) if refusal.known() => {
                write!(formatter, "ymix service refused: {} {}", refusal.status, refusal.reason)
            }
            YmixError::Refusal(refusal) => {
                write!(formatter, "{UNKNOWN_REFUSAL_CODE} ymix service refused: {} {}", refusal.status, refusal.reason)
            }
            YmixError::Network(error) => write!(formatter, "network: ymix service: {error}"),
            YmixError::Gateway { status } => write!(formatter, "network: ymix service: a gateway answered {status}"),
            YmixError::Technical { code, message, .. } => write!(formatter, "{code} {message}"),
            YmixError::InvalidUrl(url) => write!(formatter, "not a url: {url}"),
            YmixError::Socket { status: Some(status), source } => {
                write!(formatter, "ymix live channel upgrade refused: {status}: {source}")
            }
            YmixError::Socket { status: None, source } => write!(formatter, "ymix live channel: {source}"),
            YmixError::Precondition(what) => write!(formatter, "ymix: {what}"),
        }
    }
}

impl Error for YmixError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            YmixError::Network(error) => Some(error),
            YmixError::Technical { cause: Some(cause), .. } => Some(cause.as_ref()),
            YmixError::Socket { source, .. } => Some(source),
            _ => None,
        }
    }
}

pub type YmixResult<T> = Result<T, YmixError>;

/// The ymix service as the app sees it (docs/ymix/room-protocol.md, station-protocol.md). Failure is returned:
/// `CaptchaRequired` for a 428 (vote / chat), `Refusal` for a refusal, `Network` when the
/// service was never reached, `Gateway` for a 502–504 without a reason, and `Technical` (R33xxx)
/// for an answer off the contract.
pub trait YmixApi: Send + Sync {
    /// The server clock, epoch ms, as the service at `origin` tells it (a leaf's origin; `None` = the
    /// API host).
    fn time(&self, origin: Option<&str>) -> impl Future<Output = YmixResult<i64>> + Send;

    /// Global, the caller's country, then the busiest others.
    fn rooms(&self, token: Option<&str>) -> impl Future<Output = YmixResult<YmixRoomList>> + Send;

    /// The account outside any room (`GET /v1/ymix/me`, answered for Global).
    fn me(&self, token: &str) -> impl Future<Output = YmixResult<YmixMe>> + Send;

    /// A ticket for the live channel's upgrade; `None` when the service answers 404.
    fn live_ticket(&self, token: &str) -> impl Future<Output = YmixResult<Option<YmixLiveTicket>>> + Send;

    /// Puts `amount` (≥ 1) tickets on `video_id`: the free ticket first when ready, then bought ones.
    /// `meta` is the app's own reading of the video, sent as an unverified claim; a song the service
    /// has no metadata for is refused `meta_required` without it. The account after the vote; the
    /// song's numbers come only from the live channel.
    fn vote(
        &self,
        token: &str,
        room_id: &str,
        video_id: &str,
        amount: i32,
        meta: Option<&YmixVideoMeta>,
        captcha_token: Option<&str>,
    ) -> impl Future<Output = YmixResult<YmixMe>> + Send;

    fn chat(
        &self,
        token: &str,
        room_id: &str,
        text: &str,
        captcha_token: Option<&str>,
    ) -> impl Future<Output = YmixResult<YmixChatMessage>> + Send;

    fn report_message(&self, token: &str, message_id: i64) -> impl Future<Output = YmixResult<()>> + Send;

    /// The account's own message, for everyone.
    fn delete_message(&self, token: &str, message_id: i64) -> impl Future<Output = YmixResult<()>> + Send;

    fn block(&self, token: &str, user_id: i64) -> impl Future<Output = YmixResult<()>> + Send;

    fn unblock(&self, token: &str, user_id: i64) -> impl Future<Output = YmixResult<()>> + Send;

    /// The live track `seq` can't be played here; the service skips it when enough listeners say so.
    fn report_unplayable(
        &self,
        token: Option<&str>,
        room_id: &str,
        seq: i64,
    ) -> impl Future<Output = YmixResult<()>> + Send;

    /// What the store sells (`GET /v1/billing/products`); a kind this build doesn't know is left out.
    fn products(&self) -> impl Future<Output = YmixResult<Vec<YmixProduct>>> + Send;

    /// Hands a Google Play purchase to the service, which verifies it with Play, credits it once per
    /// `purchase_token` and consumes / acknowledges it. `reattach` moves an active subscription that
    /// another account bought to this one. `replaces` is the monthly coffee's token this one switches
    /// from: the service cancels it at Play, where it runs out its paid month; a token it can't cancel is
    /// ignored.
    fn verify_google_purchase(
        &self,
        token: &str,
        purchase_token: &str,
        product_id: &str,
        reattach: bool,
        replaces: Option<&str>,
    ) -> impl Future<Output = YmixResult<YmixPurchaseResult>> + Send;

    /// The account's ticket history from `before` (a page's `next`, `None` for the newest); an entry
    /// kind this build doesn't know is left out.
    fn ticket_history(
        &self,
        token: &str,
        before: Option<&str>,
    ) -> impl Future<Output = YmixResult<YmixPage<YmixTicketEntry>>> + Send;

    /// The account's Google Play purchases from `before`; a kind or state this build doesn't know is
    /// left out.
    fn purchases(
        &self,
        token: &str,
        before: Option<&str>,
    ) -> impl Future<Output = YmixResult<YmixPage<YmixPurchaseEntry>>> + Send;

    /// On-air stations in `sort` order, 30 a page from `offset` (a page's `next`, `None` for the first);
    /// only `country`'s when given.
    fn stations(
        &self,
        token: Option<&str>,
        sort: YmixStationSort,
        country: Option<&str>,
        offset: Option<&str>,
    ) -> impl Future<Output = YmixResult<YmixPage<YmixStation>>> + Send;

    /// The countries with on-air stations, and the caller's own.
    fn station_countries(&self, token: Option<&str>) -> impl Future<Output = YmixResult<YmixStationCountries>> + Send;

    /// On-air stations whose title, or a song of whose playlist, matches `query` (2–100 code points).
    fn search_stations(
        &self,
        token: Option<&str>,
        query: &str,
    ) -> impl Future<Output = YmixResult<YmixStationSearch>> + Send;

    /// On-air stations whose playlist holds a song whose title matches `query` (2–100 code points), each with
    /// those songs: at most 10, the most liked first, then the most listened to.
    fn search_station_songs(
        &self,
        token: Option<&str>,
        query: &str,
    ) -> impl Future<Output = YmixResult<Vec<station_models::YmixStationSongs>>> + Send;

    /// Any station, off air too.
    fn station(
        &self,
        token: Option<&str>,
        station_id: &str,
    ) -> impl Future<Output = YmixResult<YmixStationDetail>> + Send;

    /// Any station's playlist in order, the videos it skips left out: what saving it as a playlist takes.
    fn station_videos(
        &self,
        token: Option<&str>,
        station_id: &str,
    ) -> impl Future<Output = YmixResult<YmixStationVideos>> + Send;

    fn like_station(&self, token: &str, station_id: &str) -> impl Future<Output = YmixResult<YmixStationLike>> + Send;

    fn unlike_station(&self, token: &str, station_id: &str)
    -> impl Future<Output = YmixResult<YmixStationLike>> + Send;

    /// Every station of the account: on air first, then the rest by last change.
    fn my_stations(&self, token: &str) -> impl Future<Output = YmixResult<YmixMyStations>> + Send;

    /// A new station, off air, playing `videos` (1–200) in the order sent; a video sent twice goes in once.
    fn create_station(
        &self,
        token: &str,
        title: &str,
        country: Option<&str>,
        videos: &[YmixVideoClaim],
    ) -> impl Future<Output = YmixResult<YmixMyStation>> + Send;

    fn edit_station(
        &self,
        token: &str,
        station_id: &str,
        edit: &YmixStationEdit,
    ) -> impl Future<Output = YmixResult<YmixMyStation>> + Send;

    fn station_playlist(
        &self,
        token: &str,
        station_id: &str,
    ) -> impl Future<Output = YmixResult<YmixStationPlaylist>> + Send;

    /// Appends `videos` to the playlist; those it holds already are left out. The playlist's new pver.
    fn add_station_videos(
        &self,
        token: &str,
        station_id: &str,
        videos: &[YmixVideoClaim],
    ) -> impl Future<Output = YmixResult<i64>> + Send;

    /// `video_ids` become the playlist's order, made on `pver`; a video left out is removed. The playlist's
    /// new pver.
    fn reorder_station(
        &self,
        token: &str,
        station_id: &str,
        pver: i64,
        video_ids: &[String],
    ) -> impl Future<Output = YmixResult<i64>> + Send;

    /// `video_id` plays now for everyone, and the order carries on from it.
    fn jump_station(
        &self,
        token: &str,
        station_id: &str,
        video_id: &str,
    ) -> impl Future<Output = YmixResult<()>> + Send;

    /// On air, for [`YmixMyStation::live_cost`] bought tickets; refused `no_ticket` when the account has too few.
    fn go_live(&self, token: &str, station_id: &str) -> impl Future<Output = YmixResult<YmixStationLive>> + Send;

    /// Off air; the running play finishes.
    fn stop_station(&self, token: &str, station_id: &str) -> impl Future<Output = YmixResult<YmixMyStation>> + Send;

    fn delete_station(&self, token: &str, station_id: &str) -> impl Future<Output = YmixResult<()>> + Send;

    /// The live channel: a web socket to the leaf `origin`'s `/v1/ymix/live`, with `authorization`
    /// (`Ticket …`, when signed in) on the upgrade.
    fn live(&self, origin: &str, authorization: Option<&str>) -> impl Future<Output = YmixResult<LiveSocket>> + Send;
}

/// [`YmixApi`] over reqwest, against the ymix service at `base_url` (remote config's `ymixUrl`). Holds
/// everything request-shaped: paths, the `x-os` / bearer headers, and turning an answer into a typed
/// value or an error.
#[derive(Clone)]
pub struct HttpYmixApi {
    client: reqwest::Client,
    base_url: String,
    /// Coarse platform name, as the config call sends it: windows, macos, linux.
    os: String,
}

/// One request's parts beyond its method and path.
#[derive(Default)]
struct CallOptions<'a> {
    token: Option<&'a str>,
    query: &'a [(&'a str, &'a str)],
    body: Option<Value>,
    /// A 404 answers `None` (an endpoint this service does not have).
    not_found_is_none: bool,
    /// `None` = `base_url`.
    origin: Option<&'a str>,
}

impl HttpYmixApi {
    pub fn new(client: reqwest::Client, base_url: String, os: String) -> Self {
        Self { client, base_url, os }
    }

    /// `path` under `/v1` of `origin`, `None` = `base_url`.
    fn url(&self, path: &str, query: &[(&str, &str)], origin: Option<&str>) -> YmixResult<url::Url> {
        let base = origin.unwrap_or(&self.base_url);
        let mut url = url::Url::parse(base).map_err(|_| YmixError::InvalidUrl(base.to_owned()))?;
        url.path_segments_mut()
            .map_err(|()| YmixError::InvalidUrl(base.to_owned()))?
            .pop_if_empty()
            .push("v1")
            .extend(path.split('/'));
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        Ok(url)
    }

    /// One request; the success body as an object (`None` for 204).
    async fn call(&self, method: Method, path: &str, options: CallOptions<'_>) -> YmixResult<Option<JsonObject>> {
        let url = self.url(path, options.query, options.origin)?;
        let mut request = self.client.request(method, url).header("x-os", &self.os);
        if let Some(token) = options.token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        if let Some(body) = options.body {
            request = request.header("content-type", "application/json").body(body.to_string());
        }
        let response = request.send().await.map_err(|error| YmixError::Network(error.without_url()))?;
        if options.not_found_is_none && response.status().as_u16() == 404 {
            return Ok(None);
        }
        answer(response).await
    }
}

impl YmixApi for HttpYmixApi {
    async fn time(&self, origin: Option<&str>) -> YmixResult<i64> {
        let options = CallOptions { origin, ..CallOptions::default() };
        parse(self.call(Method::GET, "ymix/time", options).await?, |body| models::long(body, "now"))
    }

    async fn rooms(&self, token: Option<&str>) -> YmixResult<YmixRoomList> {
        let answer = self.call(Method::GET, "ymix/rooms", CallOptions { token, ..CallOptions::default() }).await?;
        parse(answer, |body| {
            Ok(YmixRoomList {
                rooms: models::objects(body, "rooms").map(models::room).collect::<Result<_, _>>()?,
                enabled: models::bool_or_none(body, "enabled").unwrap_or(true),
                stations: models::bool_or_none(body, "stations").unwrap_or(false),
            })
        })
    }

    async fn me(&self, token: &str) -> YmixResult<YmixMe> {
        let answer =
            self.call(Method::GET, "ymix/me", CallOptions { token: Some(token), ..CallOptions::default() }).await?;
        parse(answer, models::me)
    }

    async fn live_ticket(&self, token: &str) -> YmixResult<Option<YmixLiveTicket>> {
        let options = CallOptions { token: Some(token), not_found_is_none: true, ..CallOptions::default() };
        let Some(answer) = self.call(Method::POST, "ymix/live-ticket", options).await? else { return Ok(None) };
        parse(Some(answer), |body| {
            Ok(Some(YmixLiveTicket {
                ticket: models::string(body, "ticket")?,
                expires_at: models::long(body, "expiresAt")?,
            }))
        })
    }

    async fn vote(
        &self,
        token: &str,
        room_id: &str,
        video_id: &str,
        amount: i32,
        meta: Option<&YmixVideoMeta>,
        captcha_token: Option<&str>,
    ) -> YmixResult<YmixMe> {
        let mut body = json!({ "roomId": room_id, "videoId": video_id });
        if amount != 1 {
            body["amount"] = json!(amount);
        }
        if let Some(captcha_token) = captcha_token {
            body["captchaToken"] = json!(captcha_token);
        }
        if let Some(claim) = meta {
            body["meta"] = json!({
                "title": claim.title,
                "channel": claim.channel,
                "channelId": claim.channel_id,
                "durationMs": claim.duration_ms,
                "category": claim.category,
                "familySafe": claim.family_safe,
                "live": claim.live,
                "countries": claim.countries,
            });
        }
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        parse(self.call(Method::POST, "ymix/vote", options).await?, |body| {
            models::me(object_or_none(body, "me").ok_or("no me")?)
        })
    }

    async fn chat(
        &self,
        token: &str,
        room_id: &str,
        text: &str,
        captcha_token: Option<&str>,
    ) -> YmixResult<YmixChatMessage> {
        let mut body = json!({ "text": text });
        if let Some(captcha_token) = captcha_token {
            body["captchaToken"] = json!(captcha_token);
        }
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        let answer = self.call(Method::POST, &format!("ymix/rooms/{room_id}/chat"), options).await?;
        parse(answer, |body| models::chat_message(object_or_none(body, "message").ok_or("no message")?))
    }

    async fn report_message(&self, token: &str, message_id: i64) -> YmixResult<()> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        self.call(Method::POST, &format!("ymix/chat/{message_id}/report"), options).await?;
        Ok(())
    }

    async fn delete_message(&self, token: &str, message_id: i64) -> YmixResult<()> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        self.call(Method::DELETE, &format!("ymix/chat/{message_id}"), options).await?;
        Ok(())
    }

    async fn block(&self, token: &str, user_id: i64) -> YmixResult<()> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        self.call(Method::PUT, &format!("ymix/blocks/{user_id}"), options).await?;
        Ok(())
    }

    async fn unblock(&self, token: &str, user_id: i64) -> YmixResult<()> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        self.call(Method::DELETE, &format!("ymix/blocks/{user_id}"), options).await?;
        Ok(())
    }

    async fn report_unplayable(&self, token: Option<&str>, room_id: &str, seq: i64) -> YmixResult<()> {
        let body = json!({ "roomId": room_id, "seq": seq, "reason": "unplayable" });
        let options = CallOptions { token, body: Some(body), ..CallOptions::default() };
        self.call(Method::POST, "ymix/report", options).await?;
        Ok(())
    }

    async fn products(&self) -> YmixResult<Vec<YmixProduct>> {
        let answer = self.call(Method::GET, "billing/products", CallOptions::default()).await?;
        parse_as(BILLING_SHAPE_CODE, answer, |body| {
            Ok(models::objects(body, "products")
                .map(models::product)
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .flatten()
                .collect())
        })
    }

    async fn verify_google_purchase(
        &self,
        token: &str,
        purchase_token: &str,
        product_id: &str,
        reattach: bool,
        replaces: Option<&str>,
    ) -> YmixResult<YmixPurchaseResult> {
        let mut body = json!({ "purchaseToken": purchase_token, "productId": product_id });
        if reattach {
            body["reattach"] = json!(true);
        }
        if let Some(replaces) = replaces {
            body["replaces"] = json!(replaces);
        }
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        parse_as(BILLING_SHAPE_CODE, self.call(Method::POST, "billing/google", options).await?, models::purchase_result)
    }

    async fn ticket_history(&self, token: &str, before: Option<&str>) -> YmixResult<YmixPage<YmixTicketEntry>> {
        let query: Vec<(&str, &str)> =
            std::iter::once(("votes", "0")).chain(before.map(|before| ("before", before))).collect();
        let options = CallOptions { token: Some(token), query: &query, ..CallOptions::default() };
        parse(self.call(Method::GET, "ymix/history", options).await?, |body| models::page(body, models::ticket_entry))
    }

    async fn purchases(&self, token: &str, before: Option<&str>) -> YmixResult<YmixPage<YmixPurchaseEntry>> {
        let query: Vec<(&str, &str)> = before.map(|before| ("before", before)).into_iter().collect();
        let options = CallOptions { token: Some(token), query: &query, ..CallOptions::default() };
        let answer = self.call(Method::GET, "billing/purchases", options).await?;
        parse_as(BILLING_SHAPE_CODE, answer, |body| models::page(body, models::purchase_entry))
    }

    async fn stations(
        &self,
        token: Option<&str>,
        sort: YmixStationSort,
        country: Option<&str>,
        offset: Option<&str>,
    ) -> YmixResult<YmixPage<YmixStation>> {
        let mut query = vec![("sort", sort.wire())];
        query.extend(country.map(|country| ("country", country)));
        query.extend(offset.map(|offset| ("offset", offset)));
        let options = CallOptions { token, query: &query, ..CallOptions::default() };
        parse_as(STATION_SHAPE_CODE, self.call(Method::GET, "ymix/stations", options).await?, |body| {
            Ok(YmixPage {
                items: models::objects(body, "stations").map(station_models::station).collect::<Result<_, _>>()?,
                next: station_models::cursor_or_none(body, "next"),
            })
        })
    }

    async fn station_countries(&self, token: Option<&str>) -> YmixResult<YmixStationCountries> {
        let options = CallOptions { token, ..CallOptions::default() };
        parse_as(STATION_SHAPE_CODE, self.call(Method::GET, "ymix/stations/countries", options).await?, |body| {
            Ok(YmixStationCountries {
                yours: string_or_none(body, "yours"),
                countries: models::array_or_none(body, "countries")
                    .ok_or("no countries")?
                    .iter()
                    .map(|element| {
                        let pair = element.as_array().ok_or("country entry not an array")?;
                        Ok(YmixStationCountry {
                            country: models::element_string(pair, 0)?,
                            on_air: models::element_int(pair, 1)?,
                        })
                    })
                    .collect::<Result<_, String>>()?,
            })
        })
    }

    async fn search_stations(&self, token: Option<&str>, query: &str) -> YmixResult<YmixStationSearch> {
        let options = CallOptions { token, query: &[("q", query)], ..CallOptions::default() };
        parse_as(STATION_SHAPE_CODE, self.call(Method::GET, "ymix/stations/search", options).await?, |body| {
            Ok(YmixStationSearch {
                stations: models::objects(body, "stations").map(station_models::station).collect::<Result<_, _>>()?,
                with_song: models::objects(body, "withSong")
                    .map(|row| station_models::station(object_or_none(row, "station").ok_or("no station")?))
                    .collect::<Result<_, String>>()?,
            })
        })
    }

    async fn search_station_songs(
        &self,
        token: Option<&str>,
        query: &str,
    ) -> YmixResult<Vec<station_models::YmixStationSongs>> {
        let options = CallOptions { token, query: &[("q", query)], ..CallOptions::default() };
        parse_as(STATION_SHAPE_CODE, self.call(Method::GET, "ymix/stations/songs", options).await?, |body| {
            models::objects(body, "stations").map(station_models::station_songs).collect()
        })
    }

    async fn station(&self, token: Option<&str>, station_id: &str) -> YmixResult<YmixStationDetail> {
        let options = CallOptions { token, ..CallOptions::default() };
        let answer = self.call(Method::GET, &format!("ymix/stations/{station_id}"), options).await?;
        parse_as(STATION_SHAPE_CODE, answer, |body| {
            Ok(YmixStationDetail {
                station: station_models::station(object_or_none(body, "station").ok_or("no station")?)?,
                liked: models::bool_or_none(body, "liked").unwrap_or(false),
            })
        })
    }

    async fn station_videos(&self, token: Option<&str>, station_id: &str) -> YmixResult<YmixStationVideos> {
        let options = CallOptions { token, ..CallOptions::default() };
        let answer = self.call(Method::GET, &format!("ymix/stations/{station_id}/videos"), options).await?;
        parse_as(STATION_SHAPE_CODE, answer, |body| {
            Ok(YmixStationVideos {
                title: models::string(body, "title")?,
                videos: models::objects(body, "videos").map(station_models::track).collect::<Result<_, _>>()?,
            })
        })
    }

    async fn like_station(&self, token: &str, station_id: &str) -> YmixResult<YmixStationLike> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        station_like(self.call(Method::PUT, &format!("ymix/stations/{station_id}/like"), options).await?)
    }

    async fn unlike_station(&self, token: &str, station_id: &str) -> YmixResult<YmixStationLike> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        station_like(self.call(Method::DELETE, &format!("ymix/stations/{station_id}/like"), options).await?)
    }

    async fn my_stations(&self, token: &str) -> YmixResult<YmixMyStations> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        parse_as(STATION_SHAPE_CODE, self.call(Method::GET, "ymix/stations/mine", options).await?, |body| {
            let stations =
                models::objects(body, "stations").map(station_models::my_station).collect::<Result<_, _>>()?;
            Ok(YmixMyStations { stations, live_cost: models::int(body, "liveCost")? })
        })
    }

    async fn create_station(
        &self,
        token: &str,
        title: &str,
        country: Option<&str>,
        videos: &[YmixVideoClaim],
    ) -> YmixResult<YmixMyStation> {
        let mut body = json!({ "title": title });
        if let Some(country) = country {
            body["country"] = json!(country);
        }
        body["videos"] = claims(videos);
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        my_station_answer(self.call(Method::POST, "ymix/stations", options).await?)
    }

    async fn edit_station(&self, token: &str, station_id: &str, edit: &YmixStationEdit) -> YmixResult<YmixMyStation> {
        let mut body = json!({});
        if let Some(title) = &edit.title {
            body["title"] = json!(title);
        }
        if edit.clear_country {
            body["country"] = Value::Null;
        } else if let Some(country) = &edit.country {
            body["country"] = json!(country);
        }
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        my_station_answer(self.call(Method::PATCH, &format!("ymix/stations/{station_id}"), options).await?)
    }

    async fn station_playlist(&self, token: &str, station_id: &str) -> YmixResult<YmixStationPlaylist> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        let answer = self.call(Method::GET, &format!("ymix/stations/{station_id}/playlist"), options).await?;
        parse_as(STATION_SHAPE_CODE, answer, |body| {
            Ok(YmixStationPlaylist {
                pver: models::long(body, "pver")?,
                videos: models::objects(body, "videos").map(station_models::station_video).collect::<Result<_, _>>()?,
            })
        })
    }

    async fn add_station_videos(&self, token: &str, station_id: &str, videos: &[YmixVideoClaim]) -> YmixResult<i64> {
        let body = json!({ "videos": claims(videos) });
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        let answer = self.call(Method::POST, &format!("ymix/stations/{station_id}/videos"), options).await?;
        parse_as(STATION_SHAPE_CODE, answer, |body| models::long(body, "pver"))
    }

    async fn reorder_station(&self, token: &str, station_id: &str, pver: i64, video_ids: &[String]) -> YmixResult<i64> {
        let body = json!({ "pver": pver, "videoIds": video_ids });
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        let answer = self.call(Method::PUT, &format!("ymix/stations/{station_id}/playlist"), options).await?;
        parse_as(STATION_SHAPE_CODE, answer, |body| models::long(body, "pver"))
    }

    async fn jump_station(&self, token: &str, station_id: &str, video_id: &str) -> YmixResult<()> {
        let body = json!({ "videoId": video_id });
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        self.call(Method::POST, &format!("ymix/stations/{station_id}/jump"), options).await?;
        Ok(())
    }

    async fn go_live(&self, token: &str, station_id: &str) -> YmixResult<YmixStationLive> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        let answer = self.call(Method::POST, &format!("ymix/stations/{station_id}/live"), options).await?;
        parse_as(STATION_SHAPE_CODE, answer, |body| {
            Ok(YmixStationLive {
                station: station_models::my_station(object_or_none(body, "station").ok_or("no station")?)?,
                me: models::me(object_or_none(body, "me").ok_or("no me")?)?,
            })
        })
    }

    async fn stop_station(&self, token: &str, station_id: &str) -> YmixResult<YmixMyStation> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        my_station_answer(self.call(Method::POST, &format!("ymix/stations/{station_id}/stop"), options).await?)
    }

    async fn delete_station(&self, token: &str, station_id: &str) -> YmixResult<()> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        self.call(Method::DELETE, &format!("ymix/stations/{station_id}"), options).await?;
        Ok(())
    }

    async fn live(&self, origin: &str, authorization: Option<&str>) -> YmixResult<LiveSocket> {
        let mut url = self.url("ymix/live", &[], Some(origin))?;
        let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
        url.set_scheme(scheme).map_err(|()| YmixError::InvalidUrl(origin.to_owned()))?;
        let socket_error = |source| YmixError::Socket { status: None, source };
        let mut request = url.as_str().into_client_request().map_err(socket_error)?;
        let header = |value: &str| {
            HeaderValue::from_str(value).map_err(|error| socket_error(tungstenite::Error::HttpFormat(error.into())))
        };
        request.headers_mut().insert("x-os", header(&self.os)?);
        if let Some(authorization) = authorization {
            request.headers_mut().insert("authorization", header(authorization)?);
        }
        let connector = Connector::Rustls(
            tls_config()
                .map_err(|error| YmixError::Socket { status: None, source: tungstenite::Error::Tls(error.into()) })?,
        );
        match tokio_tungstenite::connect_async_tls_with_config(request, None, false, Some(connector)).await {
            Ok((socket, _)) => Ok(socket),
            Err(tungstenite::Error::Http(response)) => {
                let status = response.status().as_u16();
                Err(YmixError::Socket { status: Some(status), source: tungstenite::Error::Http(response) })
            }
            Err(error) => Err(socket_error(error)),
        }
    }
}

fn station_like(answer: Option<JsonObject>) -> YmixResult<YmixStationLike> {
    parse_as(STATION_SHAPE_CODE, answer, |body| {
        Ok(YmixStationLike { likes: models::int(body, "likes")?, liked: models::boolean(body, "liked")? })
    })
}

fn my_station_answer(answer: Option<JsonObject>) -> YmixResult<YmixMyStation> {
    parse_as(STATION_SHAPE_CODE, answer, |body| {
        station_models::my_station(object_or_none(body, "station").ok_or("no station")?)
    })
}

fn claims(videos: &[YmixVideoClaim]) -> Value {
    Value::Array(
        videos
            .iter()
            .map(|claim| {
                json!({
                    "videoId": claim.video_id,
                    "title": claim.title,
                    "channel": claim.channel,
                    "durationMs": claim.duration_ms,
                    "live": claim.live,
                })
            })
            .collect(),
    )
}

/// The trust reqwest's `rustls` feature uses: aws-lc-rs and the OS's verifier.
fn tls_config() -> Result<Arc<rustls::ClientConfig>, rustls::Error> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    if let Some(config) = CONFIG.get() {
        return Ok(config.clone());
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = rustls_platform_verifier::Verifier::new(provider.clone())?;
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    Ok(CONFIG.get_or_init(|| Arc::new(config)).clone())
}

async fn read_object(response: reqwest::Response) -> Result<JsonObject, BoxError> {
    let bytes = response.bytes().await?;
    Ok(serde_json::from_slice(&bytes)?)
}

async fn answer(response: reqwest::Response) -> YmixResult<Option<JsonObject>> {
    let status = response.status();
    if status.is_success() {
        if status.as_u16() == 204 {
            return Ok(None);
        }
        return read_object(response).await.map(Some).map_err(|cause| {
            YmixError::technical("R33004", format!("ymix service: {} body is not JSON", status.as_u16()), Some(cause))
        });
    }
    let gateway = matches!(status.as_u16(), 502..=504);
    let failure = match read_object(response).await {
        Ok(failure) => failure,
        Err(_) if gateway => return Err(YmixError::Gateway { status: status.as_u16() }),
        Err(cause) => {
            return Err(YmixError::technical(
                "R33001",
                format!("ymix service answered {} without a JSON reason", status.as_u16()),
                Some(cause),
            ));
        }
    };
    let reason = string_or_none(&failure, "error");
    if let (428, Some("captcha"), Some(ticket)) =
        (status.as_u16(), reason.as_deref(), string_or_none(&failure, "captcha"))
    {
        return Err(YmixError::CaptchaRequired(ticket));
    }
    match reason {
        Some(reason) => Err(YmixError::Refusal(YmixRefusal {
            reason,
            status: status.as_u16(),
            until: models::long_or_none(&failure, "until"),
            video_ids: station_models::strings(models::array_or_none(&failure, "videoIds")),
            min: models::int_or_none(&failure, "min"),
            max: models::int_or_none(&failure, "max"),
        })),
        None if gateway => Err(YmixError::Gateway { status: status.as_u16() }),
        None => Err(YmixError::technical(
            "R33002",
            format!("ymix service answered {} without a reason", status.as_u16()),
            None,
        )),
    }
}

/// A success body that lacks what the contract promises is a service bug, worth its own code.
fn parse<T>(body: Option<JsonObject>, read: impl FnOnce(&JsonObject) -> Result<T, String>) -> YmixResult<T> {
    parse_as(SHAPE_CODE, body, read)
}

fn parse_as<T>(
    code: &'static str,
    body: Option<JsonObject>,
    read: impl FnOnce(&JsonObject) -> Result<T, String>,
) -> YmixResult<T> {
    body.ok_or_else(|| "empty body".to_owned()).and_then(|body| read(&body)).map_err(|shape| {
        YmixError::technical(code, "ymix service: unexpected answer shape".to_owned(), Some(shape.into()))
    })
}
