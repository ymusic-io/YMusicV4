//! A station's video ids for the queue's Save as YouTube playlist, its videos for the playlist download page, and the
//! Now Playing queue made into a station (the JVM `YmixStationConvert.kt`).

use std::collections::HashSet;
use std::ops::Add;
use std::sync::Arc;

use futures::future::BoxFuture;
use gpui_kit::Context;
use ym_common::log::Logger;
use ym_engine::yt::{YtFeedItem, YtFeedPage, YtSection, YtThumb};
use ym_engine::{DynamicEngine, EngineError, EngineManager};
use ym_store::MediaItem;
use ym_ymix::{YmixResult, YmixStationVideos, YmixStations, YmixTrack, YmixVideoClaim};

use crate::mini_player::clock;
use crate::playback::QueueItem;
use crate::playlist_download::PlaylistDownload;
use crate::ymix_live::ymix_thumbnail_url;
use crate::ymix_station_create::PageFetch;
use crate::ymix_station_editor::MAX_VIDEOS;
use crate::ymix_view::no_code_text;

/// The ids of `station_id`'s videos in station order, the videos it skips left out: what saving a station hands to the
/// queue's Save as YouTube playlist (`yt_playlist::CreatePlaylist::open`).
pub(crate) async fn station_video_ids(stations: &YmixStations, station_id: &str) -> YmixResult<Vec<String>> {
    Ok(stations.videos(station_id).await?.videos.into_iter().map(|video| video.video_id).collect())
}

/// A station's `videos` (from `YmixStations::videos`) as the playlist download page (the JVM `stationDownloadPager`): one
/// page holding all of them, with no source and no continuation, so the page has no Load more.
pub(crate) fn station_download(videos: &YmixStationVideos, cx: &mut Context<PlaylistDownload>) -> PlaylistDownload {
    let items = videos.videos.iter().map(feed_item).collect();
    let page = YtFeedPage { sections: vec![YtSection { items, ..Default::default() }], ..Default::default() };
    PlaylistDownload::new(None, videos.title.clone(), &page, cx)
}

fn feed_item(track: &YmixTrack) -> YtFeedItem {
    YtFeedItem {
        kind: "video".to_owned(),
        id: track.video_id.clone(),
        title: track.title.clone(),
        subtitle_line1: Some(track.channel.clone()),
        channel_title: Some(track.channel.clone()),
        thumbs: vec![YtThumb { url: ymix_thumbnail_url(&track.video_id), w: None, h: None }],
        duration: Some(clock(track.duration_ms)),
        duration_ms: Some(track.duration_ms),
        ..Default::default()
    }
}

/// Where a new station's videos came from: a playlist by its name, or the Now Playing queue (the JVM `StationOrigin`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum StationOrigin {
    Playlist(String),
    Queue,
}

/// What a station is made from: the first [`MAX_VIDEOS`] `videos`, and what was left out: `live` streams,
/// `not_youtube` songs that are files on the device, and `past_limit` videos past the station's limit.
#[derive(Clone, Debug, Default)]
pub(crate) struct StationVideos {
    pub(crate) videos: Vec<YmixVideoClaim>,
    pub(crate) live: usize,
    pub(crate) not_youtube: usize,
    pub(crate) past_limit: usize,
}

/// A new station's start: its `title` (empty for the queue), where its videos came from (`origin`), and the videos.
/// From a YouTube playlist, `read` counts the playlist's videos read so far and `rest` reads its next page.
#[derive(Clone, Debug)]
pub(crate) struct StationDraft {
    pub(crate) title: String,
    pub(crate) origin: StationOrigin,
    pub(crate) videos: StationVideos,
    pub(crate) read: Option<usize>,
    pub(crate) rest: Option<PlaylistRest>,
}

impl Add<PlaylistPage> for StationDraft {
    type Output = StationDraft;

    /// This draft with `page` read after it.
    fn add(mut self, page: PlaylistPage) -> StationDraft {
        self.videos.videos.extend(page.videos.videos);
        self.videos.live += page.videos.live;
        self.videos.not_youtube += page.videos.not_youtube;
        self.videos.past_limit += page.videos.past_limit;
        self.read = Some(self.read.unwrap_or(0) + page.read);
        self.rest = page.rest;
        self
    }
}

