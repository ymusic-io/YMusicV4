//! The app log and crash reporting, set up at launch and handed the app graph once it booted.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tempfile::{NamedTempFile, TempPath};
use tokio::runtime::Handle;
use ym_common::log::{DeferredSink, Level, LogSink, Logger, StderrSink, TeeSink};
use ym_logstore::{LogStore, LogStoreSink};
use ym_remote_config::{FEEDBACK_LOG_MAX_BYTES, RemoteConfig, RemoteConfigData, ServiceError};
use ym_settings::SettingsStore;
use ym_telemetry::{ExitMarker, FeedbackReport, LogShipper, ReportPolicy, SentrySink, Telemetry, TelemetryConfig};

use crate::graph::AppGraph;
use crate::uploads::retrying_upload;

/// Shared with the JVM app: nothing is sent unless this is on.
pub const CRASH_REPORTS_KEY: &str = "telemetry.crashReports";
/// Shared with the JVM app: "Send anonymous stats"; nothing is recorded or sent while off.
pub const STATS_KEY: &str = "telemetry.stats";
/// Shared with the JVM app: the anonymous id the config service counts devices by.
const DEVICE_ID_KEY: &str = "telemetry.deviceId";
/// Debug builds: the feedback report's envelopes go to this file instead of Sentry.
const FEEDBACK_DRY_RUN_ENV: &str = "YMUSIC_DEV_FEEDBACK_ENVELOPE";
const FEEDBACK_EXPORT_TIMEOUT: Duration = Duration::from_secs(15);
/// SQLite's name for a database that lives in memory and goes with its connection.
const IN_MEMORY_DATABASE: &str = ":memory:";

/// The app log, for the feedback report.
pub struct AppLogs(pub Option<Arc<LogStore>>);

impl gpui_kit::Global for AppLogs {}

fn sentry_dsn() -> &'static str {
    option_env!("YMUSIC_SENTRY_DSN").unwrap_or_default()
}

/// A shipped build's Sentry environment: the `YMUSIC_SENTRY_ENVIRONMENT` build input (the JVM app's
/// `-PsentryEnvironment`, "beta" for a prerelease), else production.
fn sentry_environment() -> &'static str {
    option_env!("YMUSIC_SENTRY_ENVIRONMENT").filter(|environment| !environment.is_empty()).unwrap_or("production")
}

fn telemetry_config(dsn: &str, settings: &dyn SettingsStore) -> TelemetryConfig {
    TelemetryConfig {
        dsn: dsn.to_owned(),
        release: format!("ymusic-desktop@{}+{}", crate::graph::APP_VERSION_NAME, env!("YM_GIT_COMMIT")),
        environment: if cfg!(debug_assertions) { "debug" } else { sentry_environment() }.to_owned(),
        device_id: settings.string(DEVICE_ID_KEY, "").unwrap_or_default(),
    }
}

pub fn crash_reports_allowed(settings: &dyn SettingsStore) -> bool {
    settings.boolean(CRASH_REPORTS_KEY, true).unwrap_or(false)
}

fn feedback_dry_run() -> Option<PathBuf> {
    cfg!(debug_assertions).then(|| std::env::var_os(FEEDBACK_DRY_RUN_ENV)).flatten().map(PathBuf::from)
}

/// Feedback can go out: to Sentry (this build has a DSN, or a debug dry run is set) or to the config service.
pub fn feedback_available(remote: &RemoteConfig) -> bool {
    !sentry_dsn().is_empty() || feedback_dry_run().is_some() || remote.has_service()
}

