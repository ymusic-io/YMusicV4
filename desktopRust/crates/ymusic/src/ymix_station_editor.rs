//! The creator's working state (the JVM `YmixStationEditor.kt`): a station being made or edited, the account's own
//! stations, and how a creator's call fails for the user.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::*;
use rand::seq::SliceRandom;
use ym_common::log::Logger;
use ym_i18n::{Plural, Str, plural, t};
use ym_ymix::{
    YmixError, YmixMyStation, YmixMyStations, YmixRefusal, YmixResult, YmixStation, YmixStationEdit,
    YmixStationPlaylist, YmixStationVideo, YmixStationVideoState, YmixStations, YmixVideoClaim,
};

use crate::graph::on_core;
use crate::ymix_station_convert::{StationDraft, StationDraftError};
use crate::ymix_station_create::DraftRead;
use crate::ymix_view::{capture_unless_environmental, core, say, ymix_error_text};

pub(crate) const MIN_TITLE: usize = 2;
pub(crate) const MAX_TITLE: usize = 60;
pub(crate) const MAX_VIDEOS: usize = 200;
/// The videos that can play a station needs to go live.
pub(crate) const MIN_LIVE_VIDEOS: usize = 15;

/// A playlist row being edited: the claim it goes in with, and the service's check of it once it is in a station.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DraftVideo {
    pub(crate) claim: YmixVideoClaim,
    pub(crate) state: YmixStationVideoState,
    pub(crate) blocked_in: Vec<String>,
}

impl DraftVideo {
    pub(crate) fn new(claim: YmixVideoClaim) -> Self {
        Self { claim, state: YmixStationVideoState::Unknown, blocked_in: Vec::new() }
    }

    pub(crate) fn video_id(&self) -> &str {
        &self.claim.video_id
    }
}

fn draft(video: &YmixStationVideo) -> DraftVideo {
    DraftVideo {
        claim: YmixVideoClaim {
            video_id: video.track.video_id.clone(),
            title: video.track.title.clone(),
            channel: video.track.channel.clone(),
            duration_ms: video.track.duration_ms,
            live: false,
        },
        state: video.state,
        blocked_in: video.blocked_in.clone(),
    }
}

/// A station being made (`station_id` `None` until it is saved) or its creator's edit of it: the title, country and
/// playlist as edited, beside what the service holds. Nothing is sent until [`Self::save`]; a new station is created
/// by it.
pub(crate) struct StationEditor {
    stations: Arc<YmixStations>,
    log: Logger,
    station_id: Option<String>,
    /// The service's last word on the station; `None` until read, and for one never saved.
    mine: Option<YmixMyStation>,
    title: String,
    pub(crate) country: Option<String>,
    videos: Vec<DraftVideo>,
    /// The playlist as the service holds it, and its version; empty and `None` for a station never saved.
    saved_ids: Vec<String>,
    pver: Option<i64>,
    saved_title: String,
    saved_country: Option<String>,
    loaded: bool,
    load_failure: Option<String>,
    /// What a new station made from a playlist or the queue was read from ([`Self::start_from`]): the editor's Made
    /// from note.
    made: Option<StationDraft>,
    reading: Option<DraftRead>,
    /// The next page of the playlist a new station was made from is being read ([`Self::load_more`]).
    loading_more: bool,
    /// A save, going live, stopping or deleting is on its way.
    busy: bool,
    loading: Option<Task<()>>,
}

impl StationEditor {
    pub(crate) fn new(
        stations: Arc<YmixStations>,
        log: Logger,
        station_id: Option<String>,
        seed: Option<&YmixStation>,
    ) -> Self {
        let title = seed.map(|seed| seed.title.clone()).unwrap_or_default();
        let country = seed.and_then(|seed| seed.country.clone());
        Self {
            stations,
            log,
            loaded: station_id.is_none(),
            station_id,
            mine: None,
            title: title.clone(),
            country: country.clone(),
            videos: Vec::new(),
            saved_ids: Vec::new(),
            pver: None,
            saved_title: title,
            saved_country: country,
            load_failure: None,
            made: None,
            reading: None,
            loading_more: false,
            busy: false,
            loading: None,
        }
    }

