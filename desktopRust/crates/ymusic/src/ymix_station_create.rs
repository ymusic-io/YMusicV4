//! Create station from a YouTube playlist page, a Library playlist or the Now Playing queue (FP-from-*.dc.html; the
//! JVM `YmixStationCreate.kt`).

use std::rc::Rc;
use std::sync::Arc;

use futures::future::LocalBoxFuture;
use gpui_kit::component::WindowExt;
use gpui_kit::*;
use ym_common::log::Logger;
use ym_engine::EngineError;
use ym_engine::yt::{YtFeedItem, YtFeedPage};
use ym_i18n::{Str, t};
use ym_store::Playlist;
use ym_ymusic_account::YmusicAccountState;

use crate::graph::{AppGraph, on_core};
use crate::playback::QueueItem;
use crate::ymix_station_convert::{
    StationDraft, StationDraftError, StationOrigin, library_station_draft, queue_station_draft, youtube_station_draft,
};
use crate::ymix_station_creator_parts::{ConfirmText, OnPress, StationConfirmDialog, on_view};

/// Reads a new station's start once per call, on the core runtime; `None` when the runtime stopped first.
pub(crate) type DraftRead =
    Rc<dyn Fn(&App) -> LocalBoxFuture<'static, Option<Result<StationDraft, StationDraftError>>>>;

/// A YouTube playlist's page after a continuation.
pub(crate) type PageFetch =
    Arc<dyn Fn(String) -> futures::future::BoxFuture<'static, Result<YtFeedPage, EngineError>> + Send + Sync>;

/// A Create station from a playlist or the queue: where its videos come from (`origin`) and how to `read` them.
#[derive(Clone)]
pub(crate) struct StationCreate {
    pub(crate) origin: StationOrigin,
    pub(crate) read: DraftRead,
}

/// What the shell does for a [`StationCreator`]: the ymix section opens on a new station's editor filled from the
/// create (`Open`), or holds it until its sign-in went through (`Pending`, the JVM `pendingCreate`).
pub(crate) enum StationCreatorEvent {
    Open(StationCreate),
    Pending(StationCreate),
}

/// Create station from a YouTube playlist page, a Library playlist or the Now Playing queue (the JVM `StationCreator`).
/// Signed in to ymix, the ymix section opens on a new station's editor filled from it; signed out, `ask_sign_in` asks to
/// sign in first, and the section opens the editor once that sign-in went through.
pub(crate) struct StationCreator {
    log: Logger,
    ask_sign_in: Option<StationCreate>,
}

impl EventEmitter<StationCreatorEvent> for StationCreator {}

/// The app's [`StationCreator`], set by the shell.
pub(crate) struct StationCreatorHandle(pub(crate) Entity<StationCreator>);

impl Global for StationCreatorHandle {}

impl StationCreator {
    pub(crate) fn new(cx: &App) -> Self {
        Self { log: cx.global::<AppGraph>().log.fork("ymix-station-create"), ask_sign_in: None }
    }

    /// The creator while ymix shows (the JVM `LocalStationCreator`), else `None`.
    pub(crate) fn current(cx: &App) -> Option<Entity<Self>> {
        let shown = crate::ymix_services::current(cx).is_some_and(|ymix| ymix.room.enabled());
        shown.then(|| cx.try_global::<StationCreatorHandle>().map(|handle| handle.0.clone())).flatten()
    }

    #[allow(clippy::wrong_self_convention)]
    pub(crate) fn from_queue(&mut self, queue: Vec<QueueItem>, window: &mut Window, cx: &mut Context<Self>) {
        let log = self.log.clone();
        let queue = Rc::new(queue);
        let read: DraftRead = Rc::new(move |cx| {
            let (engine, log, queue) = (cx.global::<AppGraph>().engine(), log.clone(), queue.as_ref().clone());
            Box::pin(on_core(cx, async move { queue_station_draft(&queue, &engine, &log).await }))
        });
        self.create(StationCreate { origin: StationOrigin::Queue, read }, window, cx);
    }