#[derive(Debug, thiserror::Error)]
pub enum FeedbackError {
    #[error(transparent)]
    Report(#[from] ym_telemetry::FeedbackError),
    #[error("network: feedback log not uploaded: {0}")]
    Unreachable(ServiceError),
    #[error("feedback log not uploaded: {0}")]
    Upload(ServiceError),
}

/// The Feedback screen's report, which goes two ways that don't depend on each other: an anonymous
/// Sentry report, and the same text with the whole app log to the config service (the JVM
/// `FeedbackReports`). Returns the upload's final failure, or the report's, after both were tried.
pub async fn send_feedback(
    logs: Option<Arc<LogStore>>,
    remote: Arc<RemoteConfig>,
    settings: Arc<dyn SettingsStore>,
    subject: String,
    message: Option<String>,
    log: Logger,
) -> Result<(), FeedbackError> {
    let report = FeedbackReport { subject: subject.clone(), message: message.clone() };
    let (reported, uploaded) = tokio::join!(
        report_feedback(settings, report),
        upload_feedback(logs, &remote, &subject, message.as_deref(), &log),
    );
    if let (Err(report_error), Err(_)) = (&reported, &uploaded) {
        log.warn("feedback report failed", Some(report_error));
    }
    uploaded.and(reported)
}

/// A no-op in a build without a DSN.
async fn report_feedback(settings: Arc<dyn SettingsStore>, report: FeedbackReport) -> Result<(), FeedbackError> {
    let dry_run = feedback_dry_run();
    let dsn = if dry_run.is_some() { "https://dryrun@localhost/0" } else { sentry_dsn() };
    if dsn.is_empty() {
        return Ok(());
    }
    let config = telemetry_config(dsn, settings.as_ref());
    tokio::task::spawn_blocking(move || ym_telemetry::send_feedback(&config, report, dry_run))
        .await
        .map_err(|_| ym_telemetry::FeedbackError::Dropped)??;
    Ok(())
}

async fn upload_feedback(
    logs: Option<Arc<LogStore>>,
    remote: &RemoteConfig,
    subject: &str,
    message: Option<&str>,
    log: &Logger,
) -> Result<(), FeedbackError> {
    if !remote.has_service() {
        return Ok(());
    }
    let gzipped_log = match logs {
        Some(logs) => export_log(logs, log).await,
        None => None,
    };
    retrying_upload(log, || remote.upload_feedback(subject, message, gzipped_log.as_deref())).await.map_err(|error| {
        match error {
            ServiceError::Transport(_) => FeedbackError::Unreachable(error),
            _ => FeedbackError::Upload(error),
        }
    })
}

/// `None` when the report must go without the log: its export failed, the log store is stuck, or it
/// is too large. The file is deleted with the returned path.
async fn export_log(logs: Arc<LogStore>, log: &Logger) -> Option<TempPath> {
    let export = tokio::task::spawn_blocking(move || -> std::io::Result<(TempPath, u64)> {
        let mut file = NamedTempFile::new()?;
        logs.export_gzip(&mut file)?;
        let size = file.as_file().metadata()?.len();
        Ok((file.into_temp_path(), size))
    });
    match tokio::time::timeout(FEEDBACK_EXPORT_TIMEOUT, export).await {
        Ok(Ok(Ok((_, size)))) if size > FEEDBACK_LOG_MAX_BYTES => {
            log.warn(&format!("feedback goes without the log: {size} bytes gzipped"), None);
            None
        }
        Ok(Ok(Ok((file, _)))) => Some(file),
        Ok(Ok(Err(error))) => {
            log.warn("log export for feedback failed", Some(&error));
            None
        }
        Ok(Err(error)) => {
            log.warn("log export for feedback failed", Some(&error));
            None
        }
        Err(_) => {
            log.warn("log export for feedback timed out", None);
            None
        }
    }
}

pub struct LogSetup {
    pub log: Logger,
    pub logs: Option<Arc<LogStore>>,
    reports: Arc<DeferredSink>,
}

/// The logger every layer uses: stderr, the app log (`logs.db`), and Sentry once it joins.
pub fn logger(data_dir: &Path) -> LogSetup {
    let app_log = Arc::new(DeferredSink::default());
    let reports = Arc::new(DeferredSink::default());
    let stderr_level = if cfg!(debug_assertions) { Level::Info } else { Level::Warn };
    let sinks: Vec<Arc<dyn LogSink>> =
        vec![Arc::new(StderrSink { min_level: stderr_level }), app_log.clone(), reports.clone()];
    let log = Logger::new(Arc::new(TeeSink { sinks }));
    let opened = crate::data_files::open_database(&data_dir.join("logs.db"), &log.fork("data-dir"), LogStore::open);
    let logs = opened
        .or_else(|error| {
            log.warn(
                "R90409 the app log (logs.db) did not open: lines are kept in memory for this launch",
                Some(&error),
            );
            LogStore::open(Path::new(IN_MEMORY_DATABASE))
        })
        .inspect_err(|error| {
            log.warn("the in-memory app log did not open either: lines go to stderr only", Some(error))
        })
        .ok();
    if let Some(logs) = &logs {
        app_log.set(Arc::new(LogStoreSink { store: logs.clone() }));
    }
    LogSetup { log, logs, reports }
}

/// The remote config's report policy, its defaults until the booted graph hands the config over.
#[derive(Default)]
struct RemotePolicy(OnceLock<Arc<RemoteConfig>>);

impl RemotePolicy {
    fn config(&self) -> RemoteConfigData {
        self.0.get().map(|remote| remote.current()).unwrap_or_default()
    }
}

impl ReportPolicy for RemotePolicy {
    fn error_log_lines(&self) -> i64 {
        self.config().error_log_lines()
    }

    fn error_sample_rate(&self) -> f64 {
        self.config().error_sample_rate()
    }

