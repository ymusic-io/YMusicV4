//! The app's long-lived services, shared by every view through a gpui global.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::{App, Global};
use tokio::runtime::Handle;
use ym_common::http::HttpClients;
use ym_common::log::Logger;
use ym_download::DownloadService;
use ym_engine::{
    CookieJar, DEFAULT_HTTP_CACHE_BYTES, DiskCacheStore, DynamicEngine, EngineConfig, EngineError, EngineManager,
    HttpCache,
};
use ym_remote_config::{
    ApiIdentity, BundleError, BundleSource, BundleVersion, RemoteConfig, RemoteConfigData, StatUsage, VerifiedBundle,
};
use ym_settings::{AppDb, SettingsStore};
use ym_store::MediaStore;

use crate::botguard_dump::BotguardDumpUploads;
use crate::cookie_session::{CookieSession, ENGINE_CACHE_DIR, HTTP_CACHE_DIR, SealedJar};
use crate::downloads::DownloadInputs;
use crate::ymix_services::YmixServices;
use crate::youtube_session::{CandidateSource, YoutubeSessions};

const ENGINE_JS: &str = include_str!(concat!(env!("YMUSIC_V4_DIR"), "/engine-js/build/dist/engine.js"));
const PLAYER_JS: &str = include_str!(concat!(env!("YMUSIC_V4_DIR"), "/engine-js/build/dist/player.js"));
const ENGINE_JS_VERSION: &str = env!("YM_ENGINE_JS_VERSION");
const PLAYER_JS_VERSION: &str = env!("YM_PLAYER_JS_VERSION");
/// The JVM desktop app's versionCode line (build.rs): the update feed compares it, and the bundles
/// gate compatibility on it.
pub const APP_VERSION: i32 = version_code(env!("YM_VERSION_CODE"));
pub const APP_VERSION_NAME: &str = env!("YM_VERSION_NAME");
/// A bundle in use refreshes a config older than this.
const BUNDLE_CONFIG_MAX_AGE: Duration = Duration::from_secs(10 * 60);
/// The newest bundle revisions this device ran (the JVM AppSettings.lastLoaded*JsVer): the floor the
/// config service is told before a bundle boots.
const LAST_LOADED_ENGINE_KEY: &str = "telemetry.lastLoadedEngineJsVer";
const LAST_LOADED_PLAYER_KEY: &str = "telemetry.lastLoadedPlayerJsVer";

pub struct AppGraph {
    pub engines: Arc<EngineManager>,
    pub tokio: Handle,
    pub log: Logger,
    /// One identity for scraping and playback.
    pub cookies: Arc<dyn CookieJar>,
    pub settings: Arc<dyn SettingsStore>,
    pub media: Arc<MediaStore>,
    pub remote: Arc<RemoteConfig>,
    /// Anonymous usage stats: `graph.stats.record(..)` from anywhere; the consent gate is inside.
    /// Only `app_start` is recorded today (as in the JVM app); holding it keeps its queue task alive.
    #[allow(dead_code)]
    pub stats: StatUsage,
    pub player_source: Arc<BundleSource>,
    /// A newer published player bundle this launch downloaded and staged, for the next playback
    /// session; cached once it boots.
    pub pending_player: Arc<Mutex<Option<VerifiedBundle>>>,
    /// A throwaway launch: no sign-in, no account, no YouTube play history (Top tracks, Play again).
    pub guest: bool,
    /// The jar kept in app.db; `None` for a guest.
    pub sealed_jar: Option<Arc<SealedJar>>,
    /// Offer to seal the jar under a password after a sign-in.
    pub can_protect: bool,
    /// A guest's cache root, removed at quit.
    pub guest_cache: Option<PathBuf>,
    /// The YouTube player session playback and downloads share.
    pub youtube: Arc<YoutubeSessions>,
    /// The player's media cache (`player-cache`); `None` when it could not be opened.
    pub player_cache: Option<Arc<ym_ytmedia::cache::MediaCache>>,
    pub downloads: DownloadService,
    pub history: Arc<ym_history::PlayHistory>,
    /// Files opened from outside the Library (Open with), kept out of Play again for the process.
    pub temporary_uris: Arc<Mutex<HashSet<PathBuf>>>,
    pub sponsor_block: Arc<ym_history::sponsor::SponsorBlockStore>,
    /// The self-updater; `None` in a build without the update key.
    pub updates: Option<Arc<ym_update::UpdateService>>,
    /// ymix (the ymusic account, the watched room, the store) at the service url remote config
    /// names, `ymixUrl` (debug: `YMUSIC_DEV_YMIX_URL`): from the cached config at start, rebuilt
    /// whenever the url changes, `None` while there is none (the JVM `AppGraph.ymix`).
    pub ymix: tokio::sync::watch::Receiver<Option<Arc<YmixServices>>>,
}