type NextPage =
    Arc<dyn Fn(HashSet<String>, usize) -> BoxFuture<'static, Result<PlaylistPage, StationDraftError>> + Send + Sync>;

/// The rest of the YouTube playlist a new station was made from: [`Self::next`] reads its next page.
#[derive(Clone)]
pub(crate) struct PlaylistRest {
    next: NextPage,
}

impl PlaylistRest {
    /// The next page's videos past the `held` ones, as many as there is `room` for.
    pub(crate) fn next(
        &self,
        held: HashSet<String>,
        room: usize,
    ) -> BoxFuture<'static, Result<PlaylistPage, StationDraftError>> {
        (self.next)(held, room)
    }
}

impl std::fmt::Debug for PlaylistRest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("PlaylistRest").finish_non_exhaustive()
    }
}

/// A playlist page read for a new station: the `videos` it adds, the playlist videos it held (`read`), and the `rest`.
pub(crate) struct PlaylistPage {
    pub(crate) videos: StationVideos,
    pub(crate) read: usize,
    pub(crate) rest: Option<PlaylistRest>,
}

/// Why a new station's start could not be read: YouTube's pages or a video's details, or the Library.
#[derive(Debug)]
pub(crate) enum StationDraftError {
    Engine(EngineError),
    Library(Box<dyn std::error::Error + Send + Sync>),
}

impl StationDraftError {
    /// Logged where the read failed: a network failure as a warning, anything else captured.
    pub(crate) fn log(&self, log: &Logger, message: &str) {
        match self {
            Self::Engine(error) => crate::feed::capture_unless_environmental(log, error, message),
            Self::Library(error) => log.capture_error(message, error.as_ref()),
        }
    }

    /// What the user sees: the engine's category or code, else the code of a failure without one.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Engine(error) => crate::feed::error_text(error),
            Self::Library(_) => no_code_text(),
        }
    }
}

/// One song of a playlist or the queue: its YouTube `video_id` (`None` for a file on the device), and what is known of
/// it.
struct StationCandidate {
    video_id: Option<String>,
    title: String,
    channel: String,
    duration_ms: i64,
    live: bool,
}

/// `candidates` as a station's videos: in order, each once and none of the `held` ones, as many as there is `room`
/// for. A song with no title or length is read from YouTube, and left out when YouTube has no such video or it turns
/// out live.
async fn station_videos(
    candidates: Vec<StationCandidate>,
    engine: &DynamicEngine,
    log: &Logger,
    held: HashSet<String>,
    room: usize,
) -> Result<StationVideos, EngineError> {
    let mut seen = held;
    let mut made = StationVideos::default();
    for candidate in candidates {
        let Some(video_id) = candidate.video_id else {
            made.not_youtube += 1;
            continue;
        };
        if candidate.live {
            made.live += 1;
            continue;
        }
        if !seen.insert(video_id.clone()) {
            continue;
        }
        if made.videos.len() >= room {
            made.past_limit += 1;
        } else if candidate.duration_ms > 0 && !candidate.title.is_empty() {
            made.videos.push(YmixVideoClaim {
                video_id,
                title: candidate.title,
                channel: candidate.channel,
                duration_ms: candidate.duration_ms,
                live: false,
            });
        } else {
            let meta = engine.video_meta(&video_id, log).await?;
            if meta.live {
                made.live += 1;
            } else if !meta.not_found && meta.duration_ms > 0 {
                made.videos.push(YmixVideoClaim {
                    video_id,
                    title: if meta.title.is_empty() { candidate.title } else { meta.title },
                    channel: if meta.channel.is_empty() { candidate.channel } else { meta.channel },
                    duration_ms: meta.duration_ms,
                    live: false,
                });
            }
        }
    }
    Ok(made)
}