    pub(crate) fn station_id(&self) -> Option<&str> {
        self.station_id.as_deref()
    }

    pub(crate) fn mine(&self) -> Option<&YmixMyStation> {
        self.mine.as_ref()
    }

    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    pub(crate) fn videos(&self) -> &[DraftVideo] {
        &self.videos
    }

    pub(crate) fn loaded(&self) -> bool {
        self.loaded
    }

    pub(crate) fn load_failure(&self) -> Option<&str> {
        self.load_failure.as_deref()
    }

    pub(crate) fn busy(&self) -> bool {
        self.busy
    }

    pub(crate) fn made(&self) -> Option<&StationDraft> {
        self.made.as_ref()
    }

    pub(crate) fn loading_more(&self) -> bool {
        self.loading_more
    }

    /// The playlist a new station was made from has more pages, and the station has room for their videos.
    pub(crate) fn can_load_more(&self) -> bool {
        self.made.as_ref().is_some_and(|made| made.rest.is_some()) && self.videos.len() < MAX_VIDEOS
    }

    /// A new station with videos, but too few to go live: it saves as a draft for now.
    pub(crate) fn draft_only(&self) -> bool {
        self.is_new() && (1..MIN_LIVE_VIDEOS).contains(&self.playable_count())
    }

    pub(crate) fn is_new(&self) -> bool {
        self.station_id.is_none()
    }

    pub(crate) fn trimmed_title(&self) -> &str {
        self.title.trim()
    }

    pub(crate) fn title_valid(&self) -> bool {
        (MIN_TITLE..=MAX_TITLE).contains(&code_point_count(self.trimmed_title()))
    }

    pub(crate) fn dirty(&self) -> bool {
        self.trimmed_title() != self.saved_title
            || self.country != self.saved_country
            || !self.videos.iter().map(DraftVideo::video_id).eq(self.saved_ids.iter().map(String::as_str))
    }

    pub(crate) fn can_save(&self) -> bool {
        self.title_valid() && !self.videos.is_empty() && !self.busy
    }

    /// Videos that can play: what going live counts.
    pub(crate) fn playable_count(&self) -> usize {
        self.videos.iter().filter(|video| video.state.playable()).count()
    }

    pub(crate) fn total_ms(&self) -> i64 {
        self.videos.iter().map(|video| video.claim.duration_ms).sum()
    }

    /// A new station from a playlist or the queue: the editor loads until `read` has its title and videos.
    pub(crate) fn start_from(&mut self, read: DraftRead, cx: &mut Context<Self>) {
        self.reading = Some(read);
        self.loaded = false;
        self.load(cx);
    }

    /// Reads the station's playlist and the creator's view of it, or a new station's [`Self::start_from`].
    pub(crate) fn load(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.station_id.clone() else {
            self.read_draft(cx);
            return;
        };
        self.load_failure = None;
        let (stations, log) = (self.stations.clone(), self.log.clone());
        let read = on_core(cx, async move {
            let (playlist, all) = futures::join!(stations.playlist(&id), stations.mine());
            Ok::<_, YmixError>((playlist?, all?.stations.into_iter().find(|mine| mine.station.id == id)))
        });
        self.loading = Some(cx.spawn(async move |editor, cx| {
            let Some(result) = read.await else { return };
            editor
                .update(cx, |editor, cx| {
                    match result {
                        Ok((playlist, mine)) => {
                            editor.apply_playlist(playlist);
                            if let Some(mine) = mine {
                                editor.adopt(mine);
                            }
                            editor.loaded = true;
                        }
                        Err(error) => {
                            capture_unless_environmental(&log, &error, "ymix: station playlist failed");
                            editor.load_failure = Some(ymix_error_text(&error, false));
                        }
                    }
                    cx.notify();
                })
                .ok();
        }));
        cx.notify();
    }

