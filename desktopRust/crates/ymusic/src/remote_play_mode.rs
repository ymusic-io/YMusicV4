//! "Play on TV" (the JVM `RemotePlayMode`): the one switch between this computer's player and a TV of the ymusic
//! account, over [`YmixServices::remote_devices`]. While [`RemotePlayState::On`], the [`RoutedPlayer`] holds the TV
//! and sends every control there; what the app shows is what the TV reports, never what was just asked of it.
//!
//! On the way in the local [`Playback`] is paused, keeping its queue for the way out, and that queue is offered to the
//! TV, which takes it only while it plays nothing of its own. A TV switched to from another one played on is offered
//! nothing: the app shows what it plays. What the TV does not list among its capabilities is not asked of it. This
//! computer's own live mode ends on the way in and [`RemotePlayMode::live_allowed`] keeps it from starting. A TV that
//! follows stations for its controller ([`RemoteCapability::LIVE`]) is handed the station this computer followed, on
//! the same terms as the queue; a TV already following a station is offered nothing and shown as it is.
//!
//! A connection that broke is given [`RECONNECT_GRACE`] to come back before the mode is left; a TV that went offline
//! ends it at once.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::*;
use tokio::sync::broadcast::error::RecvError;
use ym_common::log::Logger;
use ym_remote_play::{
    RemoteCapability, RemoteCommand, RemoteConnection, RemoteDevice, RemoteDevices, RemoteDevicesError,
    RemoteLostReason, RemotePlayer, RemoteRefusal, RemoteRefusalReason, RemoteVersionGap,
};
use ym_ymix::YmixStation;
use ym_ymusic_account::YmusicAccountState;

use crate::graph::{AppGraph, on_core};
use crate::playback::Playback;
use crate::routed_player::{RemotePlayback, RoutedPlayer};
use crate::ymix_live::{YMIX_QUEUE_PREFIX, YmixLiveHandle};
use crate::ymix_services::YmixServices;

const RECONNECT_GRACE: Duration = Duration::from_secs(30);
/// A leave's Off reaches here before the connect behind it changes it; one that stays is the session's end.
const OFF_SETTLE: Duration = Duration::from_secs(3);
const VOLUME_STEPS: i32 = 20;
/// As long as the volume last asked stands in for the TV's report of it.
const VOLUME_ANSWER: Duration = Duration::from_secs(1);

/// What was asked of the TV, while it stands in for the TV's report of it.
fn unanswered<T>(asked: Option<(T, Instant)>) -> Option<T> {
    asked.filter(|(_, at)| at.elapsed() < VOLUME_ANSWER).map(|(value, _)| value)
}
const LIST_UNCODED: &str = "R34007";

/// Where playing on another device of the ymusic account stands.
#[derive(Clone, Debug, PartialEq)]
pub enum RemotePlayState {
    Off,
    /// Asked for the device and not through yet: this computer still plays for itself.
    Connecting(RemoteDevice),
    /// Every control of the app drives `device`; `reconnecting` while a lost connection is being made again.
    On {
        device: RemoteDevice,
        reconnecting: bool,
    },
}

impl RemotePlayState {
    /// The device asked for or played on.
    pub fn device(&self) -> Option<&RemoteDevice> {
        match self {
            Self::Off => None,
            Self::Connecting(device) | Self::On { device, .. } => Some(device),
        }
    }

    /// The device played on (the JVM `playingOn`).
    pub fn playing_on(&self) -> Option<(&RemoteDevice, bool)> {
        match self {
            Self::On { device, reconnecting } => Some((device, *reconnecting)),
            _ => None,
        }
    }
}

/// The account's devices this computer plays on ([`crate::remote_play::plays_on`]), as last listed.
#[derive(Clone, Debug)]
pub enum RemoteDeviceList {
    Loading,
    Loaded(Vec<RemoteDevice>),
    Failed(String),
}

/// The last try to reach device `device_id` gave up; `code` when the failure has one, `gap` when the two apps share
/// no version of the protocol, `taken` when the device turned this one away.
#[derive(Clone, Debug)]
pub struct RemoteConnectFailure {
    pub device_id: i64,
    pub code: Option<String>,
    pub gap: Option<RemoteVersionGap>,
    pub taken: Option<RemoteTaken>,
}