    fn error_filters(&self) -> Vec<String> {
        self.config().error_filters()
    }
}

/// Keeps reporting alive for the app's lifetime; [`Self::follow`] hands it the booted graph.
pub struct Reporting {
    _guard: Option<Telemetry>,
    logs: Option<Arc<LogStore>>,
    policy: Option<Arc<RemotePolicy>>,
}

impl gpui_kit::Global for Reporting {}

impl Reporting {
    /// Once the graph booted: the app log's size cap, the error policy and the events' tags come
    /// from its remote config.
    pub fn follow(&self, graph: &AppGraph) {
        if let Some(logs) = self.logs.clone() {
            let mut config = graph.remote.subscribe();
            graph.tokio.spawn(async move {
                loop {
                    logs.set_max_lines(config.borrow_and_update().log_lines());
                    if config.changed().await.is_err() {
                        return;
                    }
                }
            });
        }
        if let Some(policy) = &self.policy {
            // One graph boots per launch; a second follow would keep the first's config.
            let _ = policy.0.set(graph.remote.clone());
        }
        if self._guard.is_some() {
            follow_remote_tags(graph);
        }
    }
}

/// The crash-reports switch applies at once: each value saved under [`CRASH_REPORTS_KEY`].
pub fn crash_reports_changed(value: &str) {
    ym_telemetry::set_reports_allowed(value != "false");
}

/// The anonymous id reports and stats carry, made on first use.
pub fn device_id(settings: &dyn SettingsStore) -> String {
    match settings.string(DEVICE_ID_KEY, "").ok().filter(|id| !id.is_empty()) {
        Some(id) => id,
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            let _ = settings.put_raw(DEVICE_ID_KEY, id.clone());
            id
        }
    }
}

/// At launch, as soon as the settings are open (the JVM app's order): starts Sentry when this build
/// has a DSN, so a failure during boot or at the unlock screen is reported; the user's crash-reports
/// switch gates what leaves, live. Error events' log lines go out as Sentry Logs over `http`.
pub fn start_reporting(
    setup: &LogSetup,
    data_dir: &Path,
    settings: &dyn SettingsStore,
    tokio: &Handle,
    http: reqwest::Client,
) -> Reporting {
    let mut reporting = Reporting { _guard: None, logs: setup.logs.clone(), policy: None };
    let (Some(logs), dsn) = (setup.logs.clone(), sentry_dsn()) else { return reporting };
    if dsn.is_empty() {
        return reporting;
    }
    device_id(settings);
    let shipper =
        LogShipper::start(logs.clone(), dsn, crate::graph::APP_VERSION, http, tokio, setup.log.fork("sentry-logs"));
    let Some(telemetry) = Telemetry::init(telemetry_config(dsn, settings), crash_reports_allowed(settings)) else {
        return reporting;
    };
    match shipper {
        Ok(shipper) => {
            let policy = Arc::new(RemotePolicy::default());
            let sink = Arc::new(SentrySink { logs: shipper, policy: policy.clone() });
            sink.attach_logs_to_panics();
            arm_exit_marker(data_dir, &logs.launch, &sink, &setup.log);
            setup.reports.set(sink);
            reporting.policy = Some(policy);
        }
        Err(error) => {
            setup.log.warn("R90025 Sentry reporting runs without its sink: the DSN does not parse", Some(&error))
        }
    }
    reporting._guard = Some(telemetry);
    reporting
}

/// The file that names the running launch until a clean quit ([`ExitMarker`]).
const RUNNING_MARKER: &str = "running";
static EXIT_MARKER: OnceLock<Arc<ExitMarker>> = OnceLock::new();

/// Blocking: from here to a clean quit this launch is named running; one that died before its quit
/// (a native crash, a kill) is reported now, and a panic marks the launch reported.
fn arm_exit_marker(data_dir: &Path, launch: &str, sink: &SentrySink, log: &Logger) {
    match ExitMarker::arm(data_dir.join(RUNNING_MARKER), launch) {
        Ok((marker, previous)) => {
            let marker = Arc::new(marker);
            let panicking = marker.clone();
            let next = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                panicking.mark_panicked();
                next(info);
            }));
            let _ = EXIT_MARKER.set(marker);
            match previous {
                Some(previous) if previous.before_boot => {
                    log.info("the previous launch ended with the OS (a shutdown or restart): not reported")
                }
                Some(previous) => sink.report_unclean_exit(&previous),
                None => {}
            }
        }
        Err(error) => {
            log.warn("R90039 the running-launch marker is unusable: an unclean exit goes unreported", Some(&error))
        }
    }
}

/// Blocking: a clean quit, so the next launch has no unclean exit to report.
pub fn disarm_exit_marker(log: &Logger) {
    if let Some(marker) = EXIT_MARKER.get()
        && let Err(error) = marker.disarm()
    {
        log.warn(
            "R90042 the running-launch marker was not removed at quit: the next launch reports an unclean exit",
            Some(&error),
        );
    }
}

/// Keeps the events' remote tags equal to the config's `sentryTags`, from the cached config on.
fn follow_remote_tags(graph: &AppGraph) {
    let mut config = graph.remote.subscribe();
    graph.tokio.spawn(async move {
        loop {
            ym_telemetry::set_remote_tags(&config.borrow_and_update().sentry_tags);
            if config.changed().await.is_err() {
                return;
            }
        }
    });
}