    fn read_draft(&mut self, cx: &mut Context<Self>) {
        let Some(read) = self.reading.clone() else { return };
        self.load_failure = None;
        let (read, log) = (read(cx), self.log.clone());
        self.loading = Some(cx.spawn(async move |editor, cx| {
            let Some(result) = read.await else { return };
            editor
                .update(cx, |editor, cx| {
                    match result {
                        Ok(draft) => {
                            editor.type_title(&draft.title, cx);
                            editor.add(draft.videos.videos.clone(), cx);
                            editor.made = Some(draft);
                            editor.reading = None;
                            editor.loaded = true;
                        }
                        Err(error) => {
                            error.log(&log, "ymix: station draft failed");
                            editor.load_failure = Some(error.text());
                        }
                    }
                    cx.notify();
                })
                .ok();
        }));
        cx.notify();
    }

    /// The editor's page went: what [`Self::load`] was still reading stops.
    pub(crate) fn close(&mut self) {
        self.loading = None;
    }

    /// Reads the next page of the playlist a new station was made from and appends its videos; [`Self::made`] counts
    /// it. `None`: the app went away mid-call.
    pub(crate) async fn load_more(
        editor: &Entity<Self>,
        cx: &mut AsyncWindowContext,
    ) -> Option<Result<(), StationDraftError>> {
        let next = editor.update(cx, |editor, cx| {
            let rest = editor.made.as_ref()?.rest.clone()?;
            if editor.loading_more {
                return None;
            }
            editor.loading_more = true;
            cx.notify();
            let held = editor.videos.iter().map(|video| video.claim.video_id.clone()).collect();
            Some(rest.next(held, MAX_VIDEOS.saturating_sub(editor.videos.len())))
        });
        let Some(next) = next else { return Some(Ok(())) };
        let read = core(cx, next).await;
        editor.update(cx, |editor, cx| {
            editor.loading_more = false;
            cx.notify();
            Some(read?.map(|page| {
                editor.add(page.videos.videos.clone(), cx);
                editor.made = editor.made.take().map(|draft| draft + page);
            }))
        })
    }

    /// The title as typed, cut to [`MAX_TITLE`] code points; what the field should hold.
    pub(crate) fn type_title(&mut self, value: &str, cx: &mut Context<Self>) -> &str {
        self.title =
            if code_point_count(value) > MAX_TITLE { take_code_points(value, MAX_TITLE) } else { value.to_owned() };
        cx.notify();
        &self.title
    }

    pub(crate) fn set_country(&mut self, country: Option<String>, cx: &mut Context<Self>) {
        self.country = country;
        cx.notify();
    }

    /// Appends `claims` the playlist doesn't hold, live ones left out; the number left out because the station is
    /// full.
    pub(crate) fn add(&mut self, claims: Vec<YmixVideoClaim>, cx: &mut Context<Self>) -> usize {
        let mut held: HashSet<String> = self.videos.iter().map(|video| video.claim.video_id.clone()).collect();
        let fresh: Vec<YmixVideoClaim> =
            claims.into_iter().filter(|claim| !claim.live && held.insert(claim.video_id.clone())).collect();
        let room = MAX_VIDEOS.saturating_sub(self.videos.len());
        let left = fresh.len().saturating_sub(room);
        self.videos.extend(fresh.into_iter().take(room).map(DraftVideo::new));
        cx.notify();
        left
    }

    pub(crate) fn remove(&mut self, video_id: &str, cx: &mut Context<Self>) {
        self.videos.retain(|video| video.video_id() != video_id);
        cx.notify();
    }

    /// The JVM `move`.
    pub(crate) fn move_video(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from >= self.videos.len() || to >= self.videos.len() {
            return;
        }
        let video = self.videos.remove(from);
        self.videos.insert(to, video);
        cx.notify();
    }

    pub(crate) fn shuffle(&mut self, cx: &mut Context<Self>) {
        self.videos.shuffle(&mut rand::rng());
        cx.notify();
    }

    /// Runs `block` as the editor's one call at a time; it holds the editor, so leaving the screen doesn't cancel it.
    pub(crate) fn run<F>(editor: &Entity<Self>, window: &Window, cx: &mut App, block: F)
    where
        F: AsyncFnOnce(&mut AsyncWindowContext) + 'static,
    {
        if editor.read(cx).busy {
            return;
        }
        editor.update(cx, |editor, cx| {
            editor.busy = true;
            cx.notify();
        });
        let editor = editor.clone();
        window
            .spawn(cx, async move |cx| {
                block(cx).await;
                editor.update(cx, |editor, cx| {
                    editor.busy = false;
                    cx.notify();
                });
            })
            .detach();
    }