/// Another device, `controller` when it gave its name, controls `device`: one controls it at a time. With
/// `playing_on`, `device` plays on that device itself, and nobody controls it meanwhile.
#[derive(Clone, Debug)]
pub struct RemoteTaken {
    pub device: String,
    pub controller: Option<String>,
    pub playing_on: Option<String>,
}

/// Something the mode has to tell the user, wherever they are in the app; the `String` is the device's name.
#[derive(Clone, Debug)]
pub enum RemotePlayMessage {
    /// A file that exists only on this computer was to play on the device.
    LocalFile(String),
    /// A ymix station was to play while another device plays.
    Stations,
    /// The device went away; the app is back on its own player.
    Disconnected(String),
    /// The device follows a station of its own, whose queue only that device changes.
    Locked(String),
    Refused(String),
    /// The device's app, or this one, is too old for the other.
    Update(String, RemoteVersionGap),
    Taken(RemoteTaken),
}

impl EventEmitter<RemotePlayMessage> for RemotePlayMode {}

pub struct RemotePlayMode {
    local: Entity<Playback>,
    routed: Entity<RoutedPlayer>,
    log: Logger,
    state: RemotePlayState,
    devices: RemoteDeviceList,
    failure: Option<RemoteConnectFailure>,
    signed_in: bool,
    volume_steps: u32,
    /// The device picker is open.
    pub picker_open: bool,
    services: Option<Arc<YmixServices>>,
    /// The device as a player, for every [`YmixServices`]: the routed player holds it while [`Self::state`] is on.
    remote: Option<Entity<RemotePlayback>>,
    wanted: Option<RemoteDevice>,
    /// This computer's own playback went to a device played on, and the mode was not left since: nothing more is
    /// offered.
    handed_over: bool,
    grace: Option<Task<()>>,
    off: Option<Task<()>>,
    listing: Option<Task<()>>,
    offering: Option<Task<()>>,
    /// The volumes last asked of the device and when: key presses that come before its answer add up.
    asked_volume: Option<(f32, Instant)>,
    asked_device_volume: Option<(i64, Instant)>,
    /// The device's system volume when this computer began to play on it: the volume keys never lower it further.
    start_device_volume: Option<i64>,
    starting_volume: Option<Task<()>>,
    _following: Vec<Task<()>>,
}

impl RemotePlayMode {
    pub fn new(local: Entity<Playback>, routed: Entity<RoutedPlayer>, cx: &mut Context<Self>) -> Self {
        Self {
            local,
            routed,
            log: cx.global::<AppGraph>().log.fork("remote-play-mode"),
            state: RemotePlayState::Off,
            devices: RemoteDeviceList::Loading,
            failure: None,
            signed_in: false,
            volume_steps: 0,
            picker_open: false,
            services: None,
            remote: None,
            wanted: None,
            handed_over: false,
            grace: None,
            off: None,
            listing: None,
            offering: None,
            asked_volume: None,
            asked_device_volume: None,
            start_device_volume: None,
            starting_volume: None,
            _following: Vec::new(),
        }
    }

    pub fn state(&self) -> &RemotePlayState {
        &self.state
    }

    /// The name of the device played on (the JVM `RemotePlayMode.playingOn`); `None` while this computer plays for
    /// itself.
    pub fn playing_on(&self) -> Option<&str> {
        self.state.playing_on().map(|(device, _)| device.name.as_str())
    }

    pub fn devices(&self) -> &RemoteDeviceList {
        &self.devices
    }

    pub fn failure(&self) -> Option<&RemoteConnectFailure> {
        self.failure.as_ref()
    }

    /// A ymusic account is signed in: without one there are no devices to list.
    pub fn signed_in(&self) -> bool {
        self.signed_in
    }

    /// Counts [`Self::step_volume`]s that were taken: the device's volume goes on show for a moment at each.
    pub fn volume_steps(&self) -> u32 {
        self.volume_steps
    }

