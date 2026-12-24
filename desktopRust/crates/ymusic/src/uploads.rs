//! Uploads to the config service: when a failed one is tried again (the JVM `Uploads.kt`).

use std::time::Duration;

use ym_common::log::Logger;
use ym_remote_config::ServiceError;

const RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(10)];

/// Runs `upload`, again after a pause while the service can't be reached or answers 5xx; any other
/// refusal is final.
pub async fn retrying_upload<F>(log: &Logger, upload: impl Fn() -> F) -> Result<(), ServiceError>
where
    F: Future<Output = Result<(), ServiceError>>,
{
    for delay in RETRY_DELAYS {
        match upload().await {
            Err(error @ (ServiceError::Transport(_) | ServiceError::Status(500..))) => {
                log.warn(&format!("upload failed, retrying in {} ms", delay.as_millis()), Some(&error))
            }
            done => return done,
        }
        tokio::time::sleep(delay).await;
    }
    upload().await
}