    /// Writes the edits; a new station is created with them. New videos that don't fit beside the saved ones go in
    /// after as many of those the draft dropped as make the room: no more, since an on-air station refuses a removal
    /// that leaves it too few to play. A `live` refusal takes those videos out of the draft before it goes on to the
    /// caller. `None`: the app went away mid-call.
    pub(crate) async fn save(editor: &Entity<Self>, cx: &mut AsyncWindowContext) -> Option<YmixResult<()>> {
        let result = Self::write(editor, cx).await?;
        if let Err(YmixError::Refusal(refusal)) = &result
            && refusal.reason == "live"
            && let Some(live) = refusal.video_ids.clone()
        {
            editor.update(cx, |editor, cx| {
                editor.videos.retain(|video| !live.contains(&video.claim.video_id));
                cx.notify();
            });
        }
        Some(result)
    }

    async fn write(editor: &Entity<Self>, cx: &mut AsyncWindowContext) -> Option<YmixResult<()>> {
        let (stations, id, name, country, saved_title, saved_country) = editor.read_with(cx, |editor, _| {
            (
                editor.stations.clone(),
                editor.station_id.clone(),
                editor.trimmed_title().to_owned(),
                editor.country.clone(),
                editor.saved_title.clone(),
                editor.saved_country.clone(),
            )
        });
        let Some(id) = id else {
            let sent: Vec<YmixVideoClaim> =
                editor.read_with(cx, |editor, _| editor.videos.iter().map(|video| video.claim.clone()).collect());
            let claims = sent.clone();
            let created =
                match core(cx, async move { stations.create(&name, country.as_deref(), &claims).await }).await? {
                    Ok(created) => created,
                    Err(error) => return Some(Err(error)),
                };
            editor.update(cx, |editor, cx| {
                editor.station_id = Some(created.station.id.clone());
                editor.adopt(created);
                editor.saved_ids = sent.into_iter().map(|claim| claim.video_id).collect();
                cx.notify();
            });
            return Some(Ok(()));
        };
        if name != saved_title || country != saved_country {
            let edit = YmixStationEdit {
                title: (name != saved_title).then(|| name.clone()),
                country: country.clone().filter(|_| country != saved_country),
                clear_country: country.is_none() && saved_country.is_some(),
            };
            let (stations, id) = (stations.clone(), id.clone());
            match core(cx, async move { stations.edit(&id, &edit).await }).await? {
                Ok(edited) => editor.update(cx, |editor, cx| {
                    editor.adopt(edited);
                    cx.notify();
                }),
                Err(error) => return Some(Err(error)),
            }
        }
        let (order, fresh, saved_ids) = editor.read_with(cx, |editor, _| {
            let held: HashSet<&str> = editor.saved_ids.iter().map(String::as_str).collect();
            let order: Vec<String> = editor.videos.iter().map(|video| video.claim.video_id.clone()).collect();
            let fresh: Vec<YmixVideoClaim> = editor
                .videos
                .iter()
                .filter(|video| !held.contains(video.video_id()))
                .map(|video| video.claim.clone())
                .collect();
            (order, fresh, editor.saved_ids.clone())
        });
        let overflow = (saved_ids.len() + fresh.len()).saturating_sub(MAX_VIDEOS);
        if overflow > 0 {
            let kept: HashSet<&str> = order.iter().map(String::as_str).collect();
            let dropped: HashSet<&str> =
                saved_ids.iter().map(String::as_str).filter(|id| !kept.contains(id)).take(overflow).collect();
            let room: Vec<String> = saved_ids.iter().filter(|id| !dropped.contains(id.as_str())).cloned().collect();
            if !room.is_empty()
                && let Err(error) = Self::reorder(editor, &id, room, cx).await?
            {
                return Some(Err(error));
            }
        }
        if !fresh.is_empty() {
            let (stations, id, claims) = (stations.clone(), id.clone(), fresh.clone());
            match core(cx, async move { stations.add_videos(&id, &claims).await }).await? {
                Ok(pver) => editor.update(cx, |editor, _| {
                    editor.pver = Some(pver);
                    editor.saved_ids.extend(fresh.into_iter().map(|claim| claim.video_id));
                }),
                Err(error) => return Some(Err(error)),
            }
        }
        if editor.read_with(cx, |editor, _| order != editor.saved_ids) {
            return Self::reorder(editor, &id, order, cx).await;
        }
        Some(Ok(()))
    }

