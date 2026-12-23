use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::{Map, Value};
use tokio::sync::{Notify, Semaphore, mpsc, oneshot, watch};
use tokio::task::JoinSet;
use ym_common::log::{Level, Logger};

use crate::api::{DeviceRecord, LanEndpoint, PairRequest, RemoteDevice, RemoteDevicesApi, RemoteDevicesError};
use crate::byte_pipe::BytePipe;
use crate::controller_session::{ControllerSession, FIRST_STATE_TIMEOUT};
use crate::error::{PipeError, RemoteVersionGap};
use crate::host::RemoteHost;
use crate::identity::{RemoteDeviceIdentity, RemoteTransport, monotonic_ms, remote_device_name};
use crate::key_exchange::secure_random_bytes;
use crate::lan::{AcceptError, LanListener, connect_lan, lan_addresses};
use crate::player::RemotePlayer;
use crate::relay::{RelayBudget, RelaySocket};
use crate::secure_channel::KEY_BYTES;

/// A local address gets this long to connect and finish its handshake, up to the `hi`.
pub const LAN_TIMEOUT: Duration = Duration::from_millis(1_500);
/// The device's poll, plus slack: how long a new pair waits for it on the relay.
pub const RELAY_PEER_WAIT: Duration = Duration::from_secs(40);
/// How long either side may be gone from a pair and still come back to it.
pub const REJOIN_WINDOW: Duration = Duration::from_secs(60);
const REJOIN_PEER_WAIT: Duration = Duration::from_secs(5);
const RELAY_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const FIRST_RETRY_MS: i64 = 500;
const MAX_BACKOFF_MS: i64 = 30_000;
const STOP_ANSWER_WAIT: Duration = Duration::from_secs(2);
const WITHDRAW_TIMEOUT: Duration = Duration::from_secs(3);
/// The relay counts frames and bytes over 10 s; a socket it closed for them stays away at least that long.
const RATE_LIMIT_WAIT_MS: i64 = 10_000;
const DEFAULT_POLL_MS: i64 = 30_000;
const MIN_POLL_MS: i64 = 5_000;
const MAX_POLL_MS: i64 = 10 * 60_000;
/// After the service restarted under a controller: the poll for the next [`RESTART_QUICK_MS`].
const RESTART_POLL: Duration = Duration::from_secs(5);
const RESTART_QUICK_MS: i64 = 60_000;
const RELAY_PATH: &str = "v1/account/relay";
const RELAY_RETRIES: u32 = 3;
const RELAY_RETRY_MS: u64 = 1_000;
/// The service keeps at most 8 live pairs per device.
const MAX_RELAY_PAIRS: usize = 8;
/// Strangers on the local network that may hold a connection before proving the key.
const MAX_UNAUTHENTICATED: usize = 4;
const HANDSHAKE_FAILURE_CODE: &str = "R34006";

/// Why a controlled device is out of reach; the connection is tried again after a backoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemoteLostReason {
    /// A connection that was up broke.
    Dropped,
    /// Neither the local network nor the relay got through.
    Unreachable,
    /// The device no longer publishes itself: it was switched off, signed out, or stopped allowing control.
    DeviceOff,
    /// The device answered but the handshake failed: what it sent is not this protocol.
    Refused,
    /// The device's app is too old for this one: no wire version in common. It is not tried again until it changes.
    UpdateDevice,
    /// This app is too old for the device's: no wire version in common.
    UpdateThis,
    /// Another device controls it (`RemoteConnection::Lost::controller` names that one), took it over with this
    /// device's id, or it plays on another device itself (`RemoteConnection::Lost::playing_on` names that one). It is
    /// not tried again.
    Taken,
}

fn lost_reason(gap: RemoteVersionGap) -> RemoteLostReason {
    match gap {
        RemoteVersionGap::PeerTooOld => RemoteLostReason::UpdateDevice,
        RemoteVersionGap::ThisTooOld => RemoteLostReason::UpdateThis,
    }
}

/// Where this device stands with the device it controls.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum RemoteConnection {
    /// Not in the mode.
    #[default]
    Off,
    /// Trying the device's local addresses; the relay is asked at the same time.
    ConnectingLan(RemoteDevice),
    /// The local network gave nothing: waiting for the device to come to the relay, which it does within its poll
    /// (30 s).
    WaitingForDevice(RemoteDevice),
    ConnectedLan(RemoteDevice),
    ConnectedRelay(RemoteDevice),
    /// Out of reach; tried again `retry_in_ms` from when this was published, never when `reason` is
    /// [`RemoteLostReason::Taken`] (0 then). `code` is a failure's code when it has one; `controller` is the name of
    /// the device that took it, when it gave one; `playing_on` the device it plays on itself, when that is why it
    /// turned this one away.
    Lost {
        device: RemoteDevice,
        reason: RemoteLostReason,
        code: Option<String>,
        retry_in_ms: i64,
        controller: Option<String>,
        playing_on: Option<String>,
    },
}