    /// The device played on, as a player; `None` while this computer plays for itself.
    pub fn played_on(&self) -> Option<&Entity<RemotePlayback>> {
        self.routed_remote()
    }

    fn routed_remote(&self) -> Option<&Entity<RemotePlayback>> {
        self.remote.as_ref().filter(|_| matches!(self.state, RemotePlayState::On { .. }))
    }

    /// ymix's service came, moved or went (the JVM `ymix.collectLatest`): the mode starts over on it.
    pub fn bind(&mut self, ymix: Option<Arc<YmixServices>>, cx: &mut Context<Self>) {
        if self.services.as_ref().map(Arc::as_ptr) == ymix.as_ref().map(Arc::as_ptr) {
            return;
        }
        self.reset(cx);
        self._following.clear();
        self.remote = None;
        self.services = ymix.clone();
        let Some(services) = ymix else {
            cx.notify();
            return;
        };
        let devices = services.remote_devices.clone();
        let player = devices.player().clone();
        self.remote = Some(cx.new(|cx| RemotePlayback::new(player.clone(), cx)));
        let (mut connection, watched) = (devices.connection(), devices.clone());
        let connections = cx.spawn(async move |mode, cx| {
            while connection.changed().await.is_ok() {
                let value = connection.borrow_and_update().clone();
                if mode.update(cx, |mode, cx| mode.on_connection(&watched, value, cx)).is_err() {
                    return;
                }
            }
        });
        let mut refusals = player.refusals();
        let refused = cx.spawn(async move |mode, cx| {
            loop {
                match refusals.recv().await {
                    Ok(refusal) => {
                        if mode.update(cx, |mode, cx| mode.on_refusal(refusal, cx)).is_err() {
                            return;
                        }
                    }
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return,
                }
            }
        });
        let mut accounts = services.accounts.subscribe();
        let signed_in = cx.spawn(async move |mode, cx| {
            while accounts.changed().await.is_ok() {
                let signed_in = matches!(*accounts.borrow_and_update(), YmusicAccountState::SignedIn(_));
                if mode.update(cx, |mode, cx| mode.signed_in_changed(signed_in, cx)).is_err() {
                    return;
                }
            }
        });
        self._following = vec![connections, refused, signed_in];
        let signed_in = matches!(services.accounts.state(), YmusicAccountState::SignedIn(_));
        self.signed_in_changed(signed_in, cx);
        cx.notify();
    }

    fn signed_in_changed(&mut self, signed_in: bool, cx: &mut Context<Self>) {
        if self.signed_in == signed_in {
            return;
        }
        self.signed_in = signed_in;
        if signed_in {
            self.refresh(cx);
        } else {
            self.listing = None;
            self.devices = RemoteDeviceList::Loading;
            if self.wanted.is_some()
                && let Some(services) = self.services.clone()
            {
                self.end(&services.remote_devices, true, cx);
            }
        }
        cx.notify();
    }