impl Global for AppGraph {}

fn boot_error(code: &'static str, what: &'static str) -> impl Fn(String) -> EngineError {
    move |error| EngineError::site(code, format!("{what}: {error}"))
}

impl AppGraph {
    pub async fn boot(
        tokio: Handle,
        log: Logger,
        http: HttpClients,
        data_dir: PathBuf,
        app_db: Arc<AppDb>,
        session: CookieSession,
    ) -> Result<Self, EngineError> {
        let (guest, can_protect, guest_cache) = (session.is_guest(), session.can_protect(), session.guest_cache());
        let cache_dir = session.cache_root.join(ENGINE_CACHE_DIR);
        let cache_log = log.clone();
        let cache = tokio::task::spawn_blocking(move || {
            crate::data_files::open_database(&cache_dir.join("engine-cache.db"), &cache_log.fork("data-dir"), |path| {
                DiskCacheStore::open(path, cache_dir.join("blobs"), cache_log.clone())
            })
        })
        .await
        .map_err(|error| boot_error("R90001", "engine cache")(error.to_string()))?
        .map_err(|error| boot_error("R90001", "engine cache")(error.to_string()))?;
        let http_cache = Arc::new(HttpCache::new(
            session.cache_root.join(HTTP_CACHE_DIR),
            DEFAULT_HTTP_CACHE_BYTES,
            log.fork("http-cache"),
        ));
        let cookies = session.jar;
        let device_id = crate::telemetry::device_id(app_db.as_ref());
        let settings: Arc<dyn SettingsStore> = app_db;
        let media_path = data_dir.join("media-store.db");
        let media_log = log.fork("data-dir");
        let media = tokio::task::spawn_blocking(move || {
            crate::data_files::open_database(&media_path, &media_log, MediaStore::open)
        })
        .await
        .map_err(|error| boot_error("R90010", "media store")(error.to_string()))?
        .map_err(|error| boot_error("R90010", "media store")(error.to_string()))?;

        // Debug: `YMUSIC_DEV_REMOTE_CONFIG_URL` points the config service (and the update feed) at a
        // test server.
        let base_url = cfg!(debug_assertions)
            .then(|| std::env::var("YMUSIC_DEV_REMOTE_CONFIG_URL").ok())
            .flatten()
            .or_else(|| option_env!("YMUSIC_REMOTE_CONFIG_URL").map(str::to_owned));
        // Debug: `YMUSIC_DEV_YMIX_URL` points ymix (rooms, accounts, the store) at a test server, in
        // place of remote config's `ymixUrl`.
        let dev_ymix_url = cfg!(debug_assertions)
            .then(|| std::env::var("YMUSIC_DEV_YMIX_URL").ok())
            .flatten()
            .filter(|ymix_url| !ymix_url.trim().is_empty());
        let identity = base_url.map(|base_url| ApiIdentity {
            base_url,
            api_key: option_env!("YMUSIC_API_KEY").map(str::to_owned),
            os: ym_update::os_key().to_owned(),
            os_version: crate::desktop::os_version(),
            arch: ym_update::arch_key().to_owned(),
            app_version_code: APP_VERSION,
            app_version_name: APP_VERSION_NAME.to_owned(),
            device_id,
        });
        let remote_file = data_dir.join("remote-config.json");
        let remote_client = http.following.clone();
        let remote_log = log.clone();
        let remote = Arc::new(
            tokio::task::spawn_blocking(move || RemoteConfig::open(identity, remote_client, remote_file, remote_log))
                .await
                .map_err(|error| boot_error("R90011", "remote config")(error.to_string()))?,
        );
        let ymix = follow_ymix_url(&remote, dev_ymix_url, &http, &settings, &tokio, &log);
        let floor = |embedded: &str, key: &str| {
            i64::from(embedded.parse::<i32>().unwrap_or(0).max(settings.int(key, 0).unwrap_or(0)))
        };
        remote.set_running_engine(floor(ENGINE_JS_VERSION, LAST_LOADED_ENGINE_KEY));
        remote.set_running_player(floor(PLAYER_JS_VERSION, LAST_LOADED_PLAYER_KEY));
        let stats_settings = settings.clone();
        let stats = StatUsage::start(
            remote.clone(),
            move || stats_settings.boolean(crate::telemetry::STATS_KEY, true).unwrap_or(false),
            data_dir.join("stat-queue.json"),
            &tokio,
            log.fork("stats"),
        );
        stats.on_app_start();
        let public_key = option_env!("YMUSIC_BUNDLE_PUBLIC_KEY").unwrap_or_default();
        let source = |name: &str, embedded: &'static str, version: &str| {
            BundleSource::new(
                name,
                public_key,
                (embedded, version.parse().unwrap_or(0)),
                data_dir.join(format!("{name}-js")),
                http.following.clone(),
                log.clone(),
            )
        };
        let engine_source = Arc::new(source("engine", ENGINE_JS, ENGINE_JS_VERSION));
        let player_source = Arc::new(source("player", PLAYER_JS, PLAYER_JS_VERSION));