/// The handshake with the device to control failed; its code goes on the lost connection.
#[derive(Debug)]
struct HandshakeFailed(PipeError);

impl fmt::Display for HandshakeFailed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{HANDSHAKE_FAILURE_CODE} remote play handshake failed")
    }
}

impl Error for HandshakeFailed {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}

fn capture_unless_environmental(log: &Logger, error: &RemoteDevicesError, message: &str) {
    if error.is_environmental() {
        log.warn(message, Some(error));
    } else {
        log.capture_error(message, error);
    }
}

/// One crash record per run for failures that come back at every try or poll: the first that is not environmental is
/// captured, the rest are warnings.
#[derive(Default)]
struct CaptureOnce {
    captured: AtomicBool,
}

impl CaptureOnce {
    fn report(&self, log: &Logger, error: &RemoteDevicesError, message: &str) {
        if self.captured.load(Ordering::Acquire) {
            log.warn(message, Some(error));
        } else {
            capture_unless_environmental(log, error, message);
            self.captured.store(!error.is_environmental(), Ordering::Release);
        }
    }
}

/// The account's session token, `None` while signed out.
pub type SessionToken = Arc<dyn Fn() -> Option<String> + Send + Sync>;
/// Hears a session token the service refused.
pub type SessionEnded = Arc<dyn Fn(String) -> BoxFuture<'static, ()> + Send + Sync>;
/// What tells this device apart to a device it controls: the same at every connection of this install.
pub type ControllerId = Arc<dyn Fn() -> BoxFuture<'static, Option<String>> + Send + Sync>;

enum Request {
    Connect { device: RemoteDevice, stop_playback: bool },
    Leave { stop_playback: bool },
}

struct Inner {
    api: Arc<dyn RemoteDevicesApi>,
    session_token: SessionToken,
    session_ended: SessionEnded,
    log: Logger,
    /// What this device calls itself to a device it controls.
    controller_name: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    controller_id: ControllerId,
    connection: watch::Sender<RemoteConnection>,
    player: RemotePlayer,
    requests: mpsc::UnboundedSender<Request>,
    /// Devices this session may have a live relay request for.
    asked: Mutex<HashSet<i64>>,
    /// The session this run published this device under.
    published_as: Mutex<Option<String>>,
}

/// Remote play's two ends against the device records and relay of one ymusic account service (the JVM
/// `RemoteDevices`).
///
/// The playing end ([`Self::publish`], a TV or desktop): publishes this device's record every poll, listens on the
/// local network, joins the relay pairs phones ask for, and hands every controller to a [`RemoteHost`]. Its only work
/// while nobody controls it is that poll.
///
/// The controlling end: [`Self::list`] the account's devices, [`Self::connect`] to one and [`Self::leave`] it;
/// [`Self::connection`] says where that stands and [`Self::player`] is the device as a player. A connection tries
/// every local address and the relay at once and keeps the first to finish its handshake; a lost one is tried again
/// with a backoff, from the device's fresh record, until [`Self::leave`], unless the device turns it away
/// ([`RemoteLostReason::Taken`]).
#[derive(Clone)]
pub struct RemoteDevices {
    inner: Arc<Inner>,
    requests: Arc<AbortOnDrop>,
}

