//! ymix at one service url (the JVM `YmixServices`): the ymusic account, the played room and the station preview,
//! the store and the stations, and remote play's device service. One at a time per process ([`AppGraph::ymix`]);
//! [`YmixServices::close`] ends every task of them, the rooms' sockets included, once the url changes or goes. The
//! account's session is kept in the settings, so the next instance starts signed in. The shell builds the live mode,
//! the votes and remote play's host on them, and publishes all of it to the UI together ([`YmixServicesHandle`]).

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{App, Global};
use tokio::runtime::Handle;
use tokio::sync::watch;
use ym_common::http::HttpClients;
use ym_common::log::Logger;
use ym_remote_play::{HttpRemoteDevicesApi, RemoteDevices};
use ym_settings::SettingsStore;
use ym_ymix::{HttpYmixApi, YmixRoom, YmixStations, YmixStore};
use ym_ymusic_account::{HttpYmusicAccountApi, YmusicAccounts};

#[cfg(doc)]
use crate::graph::AppGraph;
use crate::remote_play::DeviceName;

/// Long enough that a quick trip away from a station keeps the preview's socket and state.
const PREVIEW_LEAVE_AFTER: Duration = Duration::from_millis(60_000);

pub struct YmixServices {
    pub url: String,
    /// The ymusic account (ymix voting).
    pub accounts: Arc<YmusicAccounts>,
    /// The played ymix room or station: the one live mode follows, the mini player and Now Playing show.
    pub room: Arc<YmixRoom>,
    /// A station on screen that [`Self::room`] doesn't have ([`Self::hold_preview`]): watched without listening,
    /// never played, and nothing of it kept in the settings.
    pub preview: Arc<YmixRoom>,
    preview_holds: watch::Sender<usize>,
    /// The ymix store's service half.
    pub store: Arc<YmixStore>,
    /// ymix stations: browsing, likes and the creator's own; listening is [`Self::room`].
    pub stations: Arc<YmixStations>,
    /// Remote play's two ends against the account's devices (the JVM `RemotePlay.devices`): this device controlling
    /// another, and the record [`crate::remote_play::RemotePlay`] publishes.
    pub remote_devices: RemoteDevices,
    /// What this device calls itself to the account's other devices.
    pub device_name: DeviceName,
    checking_enabled: tokio::task::AbortHandle,
    leaving_preview: tokio::task::AbortHandle,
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
        let api = HttpYmixApi::new(http.following.clone(), url.clone(), os.clone());
        let room =
            YmixRoom::new(api.clone(), Some(accounts.clone()), Some(settings.clone()), tokio, log, leaves.clone());
        let preview =
            YmixRoom::new(api.clone(), Some(accounts.clone()), None, tokio, &log.fork("ymix-preview"), leaves);
        preview.listen(false);
        let preview_holds = watch::Sender::new(0);
        let leaving_preview =
            tokio.spawn(leave_unheld_preview(preview.clone(), room.clone(), preview_holds.subscribe())).abort_handle();
        let store = Arc::new(YmixStore::new(api.clone(), Some(accounts.clone()), room.clone()));
        let stations = Arc::new(YmixStations::new(api, Some(accounts.clone()), room.clone()));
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
        let device_name = DeviceName::look_up(tokio, log);
        let remote_devices = {
            let (token, ended, name, install) =
                (accounts.clone(), accounts.clone(), device_name.clone(), accounts.clone());
            RemoteDevices::new(
                Arc::new(HttpRemoteDevicesApi::new(http.following.clone(), url.clone(), os)),
                Arc::new(move || token.session_token()),
                Arc::new(move |token: String| {
                    let accounts = ended.clone();
                    Box::pin(async move { accounts.session_ended(&token).await })
                }),
                tokio,
                log,
                Arc::new(move || name.get()),
                Arc::new(move || {
                    let accounts = install.clone();
                    Box::pin(async move { Some(accounts.install_id().await) })
                }),
            )
        };
        Self {
            url,
            accounts,
            room,
            preview,
            preview_holds,
            store,
            stations,
            remote_devices,
            device_name,
            checking_enabled,
            leaving_preview,
        }
    }

    /// [`Self::preview`] watches `station_id` for a screen showing it, while the hold lives. It leaves once no screen
    /// holds it: at once when [`Self::room`] has the station, else [`PREVIEW_LEAVE_AFTER`] later, so a quick trip
    /// away keeps its socket.
    pub(crate) fn hold_preview(&self, station_id: &str) -> PreviewHold {
        self.preview_holds.send_modify(|holds| *holds += 1);
        self.preview.join(station_id);
        PreviewHold(self.preview_holds.clone())
    }

    pub(crate) fn close(&self) {
        self.checking_enabled.abort();
        self.leaving_preview.abort();
        self.remote_devices.close();
        self.room.close();
        self.preview.close();
        self.accounts.close();
    }
}

/// A screen's hold on [`YmixServices::preview`] ([`YmixServices::hold_preview`]); dropping it lets go.
pub(crate) struct PreviewHold(watch::Sender<usize>);

impl Drop for PreviewHold {
    fn drop(&mut self) {
        self.0.send_modify(|holds| *holds -= 1);
    }
}

/// Leaves `preview` each time its last hold goes: at once when `room` is on its station, else after
/// [`PREVIEW_LEAVE_AFTER`] unless a hold came back meanwhile.
async fn leave_unheld_preview(preview: Arc<YmixRoom>, room: Arc<YmixRoom>, mut holds: watch::Receiver<usize>) {
    loop {
        if holds.wait_for(|holds| *holds == 0).await.is_err() {
            return;
        }
        if let Some(station) = preview.state().room_id.clone() {
            let handed_over = room.state().room_id.as_deref() == Some(station.as_str());
            let held_again = !handed_over
                && tokio::select! {
                    () = tokio::time::sleep(PREVIEW_LEAVE_AFTER) => false,
                    held = holds.wait_for(|holds| *holds > 0) => held.is_ok(),
                };
            if !held_again && *holds.borrow() == 0 {
                preview.leave();
            }
        }
        if holds.wait_for(|holds| *holds > 0).await.is_err() {
            return;
        }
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