        let features_remote = remote.clone();
        let template = EngineConfig {
            app_version: APP_VERSION,
            http: http.clone(),
            logger: log.fork("engine"),
            cookies: Some(cookies.clone()),
            settings: Some(settings.clone()),
            remote_features: Some(Arc::new(move |key| features_remote.current().feature(key).cloned())),
            cache: Some(cache.clone()),
            http_cache: Some(http_cache.clone()),
            mse: None,
            main: None,
            media_proxy: None,
            on_captured_entry: None,
        };
        let mut candidates = Vec::new();
        let cached_source = engine_source.clone();
        if let Ok(Some((script, version))) = tokio::task::spawn_blocking(move || cached_source.cached()).await {
            candidates.push((script, format!("remote v{version}")));
        }
        candidates.push((ENGINE_JS.to_owned(), format!("embedded v{ENGINE_JS_VERSION}")));
        let engines = Arc::new(EngineManager::start(candidates, template).await?);
        engine_running(&remote, &settings, engines.backend_version(), &log);

        let pending_player: Arc<Mutex<Option<VerifiedBundle>>> = Arc::new(Mutex::new(None));
        let rejected_player: Arc<Mutex<Vec<BundleVersion>>> = Arc::default();
        let media = Arc::new(media);
        let mut player_config = template_for("player", &http, &http_cache, &log, &cookies, &settings, &cache, &remote);
        player_config.main = Some({
            let engines = engines.clone();
            Arc::new(move || Some(engines.current().runtime().clone()))
        });
        let (cache_dir, cache_settings, cache_log) = (data_dir.clone(), settings.clone(), log.clone());
        let player_cache = match tokio::task::spawn_blocking(move || {
            crate::player_cache::open(&cache_dir, cache_settings.as_ref(), &cache_log)
        })
        .await
        {
            Ok(cache) => cache,
            Err(error) => {
                log.warn("R90650 player cache did not open, playback streams uncached", Some(&error));
                None
            }
        };
        player_config.media_proxy =
            player_cache.clone().map(|cache| crate::player_cache::proxy(cache, tokio.clone(), &log, remote.clone()));
        player_config.on_captured_entry = Some({
            let dumps =
                BotguardDumpUploads::new(remote.clone(), settings.clone(), tokio.clone(), log.fork("botguard-dump"));
            Arc::new(move |dump| dumps.offer(dump))
        });
        let candidates: CandidateSource = {
            let (pending, source) = (pending_player.clone(), player_source.clone());
            Arc::new(move || player_candidates(&pending, &source))
        };
        let player_running: crate::youtube_session::VersionSink = {
            let (remote, settings, log) = (remote.clone(), settings.clone(), log.clone());
            Arc::new(move |version| {
                remote.set_running_player(version);
                remember_loaded(&settings, LAST_LOADED_PLAYER_KEY, version, &log);
            })
        };
        let check_config: crate::youtube_session::ConfigCheck = {
            let (remote, tokio) = (remote.clone(), tokio.clone());
            Arc::new(move || {
                let remote = remote.clone();
                tokio.spawn(async move { remote.check_update(BUNDLE_CONFIG_MAX_AGE).await });
            })
        };
        let reject_staged: crate::youtube_session::RejectSink = {
            let rejected = rejected_player.clone();
            Arc::new(move |bundle| rejected.lock().unwrap().push(bundle))
        };
        let youtube = Arc::new(YoutubeSessions::new(
            player_config,
            candidates,
            player_source.clone(),
            player_running,
            check_config,
            reject_staged,
            log.fork("youtube"),
        ));
        let download_inputs = DownloadInputs {
            tokio: tokio.clone(),
            data_dir: data_dir.clone(),
            http: http.clone(),
            cookies: cookies.clone(),
            settings: settings.clone(),
            media: media.clone(),
            sessions: youtube.clone(),
            player_cache: player_cache.clone(),
            log: log.clone(),
        };
        let downloads = tokio::task::spawn_blocking(move || crate::downloads::open(download_inputs))
            .await
            .map_err(|error| boot_error("R90015", "downloads")(error.to_string()))?
            .map_err(boot_error("R90015", "downloads"))?;