/// The controlling end's work ends with the last handle, as the JVM one ends with its scope.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl AbortOnDrop {
    async fn cancel(mut self) {
        self.0.abort();
        let _ = (&mut self.0).await;
    }
}

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl RemoteDevices {
    /// The controlling end's work runs on `runtime`.
    pub fn new(
        api: Arc<dyn RemoteDevicesApi>,
        session_token: SessionToken,
        session_ended: SessionEnded,
        runtime: &tokio::runtime::Handle,
        log: &Logger,
        controller_name: Arc<dyn Fn() -> Option<String> + Send + Sync>,
        controller_id: ControllerId,
    ) -> Self {
        let (requests, receiver) = mpsc::unbounded_channel();
        let inner = Arc::new(Inner {
            api,
            session_token,
            session_ended,
            log: log.fork("remote-play"),
            controller_name,
            controller_id,
            connection: watch::channel(RemoteConnection::Off).0,
            player: RemotePlayer::new(runtime),
            requests,
            asked: Mutex::new(HashSet::new()),
            published_as: Mutex::new(None),
        });
        let requests = AbortOnDrop(runtime.spawn(serve_requests(Arc::downgrade(&inner), receiver)));
        Self { inner, requests: Arc::new(requests) }
    }

    /// Ends the controlling end's work, a connection included, for every handle (the JVM end's scope cancelled): its
    /// ymix service goes. [`Self::publish`] ends with whoever drives it.
    pub fn close(&self) {
        self.requests.0.abort();
    }

    pub fn connection(&self) -> watch::Receiver<RemoteConnection> {
        self.inner.connection.subscribe()
    }

    /// The controlled device as a player; idle and empty while [`Self::connection`] is [`RemoteConnection::Off`].
    pub fn player(&self) -> &RemotePlayer {
        &self.inner.player
    }

    /// The account's other devices that let themselves be controlled, the offline ones too; empty while signed out.
    pub async fn list(&self) -> Result<Vec<RemoteDevice>, RemoteDevicesError> {
        self.inner.list().await
    }

    /// Enters the mode on `device`, leaving any other first: with `stop_playback` that one is told to stop and to
    /// empty its queue before its session closes, as [`Self::leave`] does; otherwise it plays on by itself.
    /// [`Self::connection`] goes from the device left to `device` without passing [`RemoteConnection::Off`].
    pub fn connect(&self, device: RemoteDevice, stop_playback: bool) {
        let _ = self.inner.requests.send(Request::Connect { device, stop_playback });
    }

    /// Leaves the mode. With `stop_playback` the device is first told to stop and to empty its queue; otherwise it
    /// plays on by itself.
    pub fn leave(&self, stop_playback: bool) {
        let _ = self.inner.requests.send(Request::Leave { stop_playback });
    }

    /// Publishes this device as `identity` and serves its controllers through `host` until dropped or the account's
    /// session ends; then stops listening. Its record stays, and the account lists the device as offline once it is
    /// 90 s old, until [`Self::unpublish`]. Returns at once while signed out.
    pub async fn publish(&self, host: RemoteHost, identity: Arc<dyn Fn() -> RemoteDeviceIdentity + Send + Sync>) {
        self.inner.publish(host, identity).await;
    }

    /// This device stops being one (signed out, or no longer allowing control): its record is withdrawn and the
    /// account lists it no more. Not for an app that merely closes: that one stays listed, offline. Nothing when
    /// this run never published.
    pub async fn unpublish(&self) {
        let Some(token) = self.inner.published_as.lock().unwrap().take() else { return };
        if let Err(error) = self.inner.api.unpublish(token).await {
            self.inner.log.warn("remote play: withdrawing this device's record failed", Some(&error));
        }
    }
}

async fn serve_requests(inner: std::sync::Weak<Inner>, mut requests: mpsc::UnboundedReceiver<Request>) {
    let mut control: Option<AbortOnDrop> = None;
    let mut controlled: Option<RemoteDevice> = None;
    while let Some(request) = requests.recv().await {
        let Some(inner) = inner.upgrade() else { return };
        match request {
            Request::Connect { device, stop_playback } => {
                if stop_playback {
                    inner.player.stop_and_clear(STOP_ANSWER_WAIT).await;
                }
                if let Some(control) = control.take() {
                    control.cancel().await;
                }
                inner.player.clear();
                if let Some(controlled) = &controlled {
                    inner.withdraw(controlled.id).await;
                }
                controlled = Some(device.clone());
                control = Some(AbortOnDrop(tokio::spawn(inner.clone().control(device))));
            }
            Request::Leave { stop_playback } => {
                if stop_playback {
                    inner.player.stop_and_clear(STOP_ANSWER_WAIT).await;
                }
                if let Some(control) = control.take() {
                    control.cancel().await;
                }
                inner.player.clear();
                inner.connection.send_replace(RemoteConnection::Off);
                if let Some(controlled) = controlled.take() {
                    inner.withdraw(controlled.id).await;
                }
            }
        }
    }
}

/// `token` is the session a relay connection rides.
struct Opened {
    session: Arc<ControllerSession>,
    relay: Option<RelaySocket>,
    pair: Option<Arc<RelayPair>>,
    token: Option<String>,
}

/// A relay pair this device was on and when it lost it: the host may still be waiting there.
struct RelayPair {
    relay: String,
    pair: String,
    lost_at: AtomicI64,
    budget: Arc<RelayBudget>,
}

impl RelayPair {
    fn new(relay: String, pair: String) -> Self {
        Self { relay, pair, lost_at: AtomicI64::new(0), budget: Arc::new(RelayBudget::new()) }
    }
}

/// `failures` is the connect's, through all its tries.
#[derive(Default)]
struct Attempt {
    failures: Arc<CaptureOnce>,
    winner: Mutex<Option<oneshot::Sender<Option<Opened>>>>,
    refused: AtomicBool,
    version_gap: Mutex<Option<RemoteVersionGap>>,
    device_off: AtomicBool,
    signed_out: AtomicBool,
    rate_limited: AtomicBool,
    code: Mutex<Option<String>>,
    taken: Mutex<Option<PipeError>>,
}

impl Attempt {
    /// False when another finished first; then `opened` is closed here.
    fn complete(&self, opened: Option<Opened>) -> bool {
        let Some(winner) = self.winner.lock().unwrap().take() else {
            if let Some(opened) = opened {
                opened.session.close();
            }
            return false;
        };
        let _ = winner.send(opened);
        true
    }

