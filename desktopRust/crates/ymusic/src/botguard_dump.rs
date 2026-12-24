//! Sends the BotGuard session behind a rejected PO token to the config service (the JVM
//! `BotguardDumpUploads`).

use std::error::Error;
use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;

use tempfile::{NamedTempFile, TempPath};
use tokio::runtime::Handle;
use ym_common::log::{Logger, now_millis};
use ym_remote_config::RemoteConfig;
use ym_settings::SettingsStore;

use crate::telemetry::crash_reports_allowed;
use crate::uploads::retrying_upload;

/// Shared with the JVM app: when this install last uploaded a dump, in epoch ms; empty = never.
const UPLOADED_AT_KEY: &str = "telemetry.botguardDumpUploadedAt";

/// Only while anonymous reports are on and the service takes this device's dumps, and at most one per
/// `botguard_logs_throttle_ms`.
/// Best effort: a dump that does not go is a log line, never a crash record.
pub struct BotguardDumpUploads {
    remote: Arc<RemoteConfig>,
    settings: Arc<dyn SettingsStore>,
    /// Outlives the player engine that recorded the dump.
    tokio: Handle,
    /// One upload at a time: they share the throttle.
    running: Arc<tokio::sync::Mutex<()>>,
    log: Logger,
}

impl BotguardDumpUploads {
    pub fn new(remote: Arc<RemoteConfig>, settings: Arc<dyn SettingsStore>, tokio: Handle, log: Logger) -> Self {
        Self { remote, settings, tokio, running: Arc::default(), log }
    }

    /// Returns at once. `dump` is copied when its turn comes: one the engine's cache trimmed by then is not sent.
    pub fn offer(&self, dump: PathBuf) {
        if !self.remote.has_service() {
            return;
        }
        let (running, log) = (self.running.clone(), self.log.clone());
        let (remote, settings) = (self.remote.clone(), self.settings.clone());
        self.tokio.spawn(async move {
            let _running = running.lock().await;
            if !is_wanted(&remote, settings.as_ref()) {
                return;
            }
            if let Err(error) = upload(&remote, settings, dump, &log).await {
                log.warn("BotGuard dump not uploaded", Some(&*error));
            }
        });
    }
}

fn is_wanted(remote: &RemoteConfig, settings: &dyn SettingsStore) -> bool {
    let config = remote.current();
    if !crash_reports_allowed(settings) || !config.accept_botguard_logs() {
        return false;
    }
    let uploaded_at = settings.string(UPLOADED_AT_KEY, "").ok().and_then(|at| at.parse::<i64>().ok());
    uploaded_at.is_none_or(|at| !(0..config.botguard_logs_throttle_ms()).contains(&(now_millis() - at)))
}

async fn upload(
    remote: &RemoteConfig,
    settings: Arc<dyn SettingsStore>,
    dump: PathBuf,
    log: &Logger,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let staged = tokio::task::spawn_blocking(move || gzip_copy(dump)).await??;
    retrying_upload(log, || remote.upload_botguard_dump(&staged)).await?;
    tokio::task::spawn_blocking(move || settings.put_raw(UPLOADED_AT_KEY, now_millis().to_string())).await??;
    log.info("BotGuard dump uploaded");
    Ok(())
}

/// Blocking: `dump` gzipped into a temporary file, deleted with the returned path.
fn gzip_copy(dump: PathBuf) -> std::io::Result<TempPath> {
    let staged = NamedTempFile::new()?;
    let mut encoder = flate2::write::GzEncoder::new(staged, flate2::Compression::default());
    std::io::copy(&mut File::open(dump)?, &mut encoder)?;
    Ok(encoder.finish()?.into_temp_path())
}