        let history_path = data_dir.join("play-history.db");
        let history = Arc::new(
            tokio::task::spawn_blocking({
                let log = log.fork("data-dir");
                move || crate::data_files::open_database(&history_path, &log, ym_history::PlayHistory::open)
            })
            .await
            .map_err(|error| boot_error("R90016", "play history")(error.to_string()))?
            .map_err(|error| boot_error("R90016", "play history")(error.to_string()))?,
        );
        let sponsor_path = data_dir.join("sponsor-block.db");
        let sponsor_block = Arc::new(
            tokio::task::spawn_blocking({
                let log = log.fork("data-dir");
                move || {
                    crate::data_files::open_database(&sponsor_path, &log, ym_history::sponsor::SponsorBlockStore::open)
                }
            })
            .await
            .map_err(|error| boot_error("R90018", "sponsorblock store")(error.to_string()))?
            .map_err(|error| boot_error("R90018", "sponsorblock store")(error.to_string()))?,
        );

        let updates = ym_update::UpdateService::start(
            ym_update::UpdateConfig {
                client: http.following.clone(),
                public_key: option_env!("YMUSIC_UPDATE_PUBLIC_KEY").unwrap_or_default().to_owned(),
                current_version_code: APP_VERSION,
                platform: ym_update::platform_key(),
                download_dir: data_dir.join("update"),
                installer: ym_update::installer_for_current(crate::app_update::relaunch_env()),
                prefs: crate::app_update::prefs(settings.clone(), log.fork("update")),
                log: log.clone(),
            },
            remote.subscribe(),
            tokio.clone(),
        );