    fn completed(&self) -> bool {
        self.winner.lock().unwrap().is_none()
    }

    /// The host turned this device away: every way to it says the same, so the attempt ends here.
    fn taken(&self, failure: PipeError, log: &Logger) {
        log.log(Level::Info, "remote play: the device turned this one away", Some(&failure));
        *self.taken.lock().unwrap() = Some(failure);
        self.complete(None);
    }

    fn refuse(&self, failure: PipeError, log: &Logger) {
        if let Some(gap) = failure.version_gap() {
            *self.version_gap.lock().unwrap() = Some(gap);
            log.warn("remote play: no wire version in common with the device", Some(&failure));
            return;
        }
        self.refused.store(true, Ordering::Release);
        *self.code.lock().unwrap() = Some(HANDSHAKE_FAILURE_CODE.to_owned());
        let coded = HandshakeFailed(failure);
        log.warn("remote play: the device's handshake failed", Some(&coded));
    }
}

/// This device's local addresses; `None`, its failure logged, when they could not be read: that poll publishes nothing.
async fn local_addresses(log: &Logger) -> Option<Vec<String>> {
    let failure: Box<dyn std::error::Error> = match tokio::task::spawn_blocking(lan_addresses).await {
        Ok(Ok(addresses)) => return Some(addresses),
        Ok(Err(error)) => Box::new(error),
        Err(error) => Box::new(error),
    };
    log.warn("remote play: reading this device's local addresses failed", Some(failure.as_ref()));
    None
}

fn random_in(low: i64, high: i64) -> i64 {
    let bytes = secure_random_bytes(8);
    let draw = u64::from_le_bytes(bytes.try_into().unwrap_or([0; 8]));
    low + (draw % (high - low).max(1) as u64) as i64
}

impl Inner {
    async fn list(&self) -> Result<Vec<RemoteDevice>, RemoteDevicesError> {
        let Some(token) = (self.session_token)() else { return Ok(Vec::new()) };
        let devices = self.api.devices(token.clone()).await;
        self.authed(token, devices).await
    }

    async fn authed<T>(&self, token: String, result: Result<T, RemoteDevicesError>) -> Result<T, RemoteDevicesError> {
        if let Err(error) = &result
            && error.unauthorized()
        {
            (self.session_ended)(token).await;
        }
        result
    }

    /// `device` turned this one away (`controller` controls it, or it plays on `playing_on`): it is not tried again,
    /// and the device need not come to the relay.
    async fn lost_to(&self, device: RemoteDevice, controller: Option<String>, playing_on: Option<String>) {
        self.withdraw(device.id).await;
        self.connection.send_replace(RemoteConnection::Lost {
            device,
            reason: RemoteLostReason::Taken,
            code: None,
            retry_in_ms: 0,
            controller,
            playing_on,
        });
    }

    /// Tells the service this device no longer waits for `device_id` on the relay; the device stops waiting too.
    async fn withdraw(&self, device_id: i64) {
        if !self.asked.lock().unwrap().remove(&device_id) {
            return;
        }
        let Some(token) = (self.session_token)() else { return };
        if let Ok(Err(error)) = tokio::time::timeout(WITHDRAW_TIMEOUT, self.api.withdraw(token, device_id)).await {
            // The pair ends by itself a minute after both sides left it.
            self.log.warn("remote play: withdrawing the relay request failed", Some(&error));
        }
    }