/// The Now Playing `queue` made into a station: no title, the songs with a YouTube video.
pub(crate) async fn queue_station_draft(
    queue: &[QueueItem],
    engine: &DynamicEngine,
    log: &Logger,
) -> Result<StationDraft, StationDraftError> {
    let candidates = queue
        .iter()
        .map(|item| StationCandidate {
            video_id: item.video_id().or(item.youtube_vid.as_deref()).map(str::to_owned),
            title: item.title.clone(),
            channel: item.artist.clone().unwrap_or_default(),
            duration_ms: item.duration_ms.unwrap_or(0),
            live: item.live,
        })
        .collect();
    let videos =
        station_videos(candidates, engine, log, HashSet::new(), MAX_VIDEOS).await.map_err(StationDraftError::Engine)?;
    Ok(StationDraft { title: String::new(), origin: StationOrigin::Queue, videos, read: None, rest: None })
}

/// A YouTube playlist page made into a station, titled `name`: the videos it shows (`first`); the pages after
/// `continuation` are read with `fetch` one at a time, when the creator asks for more.
pub(crate) async fn youtube_station_draft(
    name: String,
    first: Vec<YtFeedItem>,
    continuation: Option<String>,
    fetch: PageFetch,
    engines: Arc<EngineManager>,
    log: &Logger,
) -> Result<StationDraft, StationDraftError> {
    let videos: Vec<StationCandidate> = first.into_iter().filter(|item| item.kind == "video").map(candidate).collect();
    let read = videos.len();
    let videos = station_videos(videos, &engines.current(), log, HashSet::new(), MAX_VIDEOS)
        .await
        .map_err(StationDraftError::Engine)?;
    Ok(StationDraft {
        title: name.clone(),
        origin: StationOrigin::Playlist(name),
        videos,
        read: Some(read),
        rest: playlist_rest(continuation, fetch, engines, log.clone()),
    })
}

fn playlist_rest(
    continuation: Option<String>,
    fetch: PageFetch,
    engines: Arc<EngineManager>,
    log: Logger,
) -> Option<PlaylistRest> {
    let token = continuation?;
    let next: NextPage = Arc::new(move |held, room| {
        let (token, fetch, engines, log) = (token.clone(), fetch.clone(), engines.clone(), log.clone());
        Box::pin(async move {
            let page = fetch(token.clone()).await.map_err(StationDraftError::Engine)?;
            let videos: Vec<StationCandidate> = page
                .sections
                .into_iter()
                .flat_map(|section| section.items)
                .filter(|item| item.kind == "video")
                .map(candidate)
                .collect();
            let read = videos.len();
            let following = page.continuation.filter(|following| *following != token);
            let videos = station_videos(videos, &engines.current(), &log, held, room)
                .await
                .map_err(StationDraftError::Engine)?;
            Ok(PlaylistPage { videos, read, rest: playlist_rest(following, fetch, engines, log) })
        })
    });
    Some(PlaylistRest { next })
}

fn candidate(item: YtFeedItem) -> StationCandidate {
    StationCandidate {
        channel: item.channel_title.or(item.subtitle_line1).unwrap_or_default(),
        video_id: Some(item.id),
        title: item.title,
        duration_ms: item.duration_ms.unwrap_or(0),
        live: item.live,
    }
}

/// A Library playlist (`songs`, in its order) made into a station, titled `name`: the songs downloaded from YouTube.
pub(crate) async fn library_station_draft(
    name: String,
    songs: Vec<MediaItem>,
    engine: &DynamicEngine,
    log: &Logger,
) -> Result<StationDraft, StationDraftError> {
    let candidates = songs
        .into_iter()
        .map(|song| StationCandidate {
            video_id: song.youtube_vid,
            title: song.title,
            channel: song.artist.unwrap_or_default(),
            duration_ms: song.duration_ms.unwrap_or(0),
            live: false,
        })
        .collect();
    let videos =
        station_videos(candidates, engine, log, HashSet::new(), MAX_VIDEOS).await.map_err(StationDraftError::Engine)?;
    Ok(StationDraft { title: name.clone(), origin: StationOrigin::Playlist(name), videos, read: None, rest: None })
}