    /// Reads the account's devices again; [`Self::devices`] keeps its last list while it does.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(services) = &self.services else { return };
        if self.listing.is_some() {
            return;
        }
        let devices = services.remote_devices.clone();
        let listed = on_core(cx, async move { devices.list().await });
        self.listing = Some(cx.spawn(async move |mode, cx| {
            let listed = listed.await;
            mode.update(cx, |mode, cx| {
                mode.listing = None;
                let Some(listed) = listed else { return };
                mode.devices = match listed {
                    Ok(devices) => {
                        RemoteDeviceList::Loaded(devices.into_iter().filter(crate::remote_play::plays_on).collect())
                    }
                    Err(error) => mode.list_failed(&error),
                };
                cx.notify();
            })
            .ok();
        }));
    }

    fn list_failed(&self, error: &RemoteDevicesError) -> RemoteDeviceList {
        if matches!(error, RemoteDevicesError::Refusal { .. }) {
            self.log.warn("remote play: listing the devices was refused", Some(error));
        } else if error.is_environmental() {
            self.log.warn("remote play: listing the devices failed", Some(error));
        } else {
            self.log.capture_error("remote play: listing the devices failed", error);
        }
        RemoteDeviceList::Failed(error.code().unwrap_or_else(|| LIST_UNCODED.to_owned()))
    }

    /// Plays on `device` from now on, once it is reached. Another device played on is left: with `stop_playback` it is
    /// first told to stop and to empty its queue, as [`Self::leave`] does; otherwise it plays on. One asked for and not
    /// reached yet plays nothing from this computer, and is simply dropped. Only a device reached from this computer's
    /// own playback is offered its queue.
    pub fn connect(&mut self, device: RemoteDevice, stop_playback: bool, cx: &mut Context<Self>) {
        let Some(services) = &self.services else { return };
        if self.state.device().map(|current| current.id) == Some(device.id) {
            return;
        }
        if !device.online || device.version_gap().is_some() {
            return;
        }
        let devices = services.remote_devices.clone();
        let stop_playback = stop_playback && matches!(self.state, RemotePlayState::On { .. });
        self.grace = None;
        self.offering = None;
        self.failure = None;
        self.wanted = Some(device.clone());
        self.set_played_on(false, cx);
        self.state = RemotePlayState::Connecting(device.clone());
        devices.connect(device, stop_playback);
        cx.notify();
    }

    /// Back to this computer's own player. With `stop_playback` the device is first told to stop and to empty its
    /// queue; otherwise it plays on.
    pub fn leave(&mut self, stop_playback: bool, cx: &mut Context<Self>) {
        let Some(services) = &self.services else { return };
        let devices = services.remote_devices.clone();
        self.wanted = None;
        self.handed_over = false;
        self.grace = None;
        self.offering = None;
        self.state = RemotePlayState::Off;
        self.set_played_on(false, cx);
        devices.leave(stop_playback);
        cx.notify();
    }

    /// The device played on lists `capability`; false while none is.
    pub fn played_on_has(&self, capability: &str, cx: &App) -> bool {
        self.routed_remote().is_some_and(|remote| remote.read(cx).has(capability))
    }

    fn volume_player(&self, cx: &App) -> Option<RemotePlayer> {
        let remote = self.routed_remote()?.read(cx);
        remote.has(RemoteCapability::VOLUME).then(|| remote.player.clone())
    }

    /// A volume key while another device plays: one step of the player's volume there, a twentieth, or of the device's
    /// system volume. Up raises the player's to its maximum, then the system's; down lowers the system's to
    /// `start_device_volume`, then the player's. False, the key being this computer's, while it plays for itself.
    pub fn step_volume(&mut self, up: bool, cx: &mut Context<Self>) -> bool {
        let Some(remote) = self.volume_player(cx) else { return false };
        let config = *remote.config().borrow();
        let volume = unanswered(self.asked_volume).unwrap_or(config.volume);
        let device = config
            .device_volume
            .map(|device| (unanswered(self.asked_device_volume).unwrap_or(device.value), device.max))
            .filter(|(value, _)| if up { volume >= 1. } else { *value > self.start_device_volume.unwrap_or(*value) });
        if let Some((value, max)) = device {
            let next = (value + if up { 1 } else { -1 }).clamp(0, max);
            self.asked_device_volume = Some((next, Instant::now()));
            remote.set_device_volume(next);
        } else {
            let steps = (volume * VOLUME_STEPS as f32).round() as i32 + if up { 1 } else { -1 };
            let next = steps.clamp(0, VOLUME_STEPS) as f32 / VOLUME_STEPS as f32;
            self.asked_volume = Some((next, Instant::now()));
            remote.set_volume(next);
        }
        self.volume_steps += 1;
        cx.notify();
        true
    }

    /// Asked by this computer's own live mode before it takes the player; false, with a message, while another device
    /// plays: one that follows stations itself is steered instead and never gets here.
    pub fn live_allowed(&mut self, cx: &mut Context<Self>) -> bool {
        if !matches!(self.state, RemotePlayState::On { .. }) {
            return true;
        }
        cx.emit(RemotePlayMessage::Stations);
        false
    }

    fn set_played_on(&mut self, on: bool, cx: &mut Context<Self>) {
        let remote = self.remote.clone().filter(|_| on);
        self.routed.update(cx, |routed, cx| routed.set_remote(remote, cx));
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.wanted = None;
        self.handed_over = false;
        self.grace = None;
        self.off = None;
        self.listing = None;
        self.offering = None;
        self.state = RemotePlayState::Off;
        self.set_played_on(false, cx);
        self.devices = RemoteDeviceList::Loading;
        self.failure = None;
        self.signed_in = false;
    }

    fn on_connection(&mut self, devices: &RemoteDevices, connection: RemoteConnection, cx: &mut Context<Self>) {
        self.off = None;
        let Some(wanted) = self.wanted.clone() else { return };
        let device = match &connection {
            RemoteConnection::ConnectingLan(device)
            | RemoteConnection::WaitingForDevice(device)
            | RemoteConnection::ConnectedLan(device)
            | RemoteConnection::ConnectedRelay(device)
            | RemoteConnection::Lost { device, .. } => device.clone(),
            RemoteConnection::Off => {
                let (devices, mut connection) = (devices.clone(), devices.connection());
                self.off = Some(cx.spawn(async move |mode, cx| {
                    cx.background_executor().timer(OFF_SETTLE).await;
                    if *connection.borrow_and_update() == RemoteConnection::Off {
                        mode.update(cx, |mode, cx| mode.end(&devices, true, cx)).ok();
                    }
                }));
                return;
            }
        };
        if device.id != wanted.id {
            return;
        }
        let on = matches!(self.state, RemotePlayState::On { .. });
        match connection {
            RemoteConnection::ConnectedLan(_) | RemoteConnection::ConnectedRelay(_) => {
                self.grace = None;
                if !on {
                    self.enter(devices, cx);
                }
                self.state = RemotePlayState::On { device, reconnecting: false };
                self.set_played_on(true, cx);
            }
            RemoteConnection::Lost { reason, code, controller, playing_on, .. } => {
                let gap = match reason {
                    RemoteLostReason::UpdateDevice => Some(RemoteVersionGap::PeerTooOld),
                    RemoteLostReason::UpdateThis => Some(RemoteVersionGap::ThisTooOld),
                    _ => None,
                };
                let taken = (reason == RemoteLostReason::Taken).then(|| RemoteTaken {
                    device: device.name.clone(),
                    controller,
                    playing_on,
                });
                if !on {
                    self.failure = Some(RemoteConnectFailure { device_id: device.id, code, gap, taken });
                    self.end(devices, false, cx);
                } else if let Some(gap) = gap {
                    self.end(devices, false, cx);
                    cx.emit(RemotePlayMessage::Update(device.name, gap));
                } else if let Some(taken) = taken {
                    self.end(devices, false, cx);
                    cx.emit(RemotePlayMessage::Taken(taken));
                } else if matches!(reason, RemoteLostReason::DeviceOff | RemoteLostReason::Refused) {
                    self.end(devices, true, cx);
                } else {
                    self.reconnecting(devices, device, cx);
                }
            }
            _ if on => self.reconnecting(devices, device, cx),
            _ => self.state = RemotePlayState::Connecting(device),
        }
        cx.notify();
    }

    fn enter(&mut self, devices: &RemoteDevices, cx: &mut Context<Self>) {
        let own = cx.try_global::<YmixLiveHandle>().map(|handle| handle.0.clone());
        let station = self.services.as_ref().and_then(|services| {
            let following = own.as_ref().is_some_and(|own| own.read(cx).following());
            services.room.state().room_id.clone().filter(|room_id| following && YmixStation::is_station_id(room_id))
        });
        if let Some(own) = own {
            own.update(cx, |live, cx| live.stop(cx));
        }
        let playback = self.local.read(cx);
        let items: Vec<_> = playback.queue.iter().map(crate::remote_play::remote_item).collect();
        let current_index = (!playback.queue.is_empty()).then_some(playback.index);
        let resume_token = playback.more.as_ref().and_then(|more| more.resume_token.clone());
        let (origin, position_ms) = (playback.origin, playback.position_ms);
        let own_queue = !playback.queue_id.starts_with(YMIX_QUEUE_PREFIX);
        self.local.update(cx, |playback, cx| playback.pause(cx));
        self.asked_volume = None;
        self.asked_device_volume = None;
        self.start_device_volume = None;
        let mut config = devices.player().config();
        self.starting_volume = Some(cx.spawn(async move |mode, cx| {
            let start = loop {
                if let Some(device) = config.borrow_and_update().device_volume {
                    break device.value;
                }
                if config.changed().await.is_err() {
                    return;
                }
            };
            mode.update(cx, |mode, _| mode.start_device_volume = Some(start)).ok();
        }));
        if self.handed_over {
            return;
        }
        self.handed_over = true;
        if !own_queue && station.is_none() {
            return;
        }
        let player = devices.player().clone();
        let mut device = player.device();
        self.offering = Some(cx.spawn(async move |_, _| {
            // The device's first state: a command sent before it has no session to ride.
            while device.borrow_and_update().is_none() {
                if device.changed().await.is_err() {
                    return;
                }
            }
            if player.live().borrow().is_some() {
                return;
            }
            match station {
                Some(station) => player.live_join(&station, true),
                None => player.offer(&items, current_index, position_ms, resume_token.as_deref(), origin),
            }
        }));
    }

    fn reconnecting(&mut self, devices: &RemoteDevices, device: RemoteDevice, cx: &mut Context<Self>) {
        self.state = RemotePlayState::On { device, reconnecting: true };
        if self.grace.is_some() {
            return;
        }
        let devices = devices.clone();
        self.grace = Some(cx.spawn(async move |mode, cx| {
            cx.background_executor().timer(RECONNECT_GRACE).await;
            mode.update(cx, |mode, cx| mode.end(&devices, true, cx)).ok();
        }));
    }

    fn end(&mut self, devices: &RemoteDevices, lost: bool, cx: &mut Context<Self>) {
        let state = std::mem::replace(&mut self.state, RemotePlayState::Off);
        self.wanted = None;
        self.handed_over = false;
        self.grace = None;
        self.offering = None;
        self.set_played_on(false, cx);
        devices.leave(false);
        if lost && let RemotePlayState::On { device, .. } = state {
            cx.emit(RemotePlayMessage::Disconnected(device.name));
        }
        cx.notify();
    }

    fn on_refusal(&mut self, refusal: RemoteRefusal, cx: &mut Context<Self>) {
        let Some((device, _)) = self.state.playing_on() else { return };
        let device = device.name.clone();
        // The offer is the mode's own: a device that keeps its queue is the answer, not a failure to word.
        if refusal.command == RemoteCommand::OFFER {
            return;
        }
        if refusal.command == RemoteCommand::LIVE_JOIN && refusal.reason == RemoteRefusalReason::BUSY {
            return;
        }
        let message = match refusal.reason.as_str() {
            RemoteRefusalReason::LOCAL_ITEM => RemotePlayMessage::LocalFile(device),
            RemoteRefusalReason::LOCKED => RemotePlayMessage::Locked(device),
            // A broken connection shows as reconnecting; an entry already gone, or a station already left, needs no
            // word.
            RemoteRefusalReason::NOT_CONNECTED | RemoteRefusalReason::UNKNOWN_ENTRY | RemoteRefusalReason::NOT_LIVE => {
                return;
            }
            _ => RemotePlayMessage::Refused(device),
        };
        self.log.warn(&format!("remote play: {} refused: {}", refusal.command, refusal.reason), None);
        cx.emit(message);
    }
}

/// The process's "Play on TV".
pub struct RemotePlayModeHandle(pub Entity<RemotePlayMode>);

impl Global for RemotePlayModeHandle {}

pub fn current(cx: &App) -> Option<Entity<RemotePlayMode>> {
    cx.try_global::<RemotePlayModeHandle>().map(|handle| handle.0.clone())
}

/// Redraws the view whenever the mode changes: what it names the device played on, or whether one is.
pub fn observe<V: 'static>(cx: &mut Context<V>) -> Option<Subscription> {
    current(cx).map(|mode| cx.observe(&mode, |_, _, cx| cx.notify()))
}