    async fn control(self: Arc<Self>, first: RemoteDevice) {
        let mut props = Map::new();
        props.insert("device".into(), Value::from(first.id));
        let log = self.log.fork_with("control", props);
        let mut device = Some(first.clone());
        let mut known = first;
        let mut backoff_ms = FIRST_RETRY_MS;
        let mut rejoin: Option<Arc<RelayPair>> = None;
        let failures = Arc::new(CaptureOnce::default());
        loop {
            let mut reason = RemoteLostReason::DeviceOff;
            let mut code = None;
            if let Some(target) = device.clone() {
                let key = target.key.clone().filter(|_| target.online);
                let gap = target.version_gap();
                match (key, gap) {
                    (Some(_), Some(gap)) => {
                        // Known from its record: no connection is opened to find it out.
                        known = target;
                        reason = lost_reason(gap);
                        backoff_ms = MAX_BACKOFF_MS;
                    }
                    (Some(key), None) => {
                        known = target.clone();
                        self.connection.send_replace(if target.lan.is_some() {
                            RemoteConnection::ConnectingLan(target.clone())
                        } else {
                            RemoteConnection::WaitingForDevice(target.clone())
                        });
                        let attempt = Arc::new(Attempt { failures: failures.clone(), ..Attempt::default() });
                        let opened = self.clone().open(&target, &key, rejoin.take(), attempt.clone(), &log).await;
                        if let Some(opened) = opened {
                            self.connection.send_replace(match opened.session.transport {
                                RemoteTransport::Lan => RemoteConnection::ConnectedLan(target.clone()),
                                RemoteTransport::Relay => RemoteConnection::ConnectedRelay(target.clone()),
                            });
                            log.info(&format!("remote play: controlling over {}", opened.session.transport.name()));
                            // The local network won: the device need not come to the relay for this session.
                            let withdrawing = opened.relay.is_none().then(|| {
                                let inner = self.clone();
                                let id = target.id;
                                AbortOnDrop(tokio::spawn(async move { inner.withdraw(id).await }))
                            });
                            let ended = opened.session.run(&self.player).await;
                            if let Some(mut withdrawing) = withdrawing {
                                if ended.is_err() {
                                    withdrawing.0.abort();
                                }
                                let _ = (&mut withdrawing.0).await;
                            }
                            if let Some(relay) = &opened.relay {
                                relay.close();
                            }
                            let closed = match ended {
                                Ok(()) => None,
                                Err(PipeError::Taken { controller, playing_on }) => {
                                    log.info(if playing_on.is_some() {
                                        "remote play: the device plays on another now"
                                    } else {
                                        "remote play: a newer connection of this device's id took the device over"
                                    });
                                    self.lost_to(target, controller, playing_on).await;
                                    return;
                                }
                                Err(error) => {
                                    log.warn("remote play: the connection to the device broke", Some(&error));
                                    error.relay_closed().then_some(error)
                                }
                            };
                            if closed.as_ref().is_some_and(PipeError::unauthorized) {
                                if let Some(token) = opened.token {
                                    (self.session_ended)(token).await;
                                }
                                self.player.clear();
                                self.connection.send_replace(RemoteConnection::Off);
                                return;
                            }
                            rejoin = opened.pair.filter(|_| !closed.as_ref().is_some_and(PipeError::pair_gone));
                            if let Some(pair) = &rejoin {
                                pair.lost_at.store(monotonic_ms(), Ordering::Release);
                            }
                            reason = RemoteLostReason::Dropped;
                            backoff_ms = if closed.as_ref().is_some_and(PipeError::rate_limited) {
                                2 * RATE_LIMIT_WAIT_MS
                            } else {
                                FIRST_RETRY_MS
                            };
                        } else {
                            if attempt.signed_out.load(Ordering::Acquire) {
                                self.player.clear();
                                self.connection.send_replace(RemoteConnection::Off);
                                return;
                            }
                            let taken = attempt.taken.lock().unwrap().take();
                            if let Some(PipeError::Taken { controller, playing_on }) = taken {
                                self.lost_to(target, controller, playing_on).await;
                                return;
                            }
                            let hello_gap = *attempt.version_gap.lock().unwrap();
                            if hello_gap.is_some() {
                                backoff_ms = MAX_BACKOFF_MS;
                            }
                            reason = if let Some(gap) = hello_gap {
                                lost_reason(gap)
                            } else if attempt.refused.load(Ordering::Acquire) {
                                RemoteLostReason::Refused
                            } else if attempt.device_off.load(Ordering::Acquire) {
                                RemoteLostReason::DeviceOff
                            } else {
                                RemoteLostReason::Unreachable
                            };
                            code = attempt.code.lock().unwrap().clone();
                            if attempt.rate_limited.load(Ordering::Acquire) {
                                backoff_ms = backoff_ms.max(2 * RATE_LIMIT_WAIT_MS);
                            }
                        }
                    }
                    (None, _) => {}
                }
            }
            let wait = random_in(backoff_ms / 2, backoff_ms + 1);
            self.connection.send_replace(RemoteConnection::Lost {
                device: known.clone(),
                reason,
                code,
                retry_in_ms: wait,
                controller: None,
                playing_on: None,
            });
            tokio::time::sleep(Duration::from_millis(wait as u64)).await;
            backoff_ms = (backoff_ms * 2).min(MAX_BACKOFF_MS);
            // A restarted device has a new key, a moved one another address: every retry starts from its record.
            device = match self.list().await {
                Ok(devices) => devices.into_iter().find(|candidate| candidate.id == known.id),
                Err(refusal) if refusal.unauthorized() => {
                    self.player.clear();
                    self.connection.send_replace(RemoteConnection::Off);
                    return;
                }
                Err(refusal @ RemoteDevicesError::Refusal { .. }) => {
                    log.warn("remote play: listing the devices was refused", Some(&refusal));
                    Some(known.clone())
                }
                Err(error) => {
                    failures.report(&log, &error, "remote play: listing the devices failed");
                    Some(known.clone())
                }
            };
        }
    }

