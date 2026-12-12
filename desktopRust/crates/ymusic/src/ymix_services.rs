//! ymix at one service url (the JVM `YmixServices`): the ymusic account, the watched room and the
//! store. One at a time per process ([`AppGraph::ymix`]); [`YmixServices::close`] ends every task of
//! them, the room's socket included, once the url changes or goes. The account's session is kept in
//! the settings, so the next instance starts signed in. The shell builds the live mode and the votes
//! on them, and publishes all of it to the UI together ([`YmixServicesHandle`]).

use std::sync::Arc;

use gpui_kit::{App, Global};
use tokio::runtime::Handle;
use tokio::sync::watch;
use ym_common::http::HttpClients;
use ym_common::log::Logger;
use ym_settings::SettingsStore;
use ym_ymix::{HttpYmixApi, YmixRoom, YmixStore};
use ym_ymusic_account::{HttpYmusicAccountApi, YmusicAccounts};

#[cfg(doc)]
use crate::graph::AppGraph;

pub struct YmixServices {
    pub url: String,
    /// The ymusic account (ymix voting).
    pub accounts: Arc<YmusicAccounts>,
    /// The watched ymix room.
    pub room: Arc<YmixRoom>,
    /// The ymix store's service half.
    pub store: Arc<YmixStore>,
    checking_enabled: tokio::task::AbortHandle,
}

impl YmixServices {
    pub(crate) fn start(
        url: String,
        http: &HttpClients,
        settings: &Arc<dyn SettingsStore>,
        leaves: watch::Receiver<Vec<String>>,
        tokio: &Handle,
        log: &Logger,
    ) -> Self {
        let os = ym_update::os_key().to_owned();
        let accounts_api = HttpYmusicAccountApi::new(http.following.clone(), url.clone(), os.clone());
        let accounts = YmusicAccounts::new(accounts_api, settings.clone(), tokio, log);
        let api = HttpYmixApi::new(http.following.clone(), url.clone(), os);
        let room = YmixRoom::new(api.clone(), Some(accounts.clone()), Some(settings.clone()), tokio, log, leaves);
        let store = Arc::new(YmixStore::new(api, Some(accounts.clone()), room.clone()));
        let (checked, ymix_log) = (room.clone(), log.fork("ymix"));
        let checking_enabled = tokio
            .spawn(async move {
                if let Err(error) = checked.check_enabled().await {
                    crate::ymix_view::capture_unless_environmental(
                        &ymix_log,
                        &error,
                        "ymix: checking whether the service is on failed",
                    );
                }
            })
            .abort_handle();
        Self { url, accounts, room, store, checking_enabled }
    }

    pub(crate) fn close(&self) {
        self.checking_enabled.abort();
        self.room.close();
        self.accounts.close();
    }
}

/// The [`YmixServices`] the UI runs on, set by the shell with the live mode and votes it builds on
/// them; absent without ymix.
pub struct YmixServicesHandle(pub Arc<YmixServices>);

impl Global for YmixServicesHandle {}

/// The ymix the UI runs on; `None` without ymix.
pub fn current(cx: &App) -> Option<Arc<YmixServices>> {
    cx.try_global::<YmixServicesHandle>().map(|handle| handle.0.clone())
}