        let graph = Self {
            engines,
            tokio,
            log,
            cookies,
            settings,
            media,
            remote,
            stats,
            player_source,
            pending_player,
            guest,
            sealed_jar: session.sealed,
            can_protect,
            guest_cache,
            youtube,
            player_cache,
            downloads,
            history,
            temporary_uris: Arc::default(),
            sponsor_block,
            updates,
            ymix,
        };
        graph.follow_published_bundles(engine_source, rejected_player);
        Ok(graph)
    }

    /// The current [`Self::ymix`].
    pub fn ymix(&self) -> Option<Arc<YmixServices>> {
        self.ymix.borrow().clone()
    }

    /// The engine new work goes to; hold it for one job. Each job also refreshes a stale config,
    /// which brings a newer bundle or app release to a running app.
    pub fn engine(&self) -> Arc<DynamicEngine> {
        let remote = self.remote.clone();
        self.tokio.spawn(async move { remote.check_update(BUNDLE_CONFIG_MAX_AGE).await });
        self.engines.current()
    }

    /// Refreshes the config, then swaps in a newer published engine bundle (cached once it
    /// booted) and stages a newer player bundle for the next playback session.
    fn follow_published_bundles(
        &self,
        engine_source: Arc<BundleSource>,
        rejected_player: Arc<Mutex<Vec<BundleVersion>>>,
    ) {
        let (remote, engines, settings) = (self.remote.clone(), self.engines.clone(), self.settings.clone());
        let log = self.log.fork("bundles");
        self.tokio.spawn(follow_published_player(
            remote.subscribe(),
            self.player_source.clone(),
            self.pending_player.clone(),
            rejected_player,
            log.clone(),
        ));
        self.tokio.spawn(async move {
            let mut published = remote.subscribe();
            remote.check_update(ym_remote_config::REMOTE_CONFIG_MIN_INTERVAL).await;
            // Every config received is acted on, as the JVM followPublished: a bundle already
            // running is skipped, a download that failed is retried by the next config, and one
            // that failed its signature or boot is never tried again.
            let mut rejected_engine: Vec<BundleVersion> = Vec::new();
            loop {
                let config = published.borrow_and_update().clone();
                let engine_ref = engine_source.published(config.engine_js);
                if let Some(remote_engine) = engine_ref.filter(|bundle| {
                    !rejected_engine.contains(bundle) && bundle.version > i64::from(engines.backend_version())
                }) {
                    match engine_source.download(&remote_engine).await {
                        Ok(bundle) => match engines.swap(bundle.source.clone()).await {
                            Ok(version) => {
                                let source = engine_source.clone();
                                if let Ok(Err(error)) = tokio::task::spawn_blocking(move || source.store(&bundle)).await
                                {
                                    log.warn(
                                        &format!("engine v{version} is live but could not be cached"),
                                        Some(&error),
                                    );
                                }
                                engine_running(&remote, &settings, version, &log);
                            }
                            Err(error) => {
                                rejected_engine.push(remote_engine.clone());
                                log.warn(
                                    &format!("R90012 engine v{} did not boot", remote_engine.version),
                                    Some(&error),
                                )
                            }
                        },
                        Err(error @ BundleError::Signature { .. }) => {
                            rejected_engine.push(remote_engine.clone());
                            log.capture_error("R91801 engine.js update rejected", &error);
                        }
                        Err(error) => {
                            log.warn(&format!("R90012 engine v{} not taken", remote_engine.version), Some(&error))
                        }
                    }
                }
                if published.changed().await.is_err() {
                    return;
                }
            }
        });
    }
}

/// The wait before each retry of a failed player bundle download (the JVM MsePlayer's
/// PLAYER_JS_RETRY_DELAYS_MS).
const PLAYER_JS_RETRY_DELAYS: [Duration; 4] =
    [Duration::from_secs(30), Duration::from_secs(120), Duration::from_secs(600), Duration::from_secs(1800)];

/// Each newly published player bundle is downloaded for the next playback session (the JVM
/// MsePlayer.bundleWatch): a config naming the same bundle again changes nothing, and a newer one
/// cancels the download of the last, retries and all.
async fn follow_published_player(
    mut published: tokio::sync::watch::Receiver<RemoteConfigData>,
    source: Arc<BundleSource>,
    pending: Arc<Mutex<Option<VerifiedBundle>>>,
    rejected: Arc<Mutex<Vec<BundleVersion>>>,
    log: Logger,
) {
    let mut wanted = source.published(published.borrow_and_update().player_js.clone());
    loop {
        let download = wanted.clone().map(|remote| {
            tokio::spawn(download_player(remote, source.clone(), pending.clone(), rejected.clone(), log.clone()))
        });
        let next = loop {
            if published.changed().await.is_err() {
                break None;
            }
            let next = source.published(published.borrow_and_update().player_js.clone());
            if next != wanted {
                break Some(next);
            }
        };
        if let Some(download) = download {
            download.abort();
        }
        let Some(next) = next else { return };
        wanted = next;
    }
}