    /// Every local address and the relay at once; the first finished handshake wins and the rest are dropped.
    async fn open(
        self: Arc<Self>,
        device: &RemoteDevice,
        key: &[u8],
        rejoin: Option<Arc<RelayPair>>,
        attempt: Arc<Attempt>,
        log: &Logger,
    ) -> Option<Opened> {
        let (winner, mut won) = oneshot::channel();
        *attempt.winner.lock().unwrap() = Some(winner);
        let mut lan = JoinSet::new();
        if let Some(endpoint) = &device.lan {
            for address in &endpoint.addresses {
                let (inner, attempt, log) = (self.clone(), attempt.clone(), log.clone());
                let (address, port, key) = (address.clone(), endpoint.port, key.to_vec());
                lan.spawn(async move { inner.try_lan(&key, &address, port, &attempt, &log).await });
            }
        }
        let any_lan = !lan.is_empty();
        let mut relay = JoinSet::new();
        let relay_task = {
            let (inner, attempt, log) = (self.clone(), attempt.clone(), log.clone());
            let (device, key) = (device.clone(), key.to_vec());
            relay.spawn(async move { inner.try_relay(&device, &key, rejoin, &attempt, &log).await })
        };
        let settled = async {
            while lan.join_next().await.is_some() {}
            if any_lan && !relay_task.is_finished() && !attempt.completed() {
                self.connection.send_replace(RemoteConnection::WaitingForDevice(device.clone()));
            }
            while relay.join_next().await.is_some() {}
            attempt.complete(None);
        };
        tokio::select! {
            biased;
            opened = &mut won => opened.ok().flatten(),
            () = settled => won.await.ok().flatten(),
        }
    }

    async fn try_lan(&self, key: &[u8], address: &str, port: u16, attempt: &Attempt, log: &Logger) {
        let opening = async {
            let handshake = tokio::time::timeout(LAN_TIMEOUT, async {
                let pipe: Arc<dyn BytePipe> = Arc::new(connect_lan(address, port, LAN_TIMEOUT).await?);
                let (name, id) = ((self.controller_name)(), (self.controller_id)().await);
                ControllerSession::handshake(pipe, key, name, id).await
            })
            .await;
            let Ok(handshake) = handshake else { return Ok(None) };
            let first_state = handshake?.first_state(RemoteTransport::Lan, log.clone());
            tokio::time::timeout(FIRST_STATE_TIMEOUT, first_state).await.ok().transpose()
        }
        .await;
        match opening {
            Ok(Some(session)) => {
                attempt.complete(Some(Opened { session, relay: None, pair: None, token: None }));
            }
            Ok(None) => {}
            Err(failure) if failure.is_protocol() => attempt.refuse(failure, log),
            Err(failure @ PipeError::Taken { .. }) => attempt.taken(failure, log),
            Err(failure) => log.debug(|| format!("remote play: no local route: {failure}")),
        }
    }

    async fn try_relay(
        &self,
        device: &RemoteDevice,
        key: &[u8],
        rejoin: Option<Arc<RelayPair>>,
        attempt: &Attempt,
        log: &Logger,
    ) {
        let Some(token) = (self.session_token)() else {
            attempt.signed_out.store(true, Ordering::Release);
            return;
        };
        self.asked.lock().unwrap().insert(device.id);
        if let Some(rejoin) = rejoin
            && monotonic_ms() - rejoin.lost_at.load(Ordering::Acquire) < REJOIN_WINDOW.as_millis() as i64
        {
            if self.try_pair(&token, key, rejoin, REJOIN_PEER_WAIT, attempt, log).await {
                return;
            }
            if attempt.signed_out.load(Ordering::Acquire) || attempt.rate_limited.load(Ordering::Acquire) {
                return;
            }
        }
        let asked = self.api.connect(token.clone(), device.id).await;
        let ticket = match self.authed(token.clone(), asked).await {
            Ok(ticket) => ticket,
            Err(refusal @ RemoteDevicesError::Refusal { .. }) => {
                if refusal.unauthorized() {
                    attempt.signed_out.store(true, Ordering::Release);
                }
                *attempt.code.lock().unwrap() = refusal.code();
                log.warn("remote play: asking for a relay pair was refused", Some(&refusal));
                return;
            }
            Err(error) => {
                *attempt.code.lock().unwrap() = error.code();
                attempt.failures.report(log, &error, "remote play: asking for a relay pair failed");
                return;
            }
        };
        let Some(ticket) = ticket else {
            attempt.device_off.store(true, Ordering::Release);
            return;
        };
        let pair = Arc::new(RelayPair::new(ticket.relay, ticket.pair));
        self.try_pair(&token, key, pair, RELAY_PEER_WAIT, attempt, log).await;
    }

