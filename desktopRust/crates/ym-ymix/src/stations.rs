use std::sync::Arc;

use ym_ymusic_account::YmusicAccounts;

use crate::api::{HttpYmixApi, YmixApi, YmixError, YmixRefusal, YmixResult};
use crate::models::YmixPage;
use crate::room::YmixRoom;
use crate::station_models::{
    YmixMyStation, YmixMyStations, YmixStation, YmixStationCountries, YmixStationDetail, YmixStationEdit,
    YmixStationLike, YmixStationPlaylist, YmixStationSearch, YmixStationSort, YmixStationVideos, YmixVideoClaim,
};

const MIN_QUERY_CODE_POINTS: usize = 2;
const MAX_QUERY_CODE_POINTS: usize = 100;

/// Stations over REST (docs/ymix/station-protocol.md; the JVM `YmixStations`): browsing them, liking them,
/// and the creator's own. Listening goes through [`YmixRoom::join`] with the station's id. Browsing sends
/// the session when there is one; the creator's calls and likes need it, and an `unauthorized` answer ends
/// it ([`YmusicAccounts::session_ended`]).
pub struct YmixStations<Api = HttpYmixApi> {
    api: Api,
    accounts: Option<Arc<YmusicAccounts>>,
    room: Arc<YmixRoom<Api>>,
}