    /// Makes `order` the saved playlist's. Refused `stale`, the playlist is read again: with the videos the editor
    /// held as saved (a video's check moves the version too), the rows take their new flags and the reorder goes once
    /// more on the new version; with other videos, the draft becomes the service's playlist and the refusal goes on.
    async fn reorder(
        editor: &Entity<Self>,
        id: &str,
        order: Vec<String>,
        cx: &mut AsyncWindowContext,
    ) -> Option<YmixResult<()>> {
        let (stations, pver) = editor.read_with(cx, |editor, _| (editor.stations.clone(), editor.pver));
        let (call_stations, call_id, ids) = (stations.clone(), id.to_owned(), order.clone());
        let reordered = core(cx, async move {
            let pver = match pver {
                Some(pver) => pver,
                None => call_stations.playlist(&call_id).await?.pver,
            };
            call_stations.reorder(&call_id, pver, &ids).await
        })
        .await?;
        let pver = match reordered {
            Ok(pver) => pver,
            Err(YmixError::Refusal(refusal)) if refusal.reason == "stale" => {
                let (reading, read_id) = (stations.clone(), id.to_owned());
                let playlist = match core(cx, async move { reading.playlist(&read_id).await }).await? {
                    Ok(playlist) => playlist,
                    Err(error) => return Some(Err(error)),
                };
                let same = editor.read_with(cx, |editor, _| {
                    let held: HashSet<&str> =
                        playlist.videos.iter().map(|video| video.track.video_id.as_str()).collect();
                    held == editor.saved_ids.iter().map(String::as_str).collect::<HashSet<_>>()
                });
                if !same {
                    editor.update(cx, |editor, cx| {
                        editor.apply_playlist(playlist);
                        cx.notify();
                    });
                    return Some(Err(YmixError::Refusal(refusal)));
                }
                let fresh_pver = playlist.pver;
                let rows: HashMap<&str, &YmixStationVideo> =
                    playlist.videos.iter().map(|row| (row.track.video_id.as_str(), row)).collect();
                editor.update(cx, |editor, cx| {
                    editor.pver = Some(fresh_pver);
                    for video in &mut editor.videos {
                        if let Some(row) = rows.get(video.claim.video_id.as_str()) {
                            video.state = row.state;
                            video.blocked_in = row.blocked_in.clone();
                        }
                    }
                    cx.notify();
                });
                let (id, ids) = (id.to_owned(), order.clone());
                match core(cx, async move { stations.reorder(&id, fresh_pver, &ids).await }).await? {
                    Ok(pver) => pver,
                    Err(error) => return Some(Err(error)),
                }
            }
            Err(error) => return Some(Err(error)),
        };
        editor.update(cx, |editor, _| {
            editor.pver = Some(pver);
            editor.saved_ids = order;
        });
        Some(Ok(()))
    }

    /// On air; the creator's view after it.
    pub(crate) async fn go_live(
        editor: &Entity<Self>,
        cx: &mut AsyncWindowContext,
    ) -> Option<YmixResult<YmixMyStation>> {
        let (stations, id) = editor.read_with(cx, |editor, _| (editor.stations.clone(), editor.station_id.clone()));
        let Some(id) = id else {
            return Some(Err(YmixError::Precondition("going live before the station was saved")));
        };
        let live = core(cx, async move { stations.go_live(&id).await }).await?;
        if let Ok(station) = &live {
            editor.update(cx, |editor, cx| {
                editor.adopt(station.clone());
                cx.notify();
            });
        }
        Some(live)
    }

    pub(crate) async fn stop(editor: &Entity<Self>, cx: &mut AsyncWindowContext) -> Option<YmixResult<YmixMyStation>> {
        let (stations, id) = editor.read_with(cx, |editor, _| (editor.stations.clone(), editor.station_id.clone()));
        let Some(id) = id else { return Some(Err(YmixError::Precondition("stopping a station never saved"))) };
        let stopped = core(cx, async move { stations.stop(&id).await }).await?;
        if let Ok(station) = &stopped {
            editor.update(cx, |editor, cx| {
                editor.adopt(station.clone());
                cx.notify();
            });
        }
        Some(stopped)
    }