/// Downloads `remote` when it is newer than what this device has (retried after each of
/// [`PLAYER_JS_RETRY_DELAYS`]) and stages it: the next session boots it, in this launch or a
/// later one (the JVM MsePlayer.download).
async fn download_player(
    remote: BundleVersion,
    source: Arc<BundleSource>,
    pending: Arc<Mutex<Option<VerifiedBundle>>>,
    rejected: Arc<Mutex<Vec<BundleVersion>>>,
    log: Logger,
) {
    if rejected.lock().unwrap().contains(&remote)
        || pending.lock().unwrap().as_ref().is_some_and(|bundle| bundle.remote == remote)
    {
        return;
    }
    let held = {
        let (source, remote) = (source.clone(), remote.clone());
        tokio::task::spawn_blocking(move || {
            source.is_rejected(&remote)
                || remote.version <= source.cached().map_or(source.embedded().1, |(_, version)| version)
                || source.staged().is_some_and(|bundle| bundle.remote == remote)
        })
    };
    match held.await {
        Ok(false) => {}
        Ok(true) => return,
        Err(error) => {
            log.warn(&format!("player.js v{} update check failed", remote.version), Some(&error));
            return;
        }
    }
    for attempt in 0..=PLAYER_JS_RETRY_DELAYS.len() {
        if attempt > 0 {
            tokio::time::sleep(PLAYER_JS_RETRY_DELAYS[attempt - 1]).await;
        }
        let bundle = match source.download(&remote).await {
            Ok(bundle) => bundle,
            Err(error @ BundleError::Signature { .. }) => {
                rejected.lock().unwrap().push(remote.clone());
                log.capture_error("R91802 player.js update rejected", &error);
                return;
            }
            Err(error) => {
                let message = format!("R90012 player.js v{} download failed (attempt {})", remote.version, attempt + 1);
                log.warn(&message, Some(&error));
                continue;
            }
        };
        let staging = {
            let (source, bundle) = (source.clone(), bundle.clone());
            tokio::task::spawn_blocking(move || source.stage(&bundle))
        };
        if let Ok(Err(error)) = staging.await {
            let message = format!("player.js v{} could not be staged; only this launch can boot it", remote.version);
            log.warn(&message, Some(&error));
        }
        *pending.lock().unwrap() = Some(bundle);
        log.info(&format!("player.js v{} downloaded for the next session", remote.version));
        return;
    }
}

/// An engine bundle went live (the JVM onBackendVersion): the config service, every Sentry event
/// and the next launch's floor name it.
fn engine_running(remote: &RemoteConfig, settings: &Arc<dyn SettingsStore>, version: i32, log: &Logger) {
    remote.set_running_engine(i64::from(version));
    ym_telemetry::set_engine_version(version);
    remember_loaded(settings, LAST_LOADED_ENGINE_KEY, i64::from(version), log);
}

fn remember_loaded(settings: &Arc<dyn SettingsStore>, key: &'static str, version: i64, log: &Logger) {
    let Ok(version) = i32::try_from(version) else { return };
    let (settings, log) = (settings.clone(), log.clone());
    tokio::task::spawn_blocking(move || {
        if let Err(error) = settings.put(key, ym_settings::SettingValue::Int(version)) {
            log.warn(&format!("{key} not saved"), Some(error.as_ref()));
        }
    });
}

/// The player bundles to try, best first: a newer downloaded one (this launch's, else one staged
/// by an earlier launch), the cached one, the embedded one. Blocking.
fn player_candidates(
    pending: &Mutex<Option<VerifiedBundle>>,
    source: &BundleSource,
) -> Vec<(String, Option<VerifiedBundle>)> {
    let mut candidates = Vec::new();
    let downloaded = pending.lock().unwrap().take();
    if let Some(bundle) = downloaded.or_else(|| source.staged()) {
        candidates.push((bundle.source.clone(), Some(bundle)));
    }
    if let Some((script, _)) = source.cached() {
        candidates.push((script, None));
    }
    candidates.push((PLAYER_JS.to_owned(), None));
    candidates
}