impl<Api: YmixApi + 'static> YmixStations<Api> {
    pub fn new(api: Api, accounts: Option<Arc<YmusicAccounts>>, room: Arc<YmixRoom<Api>>) -> Self {
        Self { api, accounts, room }
    }

    /// On-air stations in `sort` order from `offset` (a page's `next`, `None` for the first); `country`'s
    /// only when given.
    pub async fn list(
        &self,
        sort: YmixStationSort,
        country: Option<&str>,
        offset: Option<&str>,
    ) -> YmixResult<YmixPage<YmixStation>> {
        self.maybe_authed(|token| async move { self.api.stations(token.as_deref(), sort, country, offset).await }).await
    }

    pub async fn countries(&self) -> YmixResult<YmixStationCountries> {
        self.maybe_authed(|token| async move { self.api.station_countries(token.as_deref()).await }).await
    }

    /// On-air stations by title or by a song in them; a `query` under 2 characters finds nothing, past 100
    /// it is cut.
    pub async fn search(&self, query: &str) -> YmixResult<YmixStationSearch> {
        let Some(text) = search_text(query) else {
            return Ok(YmixStationSearch { stations: Vec::new(), with_song: Vec::new() });
        };
        let text = text.as_str();
        self.maybe_authed(|token| async move { self.api.search_stations(token.as_deref(), text).await }).await
    }

    /// On-air stations whose playlist holds a song whose title matches `query`, at most 10, the most liked
    /// first; `query` within [`Self::search`]'s limits.
    pub async fn search_songs(&self, query: &str) -> YmixResult<Vec<crate::station_models::YmixStationSongs>> {
        let Some(text) = search_text(query) else { return Ok(Vec::new()) };
        let text = text.as_str();
        self.maybe_authed(|token| async move { self.api.search_station_songs(token.as_deref(), text).await }).await
    }

    /// Any station, off air too, and whether the signed-in account likes it.
    pub async fn get(&self, station_id: &str) -> YmixResult<YmixStationDetail> {
        self.maybe_authed(|token| async move { self.api.station(token.as_deref(), station_id).await }).await
    }

    /// Any station's playlist to save as a playlist, signed in or not.
    pub async fn videos(&self, station_id: &str) -> YmixResult<YmixStationVideos> {
        self.maybe_authed(|token| async move { self.api.station_videos(token.as_deref(), station_id).await }).await
    }

    /// Signed out, refused `unauthorized`: liking takes an account.
    pub async fn like(&self, station_id: &str) -> YmixResult<YmixStationLike> {
        self.authed(async |token| self.api.like_station(&token, station_id).await).await
    }

    pub async fn unlike(&self, station_id: &str) -> YmixResult<YmixStationLike> {
        self.authed(async |token| self.api.unlike_station(&token, station_id).await).await
    }

    /// The account's stations, on air first, and what going live takes for one not yet created.
    pub async fn mine(&self) -> YmixResult<YmixMyStations> {
        self.authed(async |token| self.api.my_stations(&token).await).await
    }

    /// A new station, off air until [`Self::go_live`], playing `videos` (1–200) in this order.
    pub async fn create(
        &self,
        title: &str,
        country: Option<&str>,
        videos: &[YmixVideoClaim],
    ) -> YmixResult<YmixMyStation> {
        self.authed(async |token| self.api.create_station(&token, title, country, videos).await).await
    }

    pub async fn edit(&self, station_id: &str, edit: &YmixStationEdit) -> YmixResult<YmixMyStation> {
        self.authed(async |token| self.api.edit_station(&token, station_id, edit).await).await
    }

    pub async fn playlist(&self, station_id: &str) -> YmixResult<YmixStationPlaylist> {
        self.authed(async |token| self.api.station_playlist(&token, station_id).await).await
    }

    /// Appends `videos`; those the playlist holds already are left out. The playlist's new pver.
    pub async fn add_videos(&self, station_id: &str, videos: &[YmixVideoClaim]) -> YmixResult<i64> {
        self.authed(async |token| self.api.add_station_videos(&token, station_id, videos).await).await
    }

    /// Makes `video_ids` the playlist's order (a video left out is removed), as edited from the playlist at
    /// `pver`; refused `stale` when it changed since: read it again. The playlist's new pver.
    pub async fn reorder(&self, station_id: &str, pver: i64, video_ids: &[String]) -> YmixResult<i64> {
        self.authed(async |token| self.api.reorder_station(&token, station_id, pver, video_ids).await).await
    }

    /// `video_id` plays now for everyone, and the order carries on from it.
    pub async fn jump(&self, station_id: &str, video_id: &str) -> YmixResult<()> {
        self.authed(async |token| self.api.jump_station(&token, station_id, video_id).await).await
    }

    /// On air. While another of the account's stations is on air, a station that hasn't paid before takes 1 bought
    /// ticket ([`YmixMyStation::live_cost`]), and is refused `no_ticket` without one. The account in the answer lands in
    /// [`YmixRoom::me`] at once.
    pub async fn go_live(&self, station_id: &str) -> YmixResult<YmixMyStation> {
        self.authed(async |token| {
            let live = self.api.go_live(&token, station_id).await?;
            if self.session_token().as_deref() == Some(token.as_str()) {
                self.room.apply_account(&live.me);
            }
            Ok(live.station)
        })
        .await
    }

    /// Off air; the running play finishes.
    pub async fn stop(&self, station_id: &str) -> YmixResult<YmixMyStation> {
        self.authed(async |token| self.api.stop_station(&token, station_id).await).await
    }

    /// The station, its playlist and its likes, for good.
    pub async fn delete(&self, station_id: &str) -> YmixResult<()> {
        self.authed(async |token| self.api.delete_station(&token, station_id).await).await
    }

    fn session_token(&self) -> Option<String> {
        self.accounts.as_ref().and_then(|accounts| accounts.session_token())
    }

    async fn authed<T>(&self, call: impl AsyncFnOnce(String) -> YmixResult<T>) -> YmixResult<T> {
        let (Some(accounts), Some(token)) = (&self.accounts, self.session_token()) else {
            return Err(YmixError::Refusal(YmixRefusal::new("unauthorized", 401)));
        };
        let result = call(token.clone()).await;
        if let Err(YmixError::Refusal(refusal)) = &result
            && refusal.reason == "unauthorized"
        {
            accounts.session_ended(&token).await;
        }
        result
    }

    /// With the session when there is one; a dead one ends and the call goes again without it.
    async fn maybe_authed<T, Call: Future<Output = YmixResult<T>>>(
        &self,
        call: impl Fn(Option<String>) -> Call,
    ) -> YmixResult<T> {
        let (Some(accounts), Some(token)) = (&self.accounts, self.session_token()) else { return call(None).await };
        match call(Some(token.clone())).await {
            Err(YmixError::Refusal(refusal)) if refusal.reason == "unauthorized" => {
                accounts.session_ended(&token).await;
            }
            result => return result,
        }
        call(None).await
    }
}

/// `query` trimmed and cut to its first [`MAX_QUERY_CODE_POINTS`]; `None` under [`MIN_QUERY_CODE_POINTS`].
fn search_text(query: &str) -> Option<String> {
    let text: String = query.trim().chars().take(MAX_QUERY_CODE_POINTS).collect();
    (text.chars().count() >= MIN_QUERY_CODE_POINTS).then_some(text)
}
