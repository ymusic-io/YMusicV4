//! SponsorBlock: arms the current item's skip spans, keyed by its YouTube id so downloaded files
//! skip too. Off when the setting is, or for a whitelisted video. A track that is a ymix room's play
//! ([`crate::ymix_live::ymix_play_video_id`]) is left alone: `ymix_live` arms the room's own intro/outro
//! skips on it. A cache younger than 6 minutes is reused; a failed fetch falls back to a stale cache.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use ym_common::log::{Logger, now_millis};
use ym_history::sponsor::{Segment, SponsorBlockStore};
use ym_remote_config::RemoteConfig;
use ym_settings::SettingsStore;

use crate::graph::{AppGraph, on_core};
use crate::playback::{Playback, QueueItem};

pub const SPONSOR_BLOCK_KEY: &str = "playback.sponsorBlock";
const CACHE_TTL: Duration = Duration::from_secs(6 * 60);
/// The JVM app's `DefaultSkipSegmentColor`.
const SKIP_SEGMENT_COLOR: u32 = 0xFFC107;
/// gpui-component's slider: a 6 high bar centered in its track, a 16 wide thumb.
const SLIDER_BAR_HEIGHT: f32 = 6.;
const THUMB_RADIUS: f32 = 8.;

struct Handle(WeakEntity<SponsorBlock>);

impl Global for Handle {}

pub struct SponsorBlock {
    playback: Entity<Playback>,
    armed_for: Option<String>,
    /// The room's play when `armed_for` was seen: a track that is it is left to live mode.
    room_video_id: Option<String>,
    /// The current item's YouTube id and whether it is whitelisted; None while SponsorBlock is
    /// off, the item has no YouTube id, or SponsorBlock has no segments for it (nothing to toggle).
    pub current: Option<(String, bool)>,
    _observe: Subscription,
    _observe_live: Subscription,
}

