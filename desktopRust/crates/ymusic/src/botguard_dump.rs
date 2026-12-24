//! Sends the BotGuard session behind a rejected PO token to the config service (the JVM
//! `BotguardDumpUploads`).

use std::error::Error;
use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tempfile::{NamedTempFile, TempPath};
use tokio::runtime::Handle;
use ym_common::log::{Logger, now_millis};
use ym_remote_config::{BOTGUARD_DUMP_MAX_BYTES, RemoteConfig};
use ym_settings::SettingsStore;

use crate::telemetry::crash_reports_allowed;
use crate::uploads::retrying_upload;

/// Shared with the JVM app: when this install last uploaded a dump, in epoch ms; empty = never.
const UPLOADED_AT_KEY: &str = "telemetry.botguardDumpUploadedAt";
const UPLOAD_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// At most one a day, only while anonymous reports are on and the service takes this device's dumps.
/// Best effort: a dump that does not go is a log line, never a crash record.
pub struct BotguardDumpUploads {
    remote: Arc<RemoteConfig>,
    settings: Arc<dyn SettingsStore>,
    /// Outlives the player engine that recorded the dump.
    tokio: Handle,
    running: Arc<tokio::sync::Mutex<()>>,
    log: Logger,
}

impl BotguardDumpUploads {
    pub fn new(remote: Arc<RemoteConfig>, settings: Arc<dyn SettingsStore>, tokio: Handle, log: Logger) -> Self {
        Self { remote, settings, tokio, running: Arc::default(), log }
    }

    /// Returns at once. `dump` is copied right after: the engine's cache may trim it later.
    pub fn offer(&self, dump: PathBuf) {
        if !self.remote.has_service() {
            return;
        }
        let Ok(running) = self.running.clone().try_lock_owned() else { return };
        let (remote, settings, log) = (self.remote.clone(), self.settings.clone(), self.log.clone());
        self.tokio.spawn(async move {
            let _running = running;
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
    if !crash_reports_allowed(settings) || !remote.current().accept_botguard_logs() {
        return false;
    }
    let uploaded_at = settings.string(UPLOADED_AT_KEY, "").ok().and_then(|at| at.parse::<i64>().ok());
    uploaded_at.is_none_or(|at| !(0..UPLOAD_INTERVAL.as_millis() as i64).contains(&(now_millis() - at)))
}

async fn upload(
    remote: &RemoteConfig,
    settings: Arc<dyn SettingsStore>,
    dump: PathBuf,
    log: &Logger,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let (staged, size) = tokio::task::spawn_blocking(move || gzip_copy(dump)).await??;
    if size > BOTGUARD_DUMP_MAX_BYTES {
        log.warn(&format!("BotGuard dump not uploaded: {size} bytes gzipped"), None);
        return Ok(());
    }
    retrying_upload(log, || remote.upload_botguard_dump(&staged)).await?;
    tokio::task::spawn_blocking(move || settings.put_raw(UPLOADED_AT_KEY, now_millis().to_string())).await??;
    log.info(&format!("BotGuard dump uploaded: {size} bytes gzipped"));
    Ok(())
}

/// Blocking: `dump` gzipped into a temporary file, deleted with the returned path, and its size.
fn gzip_copy(dump: PathBuf) -> std::io::Result<(TempPath, u64)> {
    let staged = NamedTempFile::new()?;
    let mut encoder = flate2::write::GzEncoder::new(staged, flate2::Compression::default());
    std::io::copy(&mut File::open(dump)?, &mut encoder)?;
    let staged = encoder.finish()?;
    let size = staged.as_file().metadata()?.len();
    Ok((staged.into_temp_path(), size))
}