    /// Joins `pair` and waits up to `peer_wait` for the device there; true when this connection won.
    async fn try_pair(
        &self,
        token: &str,
        key: &[u8],
        pair: Arc<RelayPair>,
        peer_wait: Duration,
        attempt: &Attempt,
        log: &Logger,
    ) -> bool {
        let connect = self.api.relay(token.to_owned(), pair.relay.clone(), pair.pair.clone());
        let relay = RelaySocket::new(connect, log.clone(), pair.budget.clone());
        let opened = async {
            let stay = match tokio::time::timeout(peer_wait, relay.next_stay()).await {
                Ok(stay) => stay?,
                Err(_) => None,
            };
            let Some(stay) = stay else { return Ok(None) };
            let handshake = async {
                let (name, id) = ((self.controller_name)(), (self.controller_id)().await);
                ControllerSession::handshake(stay, key, name, id).await
            };
            let Ok(handshake) = tokio::time::timeout(RELAY_HANDSHAKE_TIMEOUT, handshake).await else { return Ok(None) };
            let first_state = handshake?.first_state(RemoteTransport::Relay, log.clone());
            tokio::time::timeout(FIRST_STATE_TIMEOUT, first_state).await.ok().transpose()
        }
        .await;
        match opened {
            Ok(Some(session)) => {
                let opened = Opened { session, relay: Some(relay), pair: Some(pair), token: Some(token.to_owned()) };
                return attempt.complete(Some(opened));
            }
            Ok(None) => {}
            Err(failure) if failure.is_protocol() => attempt.refuse(failure, log),
            Err(failure @ PipeError::Taken { .. }) => attempt.taken(failure, log),
            Err(failure) if failure.relay_closed() => {
                if failure.unauthorized() {
                    attempt.signed_out.store(true, Ordering::Release);
                    (self.session_ended)(token.to_owned()).await;
                }
                if failure.rate_limited() {
                    attempt.rate_limited.store(true, Ordering::Release);
                }
                log.warn("remote play: the relay closed the pair", Some(&failure));
            }
            Err(failure) => log.warn("remote play: the relay socket failed", Some(&failure)),
        }
        relay.close();
        false
    }

    // ---- the playing end ----

    async fn publish(
        self: &Arc<Self>,
        host: RemoteHost,
        identity: Arc<dyn Fn() -> RemoteDeviceIdentity + Send + Sync>,
    ) {
        let Some(token) = (self.session_token)() else { return };
        *self.published_as.lock().unwrap() = Some(token.clone());
        // New at every sign-in too: whoever knew this device through another account must not reach it with the old key.
        let record_key = secure_random_bytes(KEY_BYTES);
        let log = self.log.fork("publish");
        let listener = match LanListener::open() {
            Ok(listener) => Some(Arc::new(listener)),
            Err(error) => {
                log.warn("remote play: no local port to listen on, relay only", Some(&error));
                None
            }
        };
        let mut children = JoinSet::new();
        if let Some(listener) = &listener {
            let (inner, listener, host, log) = (self.clone(), listener.clone(), host.clone(), log.clone());
            let record_key = record_key.clone();
            children.spawn(async move { inner.accept_lan(&listener, &host, &record_key, &log).await });
        }
        // One socket per pair: an asked pair stays listed until this device is on it.
        let mut joined: HashMap<String, tokio::task::AbortHandle> = HashMap::new();
        let failures = CaptureOnce::default();
        // A restarted service has lost this device's record and its controllers' pairs: the record goes back at once
        // and the polls come quicker for a while, for the controllers that ask again.
        let restarted = Arc::new(Notify::new());
        let mut quick_until = 0;
        loop {
            let addresses = match &listener {
                Some(_) => local_addresses(&log).await,
                None => Some(Vec::new()),
            };
            let poll = match addresses {
                None => None,
                Some(addresses) => {
                    let lan = listener
                        .as_ref()
                        .filter(|_| !addresses.is_empty())
                        .map(|listener| LanEndpoint { addresses, port: listener.port() });
                    let device = identity();
                    let record = DeviceRecord {
                        name: remote_device_name(&device.name, &device.kind),
                        kind: device.kind,
                        key: record_key.clone(),
                        lan,
                    };
                    match self.api.publish(token.clone(), record).await {
                        Ok(poll) => Some(poll),
                        Err(refusal @ RemoteDevicesError::Refusal { .. }) => {
                            log.warn("remote play: publishing this device was refused", Some(&refusal));
                            if refusal.unauthorized() {
                                (self.session_ended)(token.clone()).await;
                                return;
                            }
                            None
                        }
                        Err(error) => {
                            failures.report(&log, &error, "remote play: publishing this device failed");
                            None
                        }
                    }
                }
            };
            while children.try_join_next().is_some() {}
            joined.retain(|_, task| !task.is_finished());
            for want in poll.as_ref().map(|poll| poll.want.as_slice()).unwrap_or_default() {
                if joined.contains_key(&want.pair) || joined.len() >= MAX_RELAY_PAIRS {
                    continue;
                }
                let (inner, host, token, want_pair) = (self.clone(), host.clone(), token.clone(), want.clone());
                let (restarted, record_key, log) = (restarted.clone(), record_key.clone(), log.clone());
                let task = children.spawn(async move {
                    inner.serve_relay(&host, &record_key, &token, &want_pair, &restarted, &log).await
                });
                joined.insert(want.pair.clone(), task);
            }
            let poll_ms = poll.map(|poll| poll.poll_ms.clamp(MIN_POLL_MS, MAX_POLL_MS)).unwrap_or(DEFAULT_POLL_MS);
            let restart_poll_ms = RESTART_POLL.as_millis() as i64;
            let wait_ms = if monotonic_ms() < quick_until { poll_ms.min(restart_poll_ms) } else { poll_ms };
            tokio::select! {
                () = restarted.notified() => {
                    quick_until = monotonic_ms() + RESTART_QUICK_MS;
                    tokio::time::sleep(RESTART_POLL).await;
                }
                () = tokio::time::sleep(Duration::from_millis(wait_ms as u64)) => {}
            }
        }
    }