    pub(crate) async fn delete(editor: &Entity<Self>, cx: &mut AsyncWindowContext) -> Option<YmixResult<()>> {
        let (stations, id) = editor.read_with(cx, |editor, _| (editor.stations.clone(), editor.station_id.clone()));
        match id {
            Some(id) => core(cx, async move { stations.delete(&id).await }).await,
            None => Some(Ok(())),
        }
    }

    fn apply_playlist(&mut self, playlist: YmixStationPlaylist) {
        self.pver = Some(playlist.pver);
        self.videos = playlist.videos.iter().map(draft).collect();
        self.saved_ids = self.videos.iter().map(|video| video.claim.video_id.clone()).collect();
    }

    /// The service's `station`; a title or country not edited here follows it.
    fn adopt(&mut self, station: YmixMyStation) {
        if self.trimmed_title() == self.saved_title {
            self.title = station.station.title.clone();
        }
        if self.country == self.saved_country {
            self.country = station.station.country.clone();
        }
        self.saved_title = station.station.title.clone();
        self.saved_country = station.station.country.clone();
        self.mine = Some(station);
    }
}

/// The account's own stations ([`YmixStations::mine`]), shared by My stations and the host's station screen.
pub(crate) struct MyStations {
    stations: Arc<YmixStations>,
    log: Logger,
    items: Option<Vec<YmixMyStation>>,
    /// The bought tickets going live takes for a station not yet created; `None` until read.
    new_live_cost: Option<i32>,
    failure: Option<String>,
    job: Option<Task<()>>,
}

impl MyStations {
    pub(crate) fn new(stations: Arc<YmixStations>, log: Logger) -> Self {
        Self { stations, log, items: None, new_live_cost: None, failure: None, job: None }
    }

    pub(crate) fn items(&self) -> Option<&[YmixMyStation]> {
        self.items.as_deref()
    }

    pub(crate) fn new_live_cost(&self) -> Option<i32> {
        self.new_live_cost
    }