/// An engine config sharing the app's HTTP (and its disk cache), cookies, settings, cache and remote features.
#[allow(clippy::too_many_arguments)]
fn template_for(
    tag: &str,
    http: &HttpClients,
    http_cache: &Arc<HttpCache>,
    log: &Logger,
    cookies: &Arc<dyn CookieJar>,
    settings: &Arc<dyn SettingsStore>,
    cache: &Arc<DiskCacheStore>,
    remote: &Arc<RemoteConfig>,
) -> EngineConfig {
    let remote = remote.clone();
    EngineConfig {
        app_version: APP_VERSION,
        http: http.clone(),
        logger: log.fork(tag),
        cookies: Some(cookies.clone()),
        settings: Some(settings.clone()),
        remote_features: Some(Arc::new(move |key| remote.current().feature(key).cloned())),
        cache: Some(cache.clone()),
        http_cache: Some(http_cache.clone()),
        mse: None,
        main: None,
        media_proxy: None,
        on_captured_entry: None,
    }
}

const fn version_code(digits: &str) -> i32 {
    let (bytes, mut value, mut index) = (digits.as_bytes(), 0, 0);
    while index < bytes.len() {
        value = value * 10 + (bytes[index] - b'0') as i32;
        index += 1;
    }
    value
}

/// Opens app.db; blocking.
pub fn open_app_db(data_dir: &std::path::Path, log: &Logger) -> Result<Arc<AppDb>, EngineError> {
    crate::data_files::open_database(&data_dir.join("app.db"), &log.fork("data-dir"), AppDb::open)
        .map(Arc::new)
        .map_err(|error| boot_error("R90005", "app.db")(error.to_string()))
}

/// Runs a core future on the tokio runtime and resolves on any executor (gpui's included).
/// `None` when the runtime is shutting down.
pub fn on_core<F>(cx: &App, future: F) -> impl Future<Output = Option<F::Output>> + use<F>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let handle = cx.global::<AppGraph>().tokio.spawn(future);
    async move { handle.await.ok() }
}

/// [`YmixServices`] at every url remote config names, or at `dev_url`, closing the one it replaces
/// (the JVM `AppGraph.bindYmix`).
fn follow_ymix_url(
    remote: &RemoteConfig,
    dev_url: Option<String>,
    http: &HttpClients,
    settings: &Arc<dyn SettingsStore>,
    tokio: &Handle,
    log: &Logger,
) -> tokio::sync::watch::Receiver<Option<Arc<YmixServices>>> {
    let leaves = match &dev_url {
        // The test server is its own only leaf, never the config's production ones.
        Some(dev_url) => tokio::sync::watch::channel(vec![dev_url.clone()]).1,
        None => ymix_leaves(remote, tokio),
    };
    let url_of = move |config: &RemoteConfigData| dev_url.clone().or_else(|| config.ymix_url());
    let start = {
        let (http, settings, tokio, log) = (http.clone(), settings.clone(), tokio.clone(), log.clone());
        move |url: String| Arc::new(YmixServices::start(url, &http, &settings, leaves.clone(), &tokio, &log))
    };
    let mut configs = remote.subscribe();
    let first = url_of(&configs.borrow_and_update()).map(&start);
    let (sender, ymix) = tokio::sync::watch::channel(first);
    tokio.spawn(async move {
        while configs.changed().await.is_ok() {
            let url = url_of(&configs.borrow_and_update());
            let previous = sender.borrow().clone();
            if previous.as_ref().map(|ymix| &ymix.url) == url.as_ref() {
                continue;
            }
            if let Some(previous) = previous {
                previous.close();
            }
            sender.send_replace(url.map(&start));
        }
    });
    ymix
}

/// The remote config's `ymix_leaves`, following every config it publishes.
fn ymix_leaves(remote: &RemoteConfig, tokio: &Handle) -> tokio::sync::watch::Receiver<Vec<String>> {
    let mut configs = remote.subscribe();
    let (sender, leaves) = tokio::sync::watch::channel(configs.borrow_and_update().ymix_leaves());
    tokio.spawn(async move {
        while configs.changed().await.is_ok() {
            let next = configs.borrow_and_update().ymix_leaves();
            sender.send_if_modified(|held| {
                let changed = *held != next;
                if changed {
                    *held = next;
                }
                changed
            });
        }
    });
    leaves
}