    async fn accept_lan(&self, listener: &LanListener, host: &RemoteHost, record_key: &[u8], log: &Logger) {
        let strangers = Arc::new(Semaphore::new(MAX_UNAUTHENTICATED));
        let mut connections = JoinSet::new();
        let mut count: i64 = 0;
        loop {
            let pipe = match listener.accept().await {
                Ok(pipe) => pipe,
                Err(error @ AcceptError::Connection(_)) => {
                    log.warn("remote play: a local connection failed before its handshake", Some(&error));
                    continue;
                }
                Err(error @ AcceptError::Listener(_)) => {
                    log.warn("remote play: the local listener stopped", Some(&error));
                    break;
                }
            };
            while connections.try_join_next().is_some() {}
            let Ok(permit) = strangers.clone().try_acquire_owned() else {
                pipe.close();
                continue;
            };
            count += 1;
            let mut props = Map::new();
            props.insert("transport".into(), Value::from("lan"));
            props.insert("connection".into(), Value::from(count));
            let connection_log = log.fork_with("controller", props);
            let (host, key) = (host.clone(), record_key.to_vec());
            connections.spawn(async move {
                let pipe: Arc<dyn BytePipe> = Arc::new(pipe);
                host.serve(pipe, &key, RemoteTransport::Lan, &connection_log, move || drop(permit)).await;
            });
        }
        while connections.join_next().await.is_some() {}
    }

    /// Joins the relay pair a phone asked for and serves it there, through its rejoins, until it stays away.
    async fn serve_relay(
        &self,
        host: &RemoteHost,
        record_key: &[u8],
        token: &str,
        want: &PairRequest,
        restarted: &Notify,
        log: &Logger,
    ) {
        let mut props = Map::new();
        props.insert("transport".into(), Value::from("relay"));
        props.insert("from".into(), Value::from(want.from.unwrap_or(-1)));
        let connection_log = log.fork_with("controller", props);
        let mut failures: u32 = 0;
        let mut strangers: u32 = 0;
        let budget = Arc::new(RelayBudget::new());
        loop {
            let connect = self.api.relay(token.to_owned(), RELAY_PATH.to_owned(), want.pair.clone());
            let relay = RelaySocket::new(connect, connection_log.clone(), budget.clone());
            // A socket that broke under a session fails the next wait and is opened again below.
            let failure = loop {
                let stay = match tokio::time::timeout(REJOIN_WINDOW, relay.next_stay()).await {
                    Err(_) | Ok(Ok(None)) => return,
                    Ok(Ok(Some(stay))) => stay,
                    Ok(Err(failure)) => break Some(failure),
                };
                failures = 0;
                // A stay may end before its handshake (the phone's socket was replaced, it came with an old key and
                // comes again with the new one): this device stays on the pair for the next, a few times.
                let pipe: Arc<dyn BytePipe> = stay.clone();
                if host.serve(pipe, record_key, RemoteTransport::Relay, &connection_log, || {}).await {
                    strangers = 0;
                } else {
                    strangers += 1;
                    if strangers >= RELAY_RETRIES {
                        return;
                    }
                }
                // Ended from this end with the peer still on the pair: only this socket's close tells it.
                if !stay.left() {
                    break None;
                }
            };
            relay.close();
            if let Some(failure) = failure {
                if failure.relay_closed() {
                    if failure.unauthorized() {
                        (self.session_ended)(token.to_owned()).await;
                    }
                    if failure.restarted() {
                        restarted.notify_one();
                    }
                    connection_log.log(Level::Info, "remote play: the relay closed the pair", Some(&failure));
                    return;
                }
                connection_log.warn("remote play: the relay socket failed", Some(&failure));
                failures += 1;
                if failures > RELAY_RETRIES {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(RELAY_RETRY_MS * u64::from(failures))).await;
        }
    }
}