    #[allow(clippy::wrong_self_convention)]
    pub(crate) fn from_library(&mut self, playlist: Playlist, window: &mut Window, cx: &mut Context<Self>) {
        let log = self.log.clone();
        let (id, name) = (playlist.id, playlist.name.clone());
        let read: DraftRead = Rc::new(move |cx| {
            let graph = cx.global::<AppGraph>();
            let (store, engine, log, name) = (graph.media.clone(), graph.engine(), log.clone(), name.clone());
            Box::pin(on_core(cx, async move {
                let songs = tokio::task::spawn_blocking(move || store.playlist_item_details(id))
                    .await
                    .map_err(|error| StationDraftError::Library(Box::new(error)))?
                    .map_err(|error| StationDraftError::Library(Box::new(error)))?;
                let songs = songs.into_iter().map(|detail| detail.item).collect();
                library_station_draft(name, songs, &engine, &log).await
            }))
        });
        self.create(StationCreate { origin: StationOrigin::Playlist(playlist.name), read }, window, cx);
    }

    /// A YouTube playlist page titled `name`: the videos it shows (`first`); Load more reads the pages after `continuation`.
    #[allow(clippy::wrong_self_convention)]
    pub(crate) fn from_youtube(
        &mut self,
        name: String,
        first: Vec<YtFeedItem>,
        continuation: Option<String>,
        fetch: PageFetch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let log = self.log.clone();
        let origin = StationOrigin::Playlist(name.clone());
        let read: DraftRead = Rc::new(move |cx| {
            let (engines, log, fetch) = (cx.global::<AppGraph>().engines.clone(), log.clone(), fetch.clone());
            let (name, first, continuation) = (name.clone(), first.clone(), continuation.clone());
            Box::pin(on_core(cx, async move {
                youtube_station_draft(name, first, continuation, fetch, engines, &log).await
            }))
        });
        self.create(StationCreate { origin, read }, window, cx);
    }

    fn sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(create) = self.ask_sign_in.take() else { return };
        cx.emit(StationCreatorEvent::Pending(create));
    }

    fn dismiss(&mut self) {
        self.ask_sign_in = None;
    }

    fn create(&mut self, create: StationCreate, window: &mut Window, cx: &mut Context<Self>) {
        let signed_in = crate::ymix_services::current(cx)
            .is_some_and(|ymix| matches!(ymix.accounts.state(), YmusicAccountState::SignedIn(_)));
        if signed_in {
            cx.emit(StationCreatorEvent::Open(create));
        } else {
            let origin = create.origin.clone();
            self.ask_sign_in = Some(create);
            self.sign_in_dialog(&origin, window, cx);
        }
    }

    /// Create station signed out (FP-from-playlist-signin.dc.html; the JVM `StationSignInDialog`): Sign in opens the
    /// ymix section's sign-in.
    fn sign_in_dialog(&self, origin: &StationOrigin, window: &mut Window, cx: &mut Context<Self>) {
        let body = match origin {
            StationOrigin::Playlist(_) => Str::YmixSignInToCreateBody,
            StationOrigin::Queue => Str::YmixSignInToCreateQueueBody,
        };
        let text = ConfirmText {
            title: t(Str::YmixSignInToCreateTitle).to_owned(),
            body: t(body).to_owned(),
            bold: String::new(),
            confirm: t(Str::YmixSignIn).to_owned(),
            cancel: t(Str::DialogCancel).to_owned(),
        };
        let dismiss: OnPress = on_view(cx, |creator: &mut Self, _, _| creator.dismiss());
        let confirm: OnPress = {
            let sign_in = on_view(cx, |creator: &mut Self, _, cx| creator.sign_in(cx));
            Rc::new(move |window, cx| {
                sign_in(window, cx);
                window.close_dialog(cx);
            })
        };
        StationConfirmDialog::open(text, Rc::new(|_| false), confirm, dismiss, |_| Vec::new(), window, cx);
    }
}