impl SponsorBlock {
    pub fn new(playback: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&playback, |sponsor, playback, cx| sponsor.observe(&playback, cx));
        let observe_live = crate::ymix_live::observe_live(cx, |sponsor: &mut Self, cx| {
            let playback = sponsor.playback.clone();
            sponsor.observe(&playback, cx);
        });
        cx.set_global(Handle(cx.entity().downgrade()));
        Self {
            playback,
            armed_for: None,
            room_video_id: None,
            current: None,
            _observe: observe,
            _observe_live: observe_live,
        }
    }

    fn rearm(&mut self, cx: &mut Context<Self>) {
        self.armed_for = None;
        let playback = self.playback.clone();
        self.observe(&playback, cx);
    }

    fn observe(&mut self, playback: &Entity<Playback>, cx: &mut Context<Self>) {
        let Some(item) = playback.read(cx).current().cloned() else { return };
        let key = item.key();
        let room_video_id = crate::ymix_live::ymix_play_video_id(cx).map(str::to_owned);
        if self.armed_for.as_deref() == Some(key.as_str()) && self.room_video_id == room_video_id {
            return;
        }
        self.armed_for = Some(key.clone());
        self.room_video_id = room_video_id;
        if self.current.take().is_some() {
            cx.notify();
        }
        let Some(video_id) = youtube_id(&item) else { return };
        if self.room_video_id.as_deref() == Some(video_id.as_str()) {
            return;
        }
        let graph = cx.global::<AppGraph>();
        let (store, remote, settings, log) = (
            graph.sponsor_block.clone(),
            graph.remote.clone(),
            graph.settings.clone(),
            graph.log.fork("sponsor-block"),
        );
        let id = video_id.clone();
        let load = on_core(cx, async move { segments_for(&id, store, remote, settings, &log).await });
        let target = self.playback.downgrade();
        cx.spawn(async move |this, cx| {
            let Some(armed) = load.await else { return };
            let (whitelisted, segments) = armed.unwrap_or_default();
            let spans = segments
                .iter()
                .map(|segment| ((segment.start_time * 1000.0) as i64, (segment.end_time * 1000.0) as i64))
                .collect();
            this.update(cx, |sponsor, cx| {
                // Read at the source: the room's play may have been armed since this load began.
                let room_play = crate::ymix_live::ymix_play_video_id(cx) == Some(video_id.as_str());
                if sponsor.armed_for.as_deref() != Some(key.as_str()) || room_play {
                    return;
                }
                target
                    .update(cx, |playback, cx| {
                        playback.set_skip_segments(key.clone(), spans);
                        cx.notify();
                    })
                    .ok();
                sponsor.current = (whitelisted || !segments.is_empty()).then_some((video_id, whitelisted));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Turns SponsorBlock off (`whitelisted`) or back on for the current video, then re-arms it
    /// from the store, so a failed write shows the stored state again.
    pub fn set_whitelisted(&mut self, whitelisted: bool, cx: &mut Context<Self>) {
        let Some((video_id, _)) = self.current.clone() else { return };
        self.current = Some((video_id.clone(), whitelisted));
        cx.notify();
        let graph = cx.global::<AppGraph>();
        let (store, log) = (graph.sponsor_block.clone(), graph.log.fork("sponsor-block"));
        let write = on_core(cx, async move {
            match tokio::task::spawn_blocking(move || store.set_whitelisted(&video_id, whitelisted)).await {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => log.warn("R90021 sponsorblock whitelist not saved", Some(&error)),
                Err(error) => log.warn("R90021 sponsorblock whitelist not saved", Some(&error)),
            }
        });
        cx.spawn(async move |this, cx| {
            write.await;
            this.update(cx, |sponsor, cx| sponsor.rearm(cx)).ok();
        })
        .detach();
    }
}

/// The SponsorBlock setting was saved: the current item is armed again under it, so turning it off
/// stops skipping at once (the JVM SponsorBlockCoordinator follows the setting).
pub fn setting_changed(cx: &mut App) {
    let Some(sponsor) = cx.try_global::<Handle>().map(|handle| handle.0.clone()) else { return };
    sponsor.update(cx, |sponsor, cx| sponsor.rearm(cx)).ok();
}

/// SponsorBlock spans (start, end ms) as track fractions (the JVM app's `skipSegmentFractions`): one
/// ending within a second of the end runs to it.
fn segment_fractions(segments: &[(i64, i64)], duration_ms: i64) -> Vec<(f32, f32)> {
    if duration_ms <= 0 {
        return Vec::new();
    }
    let fraction = |ms: i64| (ms as f32 / duration_ms as f32).clamp(0., 1.);
    segments
        .iter()
        .map(|&(start, end)| (fraction(start), if end >= duration_ms - 1_000 { 1. } else { fraction(end) }))
        .filter(|(start, end)| end > start)
        .collect()
}

/// The skip spans painted over a gpui-component slider's bar and played fill, as the JVM
/// `SlimSeekBar` paints them, leaving a gap around the thumb at `thumb` (0..1). A child of the
/// slider's `relative()` parent, after the slider.
pub fn skip_marks(segments: &[(i64, i64)], duration_ms: i64, thumb: f32) -> Div {
    let segments = segment_fractions(segments, duration_ms);
    let marks = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let width = f32::from(bounds.size.width);
            let thumb_x = width * thumb;
            let radius = px(SLIDER_BAR_HEIGHT / 2.);
            for &(start, end) in &segments {
                let (left, right) = (width * start, width * end);
                for (from, to) in [(left, right.min(thumb_x - THUMB_RADIUS)), (left.max(thumb_x + THUMB_RADIUS), right)]
                {
                    if to <= from {
                        continue;
                    }
                    let (left_round, right_round) = (from <= 0., to >= width);
                    let corners = Corners {
                        top_left: if left_round { radius } else { px(0.) },
                        bottom_left: if left_round { radius } else { px(0.) },
                        top_right: if right_round { radius } else { px(0.) },
                        bottom_right: if right_round { radius } else { px(0.) },
                    };
                    let mark = Bounds::new(
                        point(bounds.left() + px(from), bounds.top()),
                        size(px(to - from), bounds.size.height),
                    );
                    window.paint_quad(fill(mark, rgb(SKIP_SEGMENT_COLOR)).corner_radii(corners));
                }
            }
        },
    )
    .w_full()
    .h(px(SLIDER_BAR_HEIGHT));
    div().absolute().inset_0().flex().items_center().child(marks)
}

fn youtube_id(item: &QueueItem) -> Option<String> {
    item.video_id().map(str::to_owned).or_else(|| item.youtube_vid.clone())
}

/// Whether the video is whitelisted, and the spans to skip (empty when whitelisted or unknown);
/// None while the setting is off.
async fn segments_for(
    video_id: &str,
    store: Arc<SponsorBlockStore>,
    remote: Arc<RemoteConfig>,
    settings: Arc<dyn SettingsStore>,
    log: &Logger,
) -> Option<(bool, Vec<Segment>)> {
    let enabled = settings.get_raw(SPONSOR_BLOCK_KEY).ok().flatten().is_none_or(|value| value != "false");
    if !enabled {
        return None;
    }
    let id = video_id.to_owned();
    let local = {
        let store = store.clone();
        tokio::task::spawn_blocking(move || {
            Ok::<_, ym_history::StoreError>((store.is_whitelisted(&id)?, store.cached(&id)?))
        })
        .await
        .map_err(|error| error.to_string())
        .and_then(|result| result.map_err(|error| error.to_string()))
    };
    let cached = match local {
        Ok((true, _)) => return Some((true, Vec::new())),
        Ok((false, cached)) => cached,
        Err(message) => {
            log.warn(&format!("sponsorblock cache read failed: {message}"), None);
            None
        }
    };
    if let Some(cached) = &cached
        && now_millis() - cached.updated_at < CACHE_TTL.as_millis() as i64
    {
        return Some((false, cached.segments.clone()));
    }
    let segments = match remote.skip_segments(video_id).await {
        Ok(fetched) => {
            let segments: Vec<Segment> = fetched
                .into_iter()
                .map(|segment| Segment {
                    start_time: segment.start_time,
                    end_time: segment.end_time,
                    category: segment.category,
                    video_duration: segment.video_duration,
                })
                .collect();
            let (id, rows, write_log) = (video_id.to_owned(), segments.clone(), log.clone());
            tokio::task::spawn_blocking(move || {
                if let Err(error) = store.cache(&id, &rows) {
                    write_log.warn("sponsorblock cache write failed", Some(&error));
                }
            });
            segments
        }
        // A build without the config service has no SponsorBlock source.
        Err(ym_remote_config::ServiceError::NoService) => cached.map(|cached| cached.segments).unwrap_or_default(),
        Err(error) => {
            log.warn("sponsorblock segments unavailable", Some(&error));
            cached.map(|cached| cached.segments).unwrap_or_default()
        }
    };
    Some((false, segments))
}