    pub(crate) fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.failure = None;
        let (stations, log) = (self.stations.clone(), self.log.clone());
        let read = on_core(cx, async move { stations.mine().await });
        self.job = Some(cx.spawn(async move |mine, cx| {
            let Some(result) = read.await else { return };
            mine.update(cx, |mine, cx| {
                match result {
                    Ok(read) => mine.apply(read),
                    Err(error) => {
                        capture_unless_environmental(&log, &error, "ymix: my stations failed");
                        mine.failure = Some(ymix_error_text(&error, false));
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn apply(&mut self, read: YmixMyStations) {
        self.items = Some(read.stations);
        self.new_live_cost = Some(read.live_cost);
    }

    /// The bought tickets going live takes for `station_id` (`None`: a station not yet created), when held.
    pub(crate) fn live_cost(&self, station_id: Option<&str>) -> Option<i32> {
        match station_id {
            None => self.new_live_cost,
            Some(id) => self.items.as_ref()?.iter().find(|mine| mine.station.id == id).map(|mine| mine.live_cost),
        }
    }

    /// [`Self::live_cost`] as the service has it now. `None`: the app went away mid-call.
    pub(crate) async fn fresh_live_cost(
        mine: &Entity<Self>,
        station_id: Option<String>,
        cx: &mut AsyncWindowContext,
    ) -> Option<YmixResult<i32>> {
        let stations = mine.read_with(cx, |mine, _| mine.stations.clone());
        let read = match core(cx, async move { stations.mine().await }).await? {
            Ok(read) => read,
            Err(error) => return Some(Err(error)),
        };
        Some(Ok(mine.update(cx, |mine, cx| {
            mine.apply(read);
            cx.notify();
            mine.live_cost(station_id.as_deref()).unwrap_or(0)
        })))
    }

    /// The service's newer word on one of them.
    pub(crate) fn put(&mut self, station: YmixMyStation, cx: &mut Context<Self>) {
        if let Some(held) = &mut self.items {
            match held.iter_mut().find(|held| held.station.id == station.station.id) {
                Some(slot) => *slot = station,
                None => held.insert(0, station),
            }
            cx.notify();
        }
    }

    /// `station` went on or off air. What the others take to go live follows it, so the list is read again.
    pub(crate) fn on_air_changed(&mut self, station: YmixMyStation, cx: &mut Context<Self>) {
        self.put(station, cx);
        self.refresh(cx);
    }

    /// `station_id` was deleted. What the others take to go live follows it, so the list is read again.
    pub(crate) fn drop(&mut self, station_id: &str, cx: &mut Context<Self>) {
        if let Some(held) = &mut self.items {
            held.retain(|held| held.station.id != station_id);
        }
        self.refresh(cx);
    }

    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        self.job = None;
        self.items = None;
        self.new_live_cost = None;
        self.failure = None;
        cx.notify();
    }
}

/// A creator's call refused or failed, for the user: the stations' own reasons first, then the rest of ymix's.
pub(crate) fn station_error_text(error: &YmixError) -> String {
    let Some(refusal) = error.refusal() else { return ymix_error_text(error, false) };
    let count = |value: usize| value as i64;
    match refusal.reason.as_str() {
        "title_length" => t(Str::YmixErrorTitleLength).to_owned(),
        "title_not_allowed" => t(Str::YmixErrorTitleNotAllowed).to_owned(),
        "too_fast" => t(Str::YmixErrorStationTooFast).to_owned(),
        "too_few" => {
            let min = refusal.min.map_or(MIN_LIVE_VIDEOS as i64, i64::from);
            plural(Plural::YmixErrorTooFew, min, &[&min])
        }
        "too_many" => {
            let max = refusal.max.map_or(MAX_VIDEOS as i64, i64::from);
            plural(Plural::YmixStationFull, max, &[&max])
        }
        "live" => {
            let live = refusal.video_ids.as_ref().map_or(1, |ids| count(ids.len()));
            plural(Plural::YmixLiveRemoved, live, &[&live])
        }
        "stale" => t(Str::YmixErrorStale).to_owned(),
        "off_air" => t(Str::YmixErrorOffAir).to_owned(),
        "video_unavailable" => t(Str::YmixErrorVideoUnavailable).to_owned(),
        "unknown_video" => t(Str::YmixErrorUnknownVideo).to_owned(),
        "unpublished" => t(Str::YmixErrorUnpublished).to_owned(),
        "refund_blocked" => t(Str::YmixErrorStationRefundBlocked).to_owned(),
        "not_owner" => t(Str::YmixErrorNotOwner).to_owned(),
        _ => ymix_error_text(error, false),
    }
}

/// A creator's call that came back as `result`: its value when it went through. A refusal `on_refusal` doesn't take
/// is said as the service's reason, anything else is logged and said by its code.
pub(crate) fn station_call<T>(
    result: YmixResult<T>,
    log: &Logger,
    what: &str,
    on_refusal: impl FnOnce(&YmixRefusal, &mut Window, &mut App) -> bool,
    cx: &mut AsyncWindowContext,
) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            match error.refusal() {
                Some(refusal) => {
                    if !cx.update(|window, cx| on_refusal(refusal, window, cx)).unwrap_or(false) {
                        say(cx, station_error_text(&error));
                    }
                }
                None => {
                    capture_unless_environmental(log, &error, &format!("ymix: {what} failed"));
                    say(cx, station_error_text(&error));
                }
            }
            None
        }
    }
}

/// A refusal no call takes itself.
pub(crate) fn no_refusal(_: &YmixRefusal, _: &mut Window, _: &mut App) -> bool {
    false
}

pub(crate) fn code_point_count(text: &str) -> usize {
    text.chars().count()
}

fn take_code_points(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// ISO 3166-1 alpha-2: what a station's country may be.
pub(crate) fn station_countries() -> impl Iterator<Item = &'static str> {
    STATION_COUNTRIES.split(' ')
}

const STATION_COUNTRIES: &str = concat!(
    "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ ",
    "CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO ",
    "FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE ",
    "JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO ",
    "MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW ",
    "PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM ",
    "TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW"
);
