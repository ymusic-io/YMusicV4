use std::any::Any;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::stream::FuturesUnordered;
use futures::{FutureExt, SinkExt, StreamExt};
use serde_json::{Map, Value, json};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use ym_common::log::Logger;
use ym_settings::SettingsStore;
use ym_ymusic_account::{YmusicAccountState, YmusicAccounts};

use crate::api::{HttpYmixApi, LiveSocket, YmixApi, YmixError, YmixRefusal, YmixResult};
use crate::filter::YmixVideoMeta;
use crate::models::{
    self, JsonObject, YmixCandidate, YmixChatMessage, YmixLiveTicket, YmixMe, YmixMyVotes, YmixPlay, YmixRoomInfo,
    YmixRoomList, YmixRules, YmixWatched, chart_order,
};
use crate::sorted_index_map::SortedIndexMap;
use crate::station_models::{self, YmixPlaylist, YmixStation};

/// The service's last answer to whether ymix is on; false until it first answers.
pub const ENABLED_KEY: &str = "ymix.enabled";
/// The service's last answer to whether it has stations; false until it first answers.
pub const STATIONS_KEY: &str = "ymix.stations";

/// Each wait is a random time from half the backoff to all of it: a leaf's sockets dropping together
/// spread out.
const MIN_BACKOFF: Duration = Duration::from_millis(1_000);
const MAX_BACKOFF: Duration = Duration::from_millis(30_000);
/// The first wait after a socket that lasted, at random in this range; a `bye`'s `retryMs` stands
/// instead.
const RECONNECT_MIN: Duration = Duration::from_millis(500);
const RECONNECT_MAX: Duration = Duration::from_millis(5_000);
/// A socket open this long starts the backoff over; one dropped sooner keeps backing off.
const LASTED_MS: i64 = 30_000;
const OFFLINE_AFTER_FAILURES: u32 = 2;
const LOOP_FAILURE_CODE: &str = "R33010";
const SILENCE_MS: i64 = 45_000;
const WATCHDOG_TICK: Duration = Duration::from_millis(5_000);
/// The server drops a socket it heard nothing from for a while, so one that sent nothing for this
/// long pings (its pong also answers a silent channel).
const KEEPALIVE_MS: i64 = 25_000;
const CLOCK_SAMPLES: u32 = 5;
const CLOCK_SAMPLE_GAP: Duration = Duration::from_millis(250);
const CLOCK_GAP_MS: i64 = 1_000;
const CLOCK_SAMPLES_KEPT: usize = 8;
const CLOCK_SAMPLE_MAX_AGE_MS: i64 = 15 * 60_000;
/// How fast two device clocks may part: 50 parts per million, a phone crystal's worst.
const CLOCK_DRIFT_PER_MS: f64 = 50e-6;
const MAX_CHAT: usize = 200;
const TOP_N: usize = 30;
const MAX_WATCHED: usize = 30;
const TICKET_SCHEME: &str = "Ticket ";
/// A held live ticket this close to its expiry is replaced before a connect.
const TICKET_MARGIN_MS: i64 = 60_000;

/// `Offline`: the room never loaded and its last two tries failed; it keeps trying. `Failed`: the
/// live channel stopped on a fault ([`YmixRoomState::failure`]) and waits for [`YmixRoom::retry_now`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum YmixConnection {
    #[default]
    Idle,
    Connecting,
    Live,
    Reconnecting,
    Offline,
    Failed,
}

/// The watched room or station as the live channel last described it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixRoomState {
    pub room_id: Option<String>,
    pub connection: YmixConnection,
    /// A `state` for `room_id` has arrived.
    pub loaded: bool,
    pub listeners: i32,
    pub now: Option<YmixPlay>,
    pub next: Option<YmixPlay>,
    /// The chart's first n in [`chart_order`]: the rank shown is the position. Live only while the
    /// chart is viewed.
    pub top: Arc<[Arc<YmixCandidate>]>,
    /// The songs [`YmixRoom::watch`] follows, by video id, as far as the room has said.
    pub watched: HashMap<String, YmixWatched>,
    /// Oldest first, without blocked authors. Live only while the chat is viewed.
    pub chat: Arc<Vec<Arc<YmixChatMessage>>>,
    /// Messages this install reported: shown as hidden.
    pub reported: BTreeSet<i64>,
    /// `None` while signed out.
    pub me: Option<YmixMe>,
    /// The signed-in account's tickets on this room's songs; empty while signed out.
    pub my_votes: YmixMyVotes,
    /// The room's own once its `state` sent them, the defaults until then.
    pub rules: YmixRules,
    /// The joined station (a station id joined; `None` for a room), kept by its ver. Its `now` and
    /// `listeners` are as of that ver: the live ones are [`Self::now`] and [`Self::listeners`].
    pub station: Option<YmixStation>,
    /// The joined station's playlist. Live only while it is viewed or listened to; `None` for a room.
    pub playlist: Option<Arc<YmixPlaylist>>,
    /// The service refused the join (`unknown_room`).
    pub error: Option<String>,
    /// While waiting to try the live channel again: when, server clock.
    pub retry_at: Option<i64>,
    /// While `connection` is `Failed`: the fault's error code, for the user to report.
    pub failure: Option<String>,
}

impl YmixRoomState {
    fn of(room_id: Option<&str>) -> Self {
        Self {
            room_id: room_id.map(str::to_owned),
            connection: YmixConnection::Idle,
            loaded: false,
            listeners: 0,
            now: None,
            next: None,
            top: Arc::default(),
            watched: HashMap::new(),
            chat: Arc::default(),
            reported: BTreeSet::new(),
            me: None,
            my_votes: YmixMyVotes::default(),
            rules: YmixRules::fallback(room_id),
            station: None,
            playlist: None,
            error: None,
            retry_at: None,
            failure: None,
        }
    }

    /// The play on at `server_now`: [`Self::now`], until the last play of a station gone off air has ended. No frame
    /// says a play ended, and going off air withdraws a locked-in [`Self::next`] without a frame of its own.
    pub fn playing_at(&self, server_now: i64) -> Option<&YmixPlay> {
        self.now.as_ref().filter(|now| {
            !(self.station.as_ref().is_some_and(|station| !station.on_air) && server_now >= now.ends_at())
        })
    }
}

impl Default for YmixRoomState {
    fn default() -> Self {
        Self::of(None)
    }
}

/// One screen (or other viewer) telling the room what it shows ([`YmixRoom::view`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct YmixViewer(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct View {
    chart: bool,
    chat: bool,
    playlist: bool,
    listen: bool,
}

impl View {
    /// A station sends its playlist to a screen showing it and to a listener.
    fn takes_playlist(self) -> bool {
        self.playlist || self.listen
    }
}

impl Default for View {
    fn default() -> Self {
        Self { chart: false, chat: false, playlist: false, listen: true }
    }
}

/// What one viewer shows, of `room_id` only when set.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ViewerView {
    chart: bool,
    chat: bool,
    playlist: bool,
    room_id: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stream {
    Rank,
    Chat,
}

impl Stream {
    fn name(self) -> &'static str {
        match self {
            Stream::Rank => "rank",
            Stream::Chat => "chat",
        }
    }
}

/// The room's state that only the live channel's loop and the calls answering into it touch: the
/// chart (n + 1 held, the first `chart_size` shown), how each viewed stream links up, the last view
/// the socket was told, and the authors blocked since the account signed in.
struct Confined {
    chart: SortedIndexMap<String, Arc<YmixCandidate>>,
    chart_size: usize,
    rank_link: StreamLink,
    chat_link: StreamLink,
    sent_view: View,
    /// The service filters the account's whole block list from the chat it sends; this hides what
    /// was already received or in flight.
    blocked: HashSet<i64>,
    /// This install's id, which every station `join` carries so a signed-out listener counts once.
    install_id: Option<String>,
}

#[derive(Clone, Copy)]
struct ClockSample {
    offset_ms: i64,
    rtt_ms: i64,
    taken_at: i64,
}

impl ClockSample {
    fn error_bound_ms(&self, now: i64) -> f64 {
        self.rtt_ms as f64 / 2. + (now - self.taken_at) as f64 * CLOCK_DRIFT_PER_MS
    }
}

/// `origin`'s `time` answer, sent at `sent_at` local, `server_at` in it.
struct LeafAnswer {
    origin: String,
    sent_at: i64,
    server_at: i64,
}

/// The room's state as every reader gets it: one `Arc`, copied only by a change made while a reader still holds
/// the last one, and then without its big lists, which are shared.
struct SharedState(watch::Sender<Arc<YmixRoomState>>);

impl SharedState {
    fn new() -> Self {
        Self(watch::Sender::new(Arc::default()))
    }

    fn borrow(&self) -> watch::Ref<'_, Arc<YmixRoomState>> {
        self.0.borrow()
    }

    fn subscribe(&self) -> watch::Receiver<Arc<YmixRoomState>> {
        self.0.subscribe()
    }

    fn send_replace(&self, state: YmixRoomState) {
        self.0.send_replace(Arc::new(state));
    }

    fn send_modify(&self, modify: impl FnOnce(&mut YmixRoomState)) {
        self.0.send_modify(|state| modify(Arc::make_mut(state)));
    }

    fn send_if_modified(&self, modify: impl FnOnce(&mut YmixRoomState) -> bool) -> bool {
        self.0.send_if_modified(|state| modify(Arc::make_mut(state)))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn random_between(low: Duration, high: Duration) -> Duration {
    Duration::from_millis(rand::random_range(low.as_millis() as u64..=high.as_millis() as u64))
}

fn wall_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// A live room (the JVM `YmixRoom`): [`Self::join`] watches a room or a station over the live channel (one
/// web socket per instance; switching is another `join` on it), [`Self::state`] is what it says,
/// and votes / chat / reports go out with the ymusic account's token. The socket reconnects with
/// backoff when it drops, falls silent for 45 s or says `bye`, and again whenever the account changes.
///
/// [`Self::server_now`] is the server clock from the protocol's ping samples, for the live play
/// position.
pub struct YmixRoom<Api = HttpYmixApi> {
    api: Api,
    accounts: Option<Arc<YmusicAccounts>>,
    settings: Option<Arc<dyn SettingsStore>>,
    log: Logger,
    /// The live channel's leaves (`https://` origins), raced before every connect; ymix stays hidden
    /// without one.
    leaves: watch::Receiver<Vec<String>>,
    /// The local timeline every server time is mapped onto: monotonic, so a change of the device's
    /// clock moves nothing.
    epoch: std::time::Instant,
    room: watch::Sender<Option<String>>,
    state: SharedState,
    me: watch::Sender<Option<YmixMe>>,
    offset_ms: AtomicI64,
    clock_sampled: AtomicBool,
    /// The best recent clock samples ([`Self::take_clock_sample`]), best first; the offset is the
    /// first one's.
    clock_samples: Mutex<Vec<ClockSample>>,
    /// The service's last answer to whether ymix is on, kept across launches; false until it first answers.
    service_enabled: watch::Sender<bool>,
    /// The service's last answer to whether it has stations, kept across launches; false until it first
    /// answers.
    service_stations: watch::Sender<bool>,
    /// Whether ymix shows: the service has it on and has stations, and there is a leaf to watch a room over.
    enabled: watch::Sender<bool>,
    /// A live ticket and the session token it was issued for: a ticket names its account, so a new
    /// session never reuses it.
    ticket: Mutex<Option<(YmixLiveTicket, String)>>,
    /// The room and the last event the held state covers, for a reconnect's `since`.
    resume: Mutex<Option<(String, i64)>>,
    /// What each viewer shows; the room sends a stream while any of them shows it.
    viewers: watch::Sender<HashMap<YmixViewer, ViewerView>>,
    next_viewer: AtomicU64,
    watch_wanted: watch::Sender<Vec<String>>,
    /// The socket counts as a listener of the joined room ([`Self::listen`]); the service's default is true.
    listening: watch::Sender<bool>,
    /// Cuts the wait before the next connect attempt short ([`Self::retry_now`]).
    retry_kick: mpsc::Sender<()>,
    confined: Mutex<Confined>,
    /// The room's own tasks, the live channel's among them; [`Self::close`] ends them.
    tasks: Mutex<Vec<tokio::task::AbortHandle>>,
}

/// One web socket: what it ended with, and what it holds of the joined room.
struct Session {
    opened: bool,
    opened_at: i64,
    bye_retry: Option<Duration>,
    /// `bye` arrived: the socket is to close.
    closing: bool,
    joined: Option<String>,
    join_view: View,
    /// A join awaits its `state`: room frames before it belong to the previous room or are in that
    /// state.
    awaiting_state: bool,
    last_heard: i64,
    last_sent: i64,
    outbox: Vec<Value>,
}

impl Session {
    fn new(now: i64) -> Self {
        Self {
            opened: false,
            opened_at: 0,
            bye_retry: None,
            closing: false,
            joined: None,
            join_view: View::default(),
            awaiting_state: false,
            last_heard: now,
            last_sent: now,
            outbox: Vec::new(),
        }
    }

    /// The socket stayed open [`LASTED_MS`] or longer: the backoff starts over.
    fn lasted(&self, now: i64) -> bool {
        self.opened && now - self.opened_at >= LASTED_MS
    }
}

/// The clock's measuring: a batch of pings when the socket opens and after a
/// [`YmixRoom::clock_gapped`], then a rest in which the keepalive's pongs are the clock samples.
#[derive(Clone, Copy)]
enum ClockPhase {
    Batch { sent: u32, at: Instant },
    Rest { local_start: i64, wall_start: i64 },
}

impl ClockPhase {
    /// When the batch's next ping is due; never while resting.
    async fn next_ping(self) {
        match self {
            ClockPhase::Batch { at, .. } => tokio::time::sleep_until(at).await,
            ClockPhase::Rest { .. } => std::future::pending().await,
        }
    }
}

impl<Api: YmixApi + 'static> YmixRoom<Api> {
    pub fn new(
        api: Api,
        accounts: Option<Arc<YmusicAccounts>>,
        settings: Option<Arc<dyn SettingsStore>>,
        tokio: &Handle,
        logger: &Logger,
        leaves: watch::Receiver<Vec<String>>,
    ) -> Arc<Self> {
        let saved = |key| settings.as_ref().and_then(|settings| settings.boolean(key, false).ok()).unwrap_or(false);
        let (service_enabled, service_stations) = (saved(ENABLED_KEY), saved(STATIONS_KEY));
        let enabled = service_enabled && service_stations && !leaves.borrow().is_empty();
        let (retry_kick, kicks) = mpsc::channel(1);
        let room = Arc::new(Self {
            api,
            accounts,
            settings,
            log: logger.fork("ymix"),
            leaves,
            epoch: std::time::Instant::now(),
            room: watch::Sender::new(None),
            state: SharedState::new(),
            me: watch::Sender::new(None),
            offset_ms: AtomicI64::new(0),
            clock_sampled: AtomicBool::new(false),
            clock_samples: Mutex::new(Vec::new()),
            service_enabled: watch::Sender::new(service_enabled),
            service_stations: watch::Sender::new(service_stations),
            enabled: watch::Sender::new(enabled),
            ticket: Mutex::new(None),
            resume: Mutex::new(None),
            viewers: watch::Sender::new(HashMap::new()),
            next_viewer: AtomicU64::new(0),
            watch_wanted: watch::Sender::new(Vec::new()),
            listening: watch::Sender::new(true),
            retry_kick,
            confined: Mutex::new(Confined {
                chart: SortedIndexMap::new(|left: &Arc<YmixCandidate>, right: &Arc<YmixCandidate>| {
                    chart_order(left, right)
                }),
                chart_size: TOP_N,
                rank_link: StreamLink::default(),
                chat_link: StreamLink::default(),
                sent_view: View::default(),
                blocked: HashSet::new(),
                install_id: None,
            }),
            tasks: Mutex::new(Vec::new()),
        });
        *lock(&room.tasks) = vec![
            tokio.spawn(room.clone().supervise(kicks)).abort_handle(),
            tokio.spawn(room.clone().follow_enabled()).abort_handle(),
        ];
        room
    }

    /// Ends every task of the room, the live channel's socket included: its service is going away.
    pub fn close(&self) {
        for task in lock(&self.tasks).drain(..) {
            task.abort();
        }
    }

    pub fn state(&self) -> Arc<YmixRoomState> {
        self.state.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<Arc<YmixRoomState>> {
        self.state.subscribe()
    }

    /// The signed-in account in or out of a room: read once ymix is on and an account is signed in (by an
    /// instance with settings), then as every room `state` / `me`, vote and purchase answers it; `None` while
    /// signed out. Its `can_vote` is no particular room's.
    pub fn me(&self) -> Option<YmixMe> {
        self.me.borrow().clone()
    }

    pub fn subscribe_me(&self) -> watch::Receiver<Option<YmixMe>> {
        self.me.subscribe()
    }

    /// The room joined, as soon as [`Self::join`] returns.
    pub fn room_id(&self) -> Option<String> {
        self.room.borrow().clone()
    }

    fn local_now(&self) -> i64 {
        self.epoch.elapsed().as_millis() as i64
    }

    /// The server clock now, epoch ms.
    pub fn server_now(&self) -> i64 {
        self.local_now() + self.offset_ms.load(Ordering::Relaxed)
    }

    /// Watches `room_id`, a room or a station ([`YmixStation::is_station_id`]); a different one starts empty
    /// until its `state` arrives.
    pub fn join(&self, room_id: &str) {
        if self.room.borrow().as_deref() == Some(room_id) {
            return;
        }
        if self.state.borrow().connection == YmixConnection::Failed {
            self.retry_now();
        }
        let reported = self.state.borrow().reported.clone();
        self.state.send_replace(YmixRoomState {
            connection: YmixConnection::Connecting,
            reported,
            ..YmixRoomState::of(Some(room_id))
        });
        self.room.send_replace(Some(room_id.to_owned()));
    }

    /// Tries the live channel now instead of waiting out the backoff.
    pub fn retry_now(&self) {
        // Full: a kick is pending already, which is all this asks for.
        let _ = self.retry_kick.try_send(());
    }

    pub fn leave(&self) {
        self.room.send_replace(None);
        let reported = self.state.borrow().reported.clone();
        self.state.send_replace(YmixRoomState { reported, ..YmixRoomState::default() });
    }

    /// A new viewer for [`Self::view`].
    pub fn viewer(&self) -> YmixViewer {
        YmixViewer(self.next_viewer.fetch_add(1, Ordering::Relaxed))
    }

    /// What `viewer` shows now: the room sends the chart ([`YmixRoomState::top`]) while any viewer has
    /// `chart`, the chat while any has `chat`, and a station its playlist ([`YmixRoomState::playlist`]) while
    /// any has `playlist` or the socket listens ([`Self::listen`]). All false when it is off screen or the app
    /// is in the background. With `room_id` it counts only while that room is joined, so it can be set before
    /// the [`Self::join`] that carries it.
    pub fn view(&self, viewer: YmixViewer, chart: bool, chat: bool, playlist: bool, room_id: Option<&str>) {
        self.viewers.send_if_modified(|current| {
            if chart || chat || playlist {
                let view = ViewerView { chart, chat, playlist, room_id: room_id.map(str::to_owned) };
                if current.get(&viewer) == Some(&view) {
                    return false;
                }
                current.insert(viewer, view);
                true
            } else {
                current.remove(&viewer).is_some()
            }
        });
    }

    /// Whether the socket counts as a listener of the joined room: sent in every `join`'s `view` and, when it
    /// changes, as a `view`. Off, the room is watched without being heard.
    pub fn listen(&self, on: bool) {
        self.listening.send_if_modified(|held| std::mem::replace(held, on) != on);
    }

    fn listening(&self) -> bool {
        *self.listening.borrow()
    }

    /// The songs outside the chart to follow (search results), the first [`MAX_WATCHED`]; empty for
    /// none.
    pub fn watch(&self, video_ids: &[String]) {
        let mut ids: Vec<String> = Vec::new();
        for id in video_ids {
            if ids.len() == MAX_WATCHED {
                break;
            }
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        self.watch_wanted.send_if_modified(|current| {
            let changed = *current != ids;
            current.clone_from(&ids);
            changed
        });
        self.state.send_if_modified(|current| {
            let before = current.watched.len();
            current.watched.retain(|video_id, _| ids.contains(video_id));
            current.watched.len() != before
        });
    }

    pub async fn rooms(&self) -> YmixResult<Vec<YmixRoomInfo>> {
        let token = self.session_token();
        Ok(self.room_list(token.as_deref()).await?.rooms)
    }

    /// The room list; only its rooms' `can_vote` depend on `token`.
    async fn room_list(&self, token: Option<&str>) -> YmixResult<YmixRoomList> {
        let list = self.api.rooms(token).await?;
        if self.service_enabled.send_replace(list.enabled) != list.enabled {
            self.save_answer(ENABLED_KEY, list.enabled, "R33009").await;
        }
        if self.service_stations.send_replace(list.stations) != list.stations {
            self.save_answer(STATIONS_KEY, list.stations, "R33012").await;
        }
        Ok(list)
    }

    /// Whether ymix shows: the service has it on and has stations, and there is a leaf to watch a room over.
    pub fn enabled(&self) -> bool {
        *self.enabled.borrow()
    }

    pub fn subscribe_enabled(&self) -> watch::Receiver<bool> {
        self.enabled.subscribe()
    }

    /// Asks the service whether ymix is on and has stations; its last answer is kept when this fails.
    pub async fn check_enabled(&self) -> YmixResult<()> {
        self.rooms().await.map(|_| ())
    }

    /// Puts `amount` tickets on `video_id` in the watched room, with `meta` as the claim when the app
    /// read it. The account it answers lands in the state at once; the song's new numbers and the
    /// account's total on it come only from the live channel.
    pub async fn vote(
        &self,
        video_id: &str,
        amount: i32,
        meta: Option<&YmixVideoMeta>,
        captcha_token: Option<&str>,
    ) -> YmixResult<()> {
        let room_id = self.room_id().ok_or(YmixError::Precondition("no room joined"))?;
        let me = self
            .authed(async |token| self.api.vote(&token, &room_id, video_id, amount, meta, captcha_token).await)
            .await?;
        self.take_me(me.clone());
        self.state.send_if_modified(|current| {
            if current.room_id.as_deref() != Some(room_id.as_str()) {
                return false;
            }
            newer(&mut current.me, me)
        });
        Ok(())
    }

    pub async fn chat(&self, text: &str, captcha_token: Option<&str>) -> YmixResult<YmixChatMessage> {
        let room_id = self.room_id().ok_or(YmixError::Precondition("no room joined"))?;
        let message = self.authed(async |token| self.api.chat(&token, &room_id, text, captcha_token).await).await?;
        let confined = lock(&self.confined);
        self.add_chat(&confined.blocked, message.clone());
        Ok(message)
    }

    /// The account as another call answered it (a purchase): [`Self::me`], and nickname, tickets, Premium,
    /// badge, chat and the purchase block in the watched room's `me` when newer; its `can_vote` stays the
    /// room's own.
    pub fn apply_account(&self, account: &YmixMe) {
        self.take_me(account.clone());
        self.state.send_if_modified(|current| {
            let Some(me) = current.me.as_mut() else { return false };
            if account.ver <= me.ver {
                return false;
            }
            me.ver = account.ver;
            me.nickname.clone_from(&account.nickname);
            me.free_ticket_at = account.free_ticket_at;
            me.paid_tickets = account.paid_tickets;
            me.premium = account.premium;
            me.badge = account.badge;
            me.can_chat = account.can_chat;
            me.purchase_blocked = account.purchase_blocked;
            true
        });
    }

    pub async fn report_message(&self, message: &YmixChatMessage) -> YmixResult<()> {
        self.authed(async |token| self.api.report_message(&token, message.id).await).await?;
        self.state.send_modify(|current| {
            current.reported.insert(message.id);
        });
        Ok(())
    }

    /// Deletes `message`, the signed-in account's own, for everyone.
    pub async fn delete_message(&self, message: &YmixChatMessage) -> YmixResult<()> {
        self.authed(async |token| self.api.delete_message(&token, message.id).await).await?;
        self.state.send_modify(|current| Arc::make_mut(&mut current.chat).retain(|chat| chat.id != message.id));
        Ok(())
    }

    /// Blocks `message`'s author for the signed-in account: the service stops sending them, and what
    /// is held goes.
    pub async fn block(&self, message: &YmixChatMessage) -> YmixResult<()> {
        let user_id = message.user_id.ok_or(YmixError::Precondition("a message without its author id"))?;
        self.authed(async |token| self.api.block(&token, user_id).await).await?;
        let mut confined = lock(&self.confined);
        confined.blocked.insert(user_id);
        self.state.send_modify(|current| Arc::make_mut(&mut current.chat).retain(|chat| chat.user_id != Some(user_id)));
        Ok(())
    }

    /// The live track `seq` would not play here. Best effort: the next `now` moves on either way.
    pub async fn report_unplayable(&self, seq: i64) {
        let Some(room_id) = self.room_id() else { return };
        let token = self.session_token();
        if let Err(error) = self.api.report_unplayable(token.as_deref(), &room_id, seq).await {
            self.log.warn(&format!("ymix: reporting seq {seq} unplayable failed"), Some(&error));
        }
    }

    fn take_me(&self, incoming: YmixMe) {
        self.me.send_if_modified(|held| newer(held, incoming));
    }

    /// Keeps [`Self::enabled`] at the service's answers and a non-empty leaf list. A leaf list whose
    /// sender is gone keeps its last value.
    async fn follow_enabled(self: Arc<Self>) {
        let mut service = self.service_enabled.subscribe();
        let mut stations = self.service_stations.subscribe();
        let mut leaves = self.leaves.clone();
        let mut leaves_open = true;
        loop {
            let on =
                *service.borrow_and_update() && *stations.borrow_and_update() && !leaves.borrow_and_update().is_empty();
            self.enabled.send_if_modified(|held| std::mem::replace(held, on) != on);
            tokio::select! {
                changed = service.changed() => if changed.is_err() { return },
                changed = stations.changed() => if changed.is_err() { return },
                changed = leaves.changed(), if leaves_open => leaves_open = changed.is_ok(),
            }
        }
    }

    /// Reads [`Self::me`] for the account just signed in, once ymix is on, then never ends: a failure waits for the
    /// next sign-in or start, or a room's answer.
    async fn read_me_when_on(self: Arc<Self>) {
        if self.service_enabled.subscribe().wait_for(|on| *on).await.is_ok() {
            self.read_me().await;
        }
        std::future::pending::<()>().await
    }

    async fn read_me(&self) {
        let Some(token) = self.session_token() else { return };
        match self.authed(async |token| self.api.me(&token).await).await {
            Ok(me) if self.session_token().as_deref() == Some(token.as_str()) => self.take_me(me),
            Ok(_) => {}
            Err(error) => self.log.warn("ymix: reading the account failed", Some(&error)),
        }
    }

    fn session_token(&self) -> Option<String> {
        self.accounts.as_ref().and_then(|accounts| accounts.session_token())
    }

    async fn authed<T>(&self, call: impl AsyncFnOnce(String) -> YmixResult<T>) -> YmixResult<T> {
        let Some(token) = self.session_token() else {
            return Err(YmixError::Refusal(YmixRefusal::new("unauthorized", 401)));
        };
        let result = call(token.clone()).await;
        if let Err(YmixError::Refusal(refusal)) = &result
            && refusal.reason == "unauthorized"
            && let Some(accounts) = &self.accounts
        {
            accounts.session_ended(&token).await;
        }
        result
    }

    async fn save_answer(&self, key: &'static str, value: bool, code: &str) {
        let Some(settings) = self.settings.clone() else { return };
        settings.stage_raw(key, value.to_string());
        let written = tokio::task::spawn_blocking(move || settings.commit(key))
            .await
            .map_err(|error| -> ym_settings::SettingsError { Box::new(error) })
            .and_then(|result| result);
        if let Err(error) = written {
            self.log.warn(&format!("{code} setting {key} not saved"), Some(error.as_ref()));
        }
    }

    /// Connects while a room is joined, starting over whenever the account changes: another account's
    /// `me` may carry a lower ver, so it is dropped, and the new one takes a fresh state and has its
    /// [`Self::me`] read, which a room joined or left leaves running.
    async fn supervise(self: Arc<Self>, mut kicks: mpsc::Receiver<()>) {
        let mut rooms = self.room.subscribe();
        let mut accounts = self.accounts.as_ref().map(|accounts| accounts.subscribe());
        let account_now = |accounts: &mut Option<watch::Receiver<YmusicAccountState>>| {
            accounts.as_mut().and_then(|receiver| match &*receiver.borrow_and_update() {
                YmusicAccountState::SignedIn(account) => Some(account.id),
                YmusicAccountState::SignedOut => None,
            })
        };
        let mut active = rooms.borrow_and_update().is_some();
        let mut account = account_now(&mut accounts);
        let mut last_account = None;
        let mut me_read: Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(std::future::pending());
        loop {
            if last_account != Some(account) {
                last_account = Some(account);
                *lock(&self.resume) = None;
                lock(&self.confined).blocked.clear();
                self.state.send_if_modified(|current| {
                    let had_votes = !current.my_votes.songs.is_empty();
                    current.my_votes = YmixMyVotes::default();
                    current.me.take().is_some() || had_votes
                });
                self.me.send_if_modified(|held| held.take().is_some());
                // Started only after the reset, so its answer is never the one cleared. An instance without settings is
                // never told the service is on: its read would wait for good.
                me_read = match account {
                    Some(_) if self.settings.is_some() => Box::pin(self.clone().read_me_when_on()),
                    _ => Box::pin(std::future::pending()),
                };
            }
            let run = async {
                if active {
                    self.connection(&mut kicks).await;
                } else {
                    self.state.send_if_modified(|current| {
                        let changed = current.connection != YmixConnection::Idle;
                        current.connection = YmixConnection::Idle;
                        changed
                    });
                    std::future::pending::<()>().await;
                }
            };
            let change = async {
                loop {
                    tokio::select! {
                        changed = rooms.changed() => {
                            if changed.is_err() {
                                std::future::pending::<()>().await;
                            }
                            let now_active = rooms.borrow_and_update().is_some();
                            if now_active != active {
                                return (now_active, account);
                            }
                        }
                        changed = async {
                            match accounts.as_mut() {
                                Some(receiver) => receiver.changed().await,
                                None => std::future::pending().await,
                            }
                        } => {
                            if changed.is_err() {
                                std::future::pending::<()>().await;
                            }
                            let now_account = account_now(&mut accounts);
                            if now_account != account {
                                return (active, now_account);
                            }
                        }
                    }
                }
            };
            tokio::select! {
                () = run => {}
                (now_active, now_account) = change => {
                    active = now_active;
                    account = now_account;
                }
                () = &mut me_read => {}
            }
        }
    }

    /// The live channel for as long as the room is watched. [`Self::connect_loop`] retries only the
    /// network (an I/O failure, a 502–504 to the ticket call or the upgrade: a gateway answering for
    /// the service or a server not ready, a 404 from the ticket call) and the session's own refusals;
    /// anything else, a panic included, ends it: reported once and shown as `Failed`, with its own
    /// code or [`LOOP_FAILURE_CODE`], until [`Self::retry_now`] starts a fresh one.
    async fn connection(&self, kicks: &mut mpsc::Receiver<()>) {
        loop {
            let stopped = match AssertUnwindSafe(self.connect_loop(kicks)).catch_unwind().await {
                Ok(error) => error,
                Err(panic) => YmixError::technical(
                    LOOP_FAILURE_CODE,
                    "ymix: the live channel loop panicked".to_owned(),
                    Some(panic_message(panic.as_ref()).into()),
                ),
            };
            let (code, error) = match stopped {
                YmixError::Technical { code, .. } => (code, stopped),
                other => (
                    LOOP_FAILURE_CODE,
                    YmixError::technical(
                        LOOP_FAILURE_CODE,
                        "ymix: the live channel stopped".to_owned(),
                        Some(other.into()),
                    ),
                ),
            };
            self.log.capture_error("ymix: the live channel stopped", &error);
            while kicks.try_recv().is_ok() {}
            self.state.send_modify(|current| {
                current.connection = YmixConnection::Failed;
                current.retry_at = None;
                current.failure = Some(code.to_owned());
            });
            kicks.recv().await;
        }
    }

    /// Runs the live channel until a failure that is not the network nor the session's own refusal,
    /// which it returns.
    async fn connect_loop(&self, kicks: &mut mpsc::Receiver<()>) -> YmixError {
        let mut backoff = MIN_BACKOFF;
        let mut fresh_ticket_refused = false;
        let mut failures = 0;
        let waiting = |state: &YmixRoomState, failures: u32| {
            if state.loaded {
                YmixConnection::Reconnecting
            } else if failures >= OFFLINE_AFTER_FAILURES {
                YmixConnection::Offline
            } else {
                YmixConnection::Connecting
            }
        };
        loop {
            self.state.send_modify(|current| {
                current.connection = waiting(current, failures);
                current.retry_at = None;
                current.failure = None;
            });
            let token = self.session_token();
            let mut session = Session::new(self.local_now());
            let mut retry_now = false;
            let unknown_install = lock(&self.confined).install_id.is_none();
            if unknown_install && let Some(accounts) = &self.accounts {
                let install_id = accounts.install_id().await;
                lock(&self.confined).install_id = Some(install_id);
            }
            let outcome = match (self.race_leaves().await, token.as_deref()) {
                (None, _) => Ok(()),
                (Some(leaf), None) => self.run_session(&mut session, &leaf.origin, None).await,
                (Some(leaf), Some(token)) => match self.live_authorization(token).await {
                    Ok(None) => {
                        self.log.warn("ymix: the live ticket call answered 404", None);
                        Ok(())
                    }
                    Ok(Some(authorization)) => self.run_session(&mut session, &leaf.origin, Some(&authorization)).await,
                    Err(error) => Err(error),
                },
            };
            match outcome {
                Ok(()) => {}
                // A gateway with the service away (a deploy, a restart): retried like the network.
                Err(error @ YmixError::Socket { status: Some(502..=504), .. }) => {
                    self.log.warn("ymix: live channel upgrade refused", Some(&error));
                }
                Err(error @ YmixError::Socket { status: Some(status), .. }) => {
                    self.log.warn("ymix: live channel upgrade refused", Some(&error));
                    if status != 401 || token.is_none() {
                        return error;
                    }
                    // An expired ticket, not an ended session: the next attempt takes a new one at once.
                    // Once only: a fresh ticket refused too means the leaf can't read tickets.
                    *lock(&self.ticket) = None;
                    retry_now = !fresh_ticket_refused;
                    fresh_ticket_refused = true;
                }
                // The service away or not ready yet (`unavailable`): retried like the network.
                Err(
                    error @ (YmixError::Gateway { .. } | YmixError::Refusal(YmixRefusal { status: 502..=504, .. })),
                ) => {
                    self.log.warn("ymix: the live ticket call failed", Some(&error));
                }
                // The live ticket's call ended a dead session already; signing out restarts this loop anonymously.
                Err(YmixError::Refusal(refusal)) if refusal.reason == "unauthorized" => {}
                Err(error @ (YmixError::Network(_) | YmixError::Socket { status: None, .. })) => {
                    self.log.warn("ymix: live channel failed", Some(&error));
                }
                Err(error) => return error,
            }
            let lasted = session.lasted(self.local_now());
            if !self.clock_sampled.load(Ordering::Relaxed) {
                self.sample_clock_over_rest().await;
            }
            if session.opened {
                fresh_ticket_refused = false;
            }
            failures = if session.opened { 0 } else { failures + 1 };
            backoff = if lasted || retry_now { MIN_BACKOFF } else { (backoff * 2).min(MAX_BACKOFF) };
            let wait = session.bye_retry.unwrap_or_else(|| {
                if lasted { random_between(RECONNECT_MIN, RECONNECT_MAX) } else { random_between(backoff / 2, backoff) }
            });
            while kicks.try_recv().is_ok() {}
            let retry_at = self.server_now() + wait.as_millis() as i64;
            self.state.send_modify(|current| {
                current.connection = if current.loaded || session.opened {
                    YmixConnection::Reconnecting
                } else {
                    waiting(current, failures)
                };
                current.retry_at = Some(retry_at);
            });
            // A timeout or a kick both end the wait; neither is a failure.
            let _ = tokio::time::timeout(wait, kicks.recv()).await;
        }
    }

    /// `GET /v1/ymix/time` to every leaf at once, once there is one: the first to answer takes the
    /// socket, its answer a clock sample, and the rest are cancelled. `None` when none answered.
    async fn race_leaves(&self) -> Option<LeafAnswer> {
        let origins = self.leaves.clone().wait_for(|origins| !origins.is_empty()).await.ok()?.clone();
        let mut racers: FuturesUnordered<_> = origins
            .into_iter()
            .map(|origin| async move {
                let sent_at = self.local_now();
                let answer = self.api.time(Some(&origin)).await;
                (origin, sent_at, answer)
            })
            .collect();
        let mut winner = None;
        while let Some((origin, sent_at, answer)) = racers.next().await {
            match answer {
                Ok(server_at) => {
                    winner = Some(LeafAnswer { origin, sent_at, server_at });
                    break;
                }
                Err(error) => {
                    let mut props = Map::new();
                    props.insert("origin".to_owned(), Value::String(origin));
                    self.log.fork_with("leaf", props).warn("ymix: a leaf's time call failed", Some(&error));
                }
            }
        }
        drop(racers);
        let winner = winner?;
        self.take_clock_sample(winner.sent_at, winner.server_at);
        Some(winner)
    }

    /// The upgrade's `Authorization` for `token`'s session: a live ticket (fetched again when it is
    /// within a minute of its `expires_at`); `None` when the ticket call answered 404. Leaves take no
    /// session token, so none is ever sent in its place. A refused ticket call (`unauthorized`) ends
    /// the session like any other call.
    async fn live_authorization(&self, token: &str) -> YmixResult<Option<String>> {
        let held = lock(&self.ticket).clone().filter(|(ticket, issued_for)| {
            issued_for == token && ticket.expires_at - self.server_now() > TICKET_MARGIN_MS
        });
        let fresh = match held {
            Some((ticket, _)) => Some(ticket),
            None => {
                let fetched = self.authed(async |token| self.api.live_ticket(&token).await).await?;
                *lock(&self.ticket) = fetched.clone().map(|ticket| (ticket, token.to_owned()));
                fetched
            }
        };
        Ok(fresh.map(|ticket| format!("{TICKET_SCHEME}{}", ticket.ticket)))
    }

    /// One web socket: open, join, read until it closes, fails or falls silent.
    async fn run_session(&self, session: &mut Session, origin: &str, authorization: Option<&str>) -> YmixResult<()> {
        let mut rooms = self.room.subscribe();
        let mut viewers = self.viewers.subscribe();
        let mut listening = self.listening.subscribe();
        let mut watching = self.watch_wanted.subscribe();
        let mut watchdog = tokio::time::interval_at(Instant::now() + WATCHDOG_TICK, WATCHDOG_TICK);
        let connect = self.api.live(origin, authorization);
        tokio::pin!(connect);
        let mut socket = loop {
            tokio::select! {
                socket = &mut connect => break socket?,
                _ = watchdog.tick() => if self.silent(session) {
                    return Ok(());
                },
            }
        };
        session.last_heard = self.local_now();
        session.opened = true;
        session.opened_at = session.last_heard;
        viewers.borrow_and_update();
        listening.borrow_and_update();
        watching.borrow_and_update();
        let room_id = rooms.borrow_and_update().clone();
        if let Some(room_id) = room_id {
            let mut confined = lock(&self.confined);
            let since = self.resume_from(&room_id, &confined);
            self.send_join(&mut confined, session, room_id, since);
        }
        let mut clock = ClockPhase::Batch { sent: 0, at: Instant::now() };
        loop {
            for message in std::mem::take(&mut session.outbox) {
                send(&mut socket, message).await?;
                session.last_sent = self.local_now();
            }
            if std::mem::take(&mut session.closing) {
                let close = CloseFrame { code: CloseCode::Normal, reason: "".into() };
                if let Err(error) = socket.close(Some(close)).await {
                    self.log.warn("ymix: closing the live channel after bye failed", Some(&error));
                }
            }
            tokio::select! {
                frame = socket.next() => {
                    let message = match frame {
                        None => return Ok(()),
                        Some(Err(_)) if session.bye_retry.is_some() => return Ok(()),
                        Some(Err(source)) => return Err(YmixError::Socket { status: None, source }),
                        Some(Ok(message)) => message,
                    };
                    session.last_heard = self.local_now();
                    if let Message::Text(text) = message {
                        self.on_message(text.as_str(), session);
                    }
                }
                changed = rooms.changed() => {
                    let room_id = if changed.is_ok() { rooms.borrow_and_update().clone() } else { None };
                    if let Some(room_id) = room_id
                        && session.joined.as_ref() != Some(&room_id)
                    {
                        let mut confined = lock(&self.confined);
                        self.send_join(&mut confined, session, room_id, None);
                    }
                }
                changed = viewers.changed() => {
                    if changed.is_ok() {
                        viewers.borrow_and_update();
                        self.send_wanted_view(session);
                    }
                }
                changed = listening.changed() => {
                    if changed.is_ok() {
                        listening.borrow_and_update();
                        self.send_wanted_view(session);
                    }
                }
                changed = watching.changed() => {
                    if changed.is_ok() {
                        let ids = watching.borrow_and_update().clone();
                        if session.joined.as_deref().is_some_and(|joined| !YmixStation::is_station_id(joined)) {
                            session.outbox.push(watch_message(&ids));
                        }
                    }
                }
                () = clock.next_ping() => clock = self.clock_step(clock, session),
                _ = watchdog.tick() => {
                    if let Some(batch) = self.clock_gapped(clock) {
                        clock = batch;
                    } else if self.local_now() - session.last_sent > KEEPALIVE_MS {
                        session.outbox.push(self.ping());
                    }
                    if self.silent(session) {
                        return Ok(());
                    }
                },
            }
        }
    }

    fn ping(&self) -> Value {
        json!({ "t": "ping", "c": self.local_now() })
    }

    fn clock_step(&self, phase: ClockPhase, session: &mut Session) -> ClockPhase {
        let ClockPhase::Batch { sent, .. } = phase else { return phase };
        session.outbox.push(self.ping());
        if sent + 1 < CLOCK_SAMPLES {
            ClockPhase::Batch { sent: sent + 1, at: Instant::now() + CLOCK_SAMPLE_GAP }
        } else {
            ClockPhase::Rest { local_start: self.local_now(), wall_start: wall_now() }
        }
    }

    /// A new batch when the monotonic clock fell behind the wall clock since the last one (the device
    /// slept); the held samples go.
    fn clock_gapped(&self, phase: ClockPhase) -> Option<ClockPhase> {
        let ClockPhase::Rest { local_start, wall_start } = phase else { return None };
        let gap = (wall_now() - wall_start) - (self.local_now() - local_start);
        if gap.abs() <= CLOCK_GAP_MS {
            return None;
        }
        self.log.info(&format!("ymix: the local clock lost {gap}ms against the wall clock, measuring again"));
        lock(&self.clock_samples).clear();
        Some(ClockPhase::Batch { sent: 0, at: Instant::now() })
    }

    fn silent(&self, session: &Session) -> bool {
        if self.local_now() - session.last_heard <= SILENCE_MS {
            return false;
        }
        self.log.warn(&format!("ymix: live channel silent for {} s", SILENCE_MS / 1000), None);
        true
    }

    /// What the viewers want of `room_id`, with [`Self::listening`]: a station has no chart, a room no playlist.
    fn wanted_view(&self, room_id: &str) -> View {
        let station = YmixStation::is_station_id(room_id);
        let listen = self.listening();
        let viewers = self.viewers.borrow();
        let views = || viewers.values().filter(|view| view.room_id.as_deref().is_none_or(|id| id == room_id));
        View {
            chart: !station && views().any(|view| view.chart),
            chat: views().any(|view| view.chat),
            playlist: station && views().any(|view| view.playlist),
            listen,
        }
    }

    /// The joined room's [`Self::wanted_view`] goes out when it is not the one the socket was told.
    fn send_wanted_view(&self, session: &mut Session) {
        let Some(view) = session.joined.as_deref().map(|joined| self.wanted_view(joined)) else { return };
        let mut confined = lock(&self.confined);
        if view != confined.sent_view {
            self.send_view(&mut confined, session, view, false, false);
        }
    }

    /// The held state's last event when it can resume on `room_id`: every stream the view turns on
    /// must already be linked, or the replay would leave it without a `chart` / `chatTail` to start
    /// from.
    fn resume_from(&self, room_id: &str, confined: &Confined) -> Option<i64> {
        let (resume_room, ev) = lock(&self.resume).clone()?;
        if resume_room != room_id || !self.state.borrow().loaded {
            return None;
        }
        let view = self.wanted_view(room_id);
        if view.chart && (!confined.sent_view.chart || confined.rank_link.awaiting) {
            return None;
        }
        if view.chat && (!confined.sent_view.chat || confined.chat_link.awaiting) {
            return None;
        }
        Some(ev)
    }

    /// Joins `room_id` with the current view. With `since` (a reconnect to the room the held state is
    /// for) the service replays what was missed, or sends a fresh `state` when it no longer has those
    /// events; either applies.
    fn send_join(&self, confined: &mut Confined, session: &mut Session, room_id: String, since: Option<i64>) {
        session.awaiting_state = since.is_none();
        let station = YmixStation::is_station_id(&room_id);
        let view = self.wanted_view(&room_id);
        session.join_view = view;
        confined.sent_view = view;
        if since.is_none() {
            confined.rank_link.reset();
            confined.chat_link.reset();
        } else {
            self.state.send_modify(|current| current.connection = YmixConnection::Live);
        }
        let mut message = json!({ "t": "join", "room": room_id, "view": view_fields(view, station) });
        if station && let Some(install_id) = &confined.install_id {
            message["install"] = json!(install_id);
        }
        if let Some(since) = since {
            message["since"] = json!(since);
            if let Some(playlist) = &self.state.borrow().playlist {
                message["pver"] = json!(playlist.pver);
            }
        }
        session.joined = Some(room_id);
        session.outbox.push(message);
        let ids = self.watch_wanted.borrow().clone();
        if !station && !ids.is_empty() {
            session.outbox.push(watch_message(&ids));
        }
    }

    /// Tells the room what the screen shows; a stream turned on (or relinked) waits for its `chart` /
    /// `chatTail`.
    fn send_view(
        &self,
        confined: &mut Confined,
        session: &mut Session,
        view: View,
        relink_chart: bool,
        relink_chat: bool,
    ) {
        if view.chart != confined.sent_view.chart || relink_chart {
            confined.rank_link.reset();
        }
        if view.chat != confined.sent_view.chat || relink_chat {
            confined.chat_link.reset();
        }
        confined.sent_view = view;
        let station = session.joined.as_deref().is_some_and(YmixStation::is_station_id);
        let mut message = view_fields(view, station);
        message["t"] = json!("view");
        session.outbox.push(message);
    }

    /// A frame of a stream missed one: the view again brings a fresh `chart` / `chatTail`.
    fn relink(&self, confined: &mut Confined, session: &mut Session, stream: Stream, ev: i64, previous: i64) {
        self.log.warn(
            &format!(
                "ymix: {} frame {ev} follows {previous}, a frame is missing; asking for the view again",
                stream.name()
            ),
            None,
        );
        let view = confined.sent_view;
        self.send_view(confined, session, view, stream == Stream::Rank, stream == Stream::Chat);
    }

    fn note_event(&self, session: &Session, ev: Option<i64>) {
        let (Some(room_id), Some(ev)) = (&session.joined, ev) else { return };
        let mut resume = lock(&self.resume);
        if resume.as_ref().is_none_or(|(held_room, held_ev)| held_room != room_id || ev > *held_ev) {
            *resume = Some((room_id.clone(), ev));
        }
    }

    fn on_message(&self, text: &str, session: &mut Session) {
        // The chart's frames come up to four a second: read typed, the rest as a tree.
        let handled = match serde_json::from_str::<models::FrameKind>(text) {
            Ok(kind) if kind.is("rank") => serde_json::from_str::<models::RankFrame>(text)
                .map_err(|error| error.to_string())
                .and_then(|frame| self.on_rank(frame, session)),
            Ok(_) => serde_json::from_str::<JsonObject>(text)
                .map_err(|error| error.to_string())
                .and_then(|message| self.handle(&message, session)),
            Err(error) => Err(error.to_string()),
        };
        if let Err(failure) = handled {
            let error = YmixError::technical(
                "R33006",
                format!("ymix live message off contract ({} chars)", text.chars().count()),
                Some(failure.into()),
            );
            self.log.warn("ymix: live message skipped", Some(&error));
        }
    }

    /// Room frames apply only once the joined room's `state` is in.
    fn in_room(&self, session: &Session) -> bool {
        !session.awaiting_state && session.joined == *self.room.borrow()
    }

    /// A frame naming its `room` applies when that is the joined room, whether or not its `state` is in
    /// yet.
    fn for_room(&self, session: &Session, message: &JsonObject) -> Result<bool, String> {
        let room_id = models::string(message, "room")?;
        Ok(session.joined.as_ref() == Some(&room_id) && self.room.borrow().as_ref() == Some(&room_id))
    }

    fn handle(&self, message: &JsonObject, session: &mut Session) -> Result<(), String> {
        let kind = models::string_or_none(message, "t");
        let mut confined = lock(&self.confined);
        let confined = &mut *confined;
        match kind.as_deref() {
            Some("pong") => self.take_clock_sample(models::long(message, "c")?, models::long(message, "s")?),
            Some("state") => self.on_state(message, session, confined)?,
            Some("now") if self.in_room(session) => {
                self.on_now(models::play(message)?, models::long_or_none(message, "ev"), session, confined)
            }
            Some("next") if self.in_room(session) => {
                self.on_next(models::play(message)?, models::long_or_none(message, "ev"), session)
            }
            Some("chart") if self.in_room(session) => self.on_chart(message, session, confined)?,
            Some("watched") if self.in_room(session) => {
                self.on_watched(models::array_or_none(message, "c").ok_or("no c")?)?
            }
            Some("station") if self.in_room(session) => {
                self.on_station(station_models::station(message)?, models::long_or_none(message, "ev"), session)
            }
            Some("playlist") if self.in_room(session) => self.on_playlist(station_models::playlist(message)?),
            Some("listeners") if self.in_room(session) => {
                let count = models::int(message, "n")?;
                self.state.send_modify(|current| current.listeners = count);
            }
            Some("me") if !session.awaiting_state => {
                let me = models::me(message)?;
                self.take_me(me.clone());
                self.state.send_if_modified(|current| newer(&mut current.me, me));
            }
            Some("me.votes.init") if self.for_room(session, message)? => {
                let mut songs = models::song_tickets(message)?;
                let mut seen = HashSet::new();
                songs.retain(|song| song.tickets > 0 && seen.insert(song.video_id.clone()));
                songs.truncate(YmixMyVotes::MAX);
                self.state.send_if_modified(|current| {
                    let changed = current.my_votes.songs != songs;
                    current.my_votes = YmixMyVotes { songs };
                    changed
                });
            }
            Some("me.votes.append") if self.for_room(session, message)? => {
                let songs = models::song_tickets(message)?;
                self.state.send_if_modified(|current| {
                    let mut changed = false;
                    for song in &songs {
                        changed |= current.my_votes.with(&song.video_id, song.tickets);
                    }
                    changed
                });
            }
            Some("me.votes.drop") if self.for_room(session, message)? => {
                let video_ids = models::array_or_none(message, "v")
                    .ok_or("no v")?
                    .iter()
                    .map(|id| id.as_str().map(str::to_owned).ok_or_else(|| "video id not a string".to_owned()))
                    .collect::<Result<Vec<_>, _>>()?;
                self.state.send_if_modified(|current| current.my_votes.without(&video_ids));
            }
            Some("chatTail") if self.in_room(session) => {
                let chat = self.chat_list(&confined.blocked, message, "chat")?;
                confined.chat_link.baseline(models::long_or_none(message, "ev"));
                self.state.send_modify(|current| current.chat = chat);
            }
            Some("chat") if self.in_room(session) => {
                let ev = models::long(message, "ev")?;
                if self.linked(confined, session, Stream::Chat, ev, models::long(message, "p")?) {
                    self.add_chat(&confined.blocked, models::chat_message(message)?);
                    confined.chat_link.applied(ev);
                }
            }
            Some("chatHide") if self.in_room(session) => {
                let ev = models::long(message, "ev")?;
                if self.linked(confined, session, Stream::Chat, ev, models::long(message, "p")?) {
                    let id = models::long(message, "id")?;
                    self.state.send_modify(|current| Arc::make_mut(&mut current.chat).retain(|chat| chat.id != id));
                    confined.chat_link.applied(ev);
                }
            }
            Some("bye") => {
                session.bye_retry = Some(
                    models::long_or_none(message, "retryMs")
                        .map_or(MIN_BACKOFF, |ms| Duration::from_millis(ms.max(0) as u64)),
                );
                session.closing = true;
            }
            Some("error") => {
                let reason = models::string(message, "error")?;
                self.log.warn(&format!("ymix: live channel refused a message: {reason}"), None);
                if reason == "unknown_room" {
                    self.state.send_modify(|current| {
                        current.error = Some(reason);
                        current.loaded = true;
                    });
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// True when the frame `ev` following `previous` is the next frame of `stream`; a missed frame relinks it.
    fn linked(&self, confined: &mut Confined, session: &mut Session, stream: Stream, ev: i64, previous: i64) -> bool {
        self.note_event(session, Some(ev));
        let link = match stream {
            Stream::Rank => &mut confined.rank_link,
            Stream::Chat => &mut confined.chat_link,
        };
        match link.take(ev, previous) {
            Take::Apply => true,
            Take::Skip => false,
            Take::Gap => {
                self.relink(confined, session, stream, ev, previous);
                false
            }
        }
    }

    fn on_state(&self, message: &JsonObject, session: &mut Session, confined: &mut Confined) -> Result<(), String> {
        let room_id = models::string(message, "room")?;
        if self.room.borrow().as_deref() != Some(room_id.as_str()) || session.joined.as_ref() != Some(&room_id) {
            return Ok(());
        }
        if !self.clock_sampled.load(Ordering::Relaxed) {
            self.offset_ms.store(models::long(message, "serverNow")? - self.local_now(), Ordering::Relaxed);
        }
        let ev = models::long_or_none(message, "ev");
        let chat = match models::array_or_none(message, "chat") {
            Some(_) => Some(self.chat_list(&confined.blocked, message, "chat")?),
            None => None,
        };
        let me = models::object_or_none(message, "me").map(models::me).transpose()?;
        if let Some(me) = &me {
            self.take_me(me.clone());
        }
        let rules = models::object_or_none(message, "rules").map(models::rules).transpose()?;
        let station = models::object_or_none(message, "station")
            .map(station_models::station)
            .transpose()?
            .filter(|station| station.id == room_id);
        let playlist =
            models::object_or_none(message, "playlist").map(station_models::playlist).transpose()?.map(Arc::new);
        let listeners = models::int_or_none(message, "listeners");
        let now = models::object_or_none(message, "now").map(models::play).transpose()?;
        let next = models::object_or_none(message, "next").map(models::play).transpose()?;
        let entries = models::array_or_none(message, "c");
        confined.chart.clear();
        let changes = match entries {
            Some(entries) => {
                if let Some(size) = models::int_or_none(message, "n") {
                    confined.chart_size = size.max(0) as usize;
                }
                let changes = self.apply_chart(confined, entries.iter().map(models::chart_entry))?;
                confined.rank_link.baseline(ev);
                changes
            }
            None => {
                confined.rank_link.reset();
                ChartChanges::default()
            }
        };
        if chat.is_some() {
            confined.chat_link.baseline(ev);
        } else {
            confined.chat_link.reset();
        }
        let top = chart_top(confined);
        self.state.send_modify(|current| {
            current.room_id = Some(room_id.clone());
            current.connection = YmixConnection::Live;
            current.loaded = true;
            current.error = None;
            if let Some(listeners) = listeners {
                current.listeners = listeners;
            }
            current.now = now;
            current.next = next;
            current.top = top;
            merge_watched(&mut current.watched, changes.watched);
            current.my_votes.without(&changes.ended);
            current.chat = chat.clone().unwrap_or_default();
            current.me = match (me, current.me.take()) {
                (Some(me), Some(held)) if held.ver > me.ver => Some(held),
                (me, _) => me,
            };
            if let Some(rules) = rules {
                current.rules = rules;
            }
            match station {
                Some(station) => {
                    newer_station(&mut current.station, station);
                }
                None => current.station = None,
            }
            current.playlist = playlist.clone();
        });
        session.awaiting_state = false;
        *lock(&self.resume) = ev.map(|ev| (room_id, ev));
        // A view the join asked for but the state left out: ask again rather than stay without it.
        let missing_chart = session.join_view.chart && confined.sent_view.chart && entries.is_none();
        let missing_chat = session.join_view.chat && confined.sent_view.chat && chat.is_none();
        let missing_playlist = session.joined.as_deref().is_some_and(YmixStation::is_station_id)
            && session.join_view.takes_playlist()
            && confined.sent_view.takes_playlist()
            && playlist.is_none();
        if missing_chart || missing_chat || missing_playlist {
            self.log.warn("ymix: state without the viewed chart / chat / playlist; asking for the view again", None);
            let view = confined.sent_view;
            self.send_view(confined, session, view, missing_chart, missing_chat);
        }
        Ok(())
    }

    fn on_now(&self, play: YmixPlay, ev: Option<i64>, session: &mut Session, confined: &mut Confined) {
        self.note_event(session, ev);
        if self.state.borrow().now.as_ref().is_some_and(|held| play.seq <= held.seq) {
            return;
        }
        let top = confined.chart.remove(&play.video_id).is_some().then(|| chart_top(confined));
        self.state.send_modify(|current| {
            current.next = current.next.take().filter(|next| next.seq > play.seq);
            if let Some(top) = top {
                current.top = top;
            }
            current.my_votes.without(std::slice::from_ref(&play.video_id));
            current.now = Some(play);
        });
    }

    /// A `station` frame: an event of the room's stream, kept when its ver is above the held one.
    fn on_station(&self, station: YmixStation, ev: Option<i64>, session: &Session) {
        self.note_event(session, ev);
        if session.joined.as_deref() != Some(station.id.as_str()) {
            return;
        }
        self.state.send_if_modified(|current| newer_station(&mut current.station, station));
    }

    /// A locked-in `next` whose video `incoming` no longer holds was withdrawn; no frame of its own says so.
    fn on_playlist(&self, incoming: YmixPlaylist) {
        self.state.send_if_modified(|current| {
            let withdrawn = current
                .next
                .as_ref()
                .is_some_and(|next| !incoming.items.iter().any(|track| track.video_id == next.video_id));
            if withdrawn {
                current.next = None;
            }
            if current.playlist.as_deref() == Some(&incoming) {
                return withdrawn;
            }
            current.playlist = Some(Arc::new(incoming));
            true
        });
    }

    fn on_next(&self, play: YmixPlay, ev: Option<i64>, session: &Session) {
        self.note_event(session, ev);
        {
            let current = self.state.borrow();
            if current.now.as_ref().is_some_and(|now| play.seq <= now.seq)
                || current.next.as_ref().is_some_and(|next| play.seq < next.seq)
            {
                return;
            }
        }
        // Lock-in ends the song's round: its votes are no one's any more.
        self.state.send_modify(|current| {
            current.my_votes.without(std::slice::from_ref(&play.video_id));
            current.next = Some(play);
        });
    }

    fn on_chart(&self, message: &JsonObject, session: &Session, confined: &mut Confined) -> Result<(), String> {
        let ev = models::long_or_none(message, "ev");
        self.note_event(session, ev);
        confined.chart_size = models::int(message, "n")?.max(0) as usize;
        confined.chart.clear();
        let entries = models::array_or_none(message, "c").ok_or("no c")?;
        let changes = self.apply_chart(confined, entries.iter().map(models::chart_entry))?;
        confined.rank_link.baseline(ev);
        self.publish_chart(confined, changes);
        Ok(())
    }

    fn on_rank(&self, frame: models::RankFrame, session: &mut Session) -> Result<(), String> {
        if !self.in_room(session) {
            return Ok(());
        }
        let mut confined = lock(&self.confined);
        let confined = &mut *confined;
        let ev = frame.ev()?;
        if !self.linked(confined, session, Stream::Rank, ev, frame.p()?) {
            return Ok(());
        }
        let changes = self.apply_chart(confined, frame.c.into_iter().map(Ok))?;
        confined.rank_link.applied(ev);
        self.publish_chart(confined, changes);
        Ok(())
    }

    fn publish_chart(&self, confined: &Confined, changes: ChartChanges) {
        let top = chart_top(confined);
        self.state.send_modify(|current| {
            current.top = top;
            merge_watched(&mut current.watched, changes.watched);
            current.my_votes.without(&changes.ended);
        });
    }

    /// `watched` entries `[videoId, score, at, ver, cooldownUntil, known]`, newer than the held ones,
    /// for songs still watched.
    fn on_watched(&self, entries: &[Value]) -> Result<(), String> {
        let mut changes = HashMap::new();
        {
            let ids = self.watch_wanted.borrow();
            for element in entries {
                let entry = element.as_array().ok_or("watched entry not an array")?;
                let video_id = models::element_string(entry, 0)?;
                if !ids.contains(&video_id) {
                    continue;
                }
                let watched = YmixWatched {
                    score: models::element_int(entry, 1)?,
                    ver: models::element_long(entry, 3)?,
                    cooldown_until: models::element_long_or_none(entry, 4).filter(|until| *until > 0),
                    known: models::element_long_or_none(entry, 5) != Some(0),
                };
                changes.insert(video_id, watched);
            }
        }
        if !changes.is_empty() {
            self.state.send_modify(|current| merge_watched(&mut current.watched, Some(changes)));
        }
        Ok(())
    }

    /// Applies `chart` / `rank` entries in order: `[videoId, score, at, ver, title, channel,
    /// durationMs]` for a song entering the chart, `[videoId, score, at, ver]` for one held. An entry
    /// whose ver isn't above the held one, or a short one for a song not held, is skipped; score 0
    /// drops the song. Trims to n + 1.
    fn apply_chart<'a>(
        &self,
        confined: &mut Confined,
        entries: impl IntoIterator<Item = Result<models::ChartEntry<'a>, String>>,
    ) -> Result<ChartChanges, String> {
        let watching = self.watch_wanted.borrow();
        let mut changes = ChartChanges::default();
        for entry in entries {
            let entry = entry?;
            let (video_id, score, at, ver) = (entry.video_id.as_ref(), entry.score, entry.at, entry.ver);
            let held_ver = confined.chart.get(video_id).map(|held| held.ver);
            if held_ver.is_some_and(|held| ver <= held) {
                continue;
            }
            // Score 0 is a round's end (played, removed, blocklisted), and a cooldown keeps a new round's vote behind it.
            if score == 0 && !changes.ended.iter().any(|ended| ended == video_id) {
                changes.ended.push(video_id.to_owned());
            }
            if held_ver.is_none() && !entry.whole() {
                continue;
            }
            if score == 0 {
                confined.chart.remove(video_id);
            } else if entry.whole() {
                let candidate = entry.candidate()?;
                confined.chart.put(candidate.video_id.clone(), Arc::new(candidate));
            } else {
                confined.chart.update(video_id, |held| {
                    let held = Arc::make_mut(held);
                    (held.score, held.at, held.ver) = (score, at, ver);
                });
            }
            if watching.iter().any(|watched| watched == video_id) {
                changes
                    .watched
                    .get_or_insert_default()
                    .insert(video_id.to_owned(), YmixWatched { score, ver, cooldown_until: None, known: true });
            }
        }
        drop(watching);
        confined.chart.trim(confined.chart_size + 1);
        Ok(changes)
    }

    /// The protocol's fallback without a socket: the best of a few `GET /v1/ymix/time` samples.
    async fn sample_clock_over_rest(&self) {
        for _ in 0..CLOCK_SAMPLES {
            let sent_at = self.local_now();
            match self.api.time(None).await {
                Ok(server_at) => self.take_clock_sample(sent_at, server_at),
                Err(error) => {
                    self.log.warn("ymix: clock sample failed", Some(&error));
                    return;
                }
            }
        }
    }

    /// One offset sample (sent at `sent_at` local, the server's `server_at` in the answer) joins the
    /// kept ones. Each sample is as good as its error bound: half its round trip, plus how far the
    /// clocks may have drifted apart since it was taken. The best [`CLOCK_SAMPLES_KEPT`] under
    /// [`CLOCK_SAMPLE_MAX_AGE_MS`] are kept, and the offset is the best one's: a worse sample never
    /// replaces a better one until that one has aged.
    fn take_clock_sample(&self, sent_at: i64, server_at: i64) {
        let now = self.local_now();
        let rtt = now - sent_at;
        if rtt < 0 {
            return;
        }
        let mut samples = lock(&self.clock_samples);
        samples.push(ClockSample { offset_ms: server_at - (sent_at + rtt / 2), rtt_ms: rtt, taken_at: now });
        samples.retain(|sample| now - sample.taken_at <= CLOCK_SAMPLE_MAX_AGE_MS);
        samples.sort_by(|left, right| left.error_bound_ms(now).total_cmp(&right.error_bound_ms(now)));
        samples.truncate(CLOCK_SAMPLES_KEPT);
        if let Some(best) = samples.first() {
            self.offset_ms.store(best.offset_ms, Ordering::Relaxed);
            self.clock_sampled.store(true, Ordering::Relaxed);
        }
    }

    fn add_chat(&self, blocked: &HashSet<i64>, message: YmixChatMessage) {
        if message.user_id.is_some_and(|user_id| blocked.contains(&user_id)) {
            return;
        }
        self.state.send_if_modified(|current| {
            if current.chat.iter().any(|chat| chat.id == message.id) {
                return false;
            }
            let chat = Arc::make_mut(&mut current.chat);
            chat.push(Arc::new(message));
            let excess = chat.len().saturating_sub(MAX_CHAT);
            chat.drain(..excess);
            true
        });
    }

    fn chat_list(
        &self,
        blocked: &HashSet<i64>,
        message: &JsonObject,
        key: &str,
    ) -> Result<Arc<Vec<Arc<YmixChatMessage>>>, String> {
        let mut chat = models::objects(message, key)
            .map(models::chat_message)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|chat| chat.user_id.is_none_or(|user_id| !blocked.contains(&user_id)))
            .map(Arc::new)
            .collect::<Vec<_>>();
        chat.drain(..chat.len().saturating_sub(MAX_CHAT));
        Ok(Arc::new(chat))
    }
}

/// What applied `chart` / `rank` entries say beyond the chart: the watched songs' numbers (`None` when
/// none), the songs whose round ended.
#[derive(Default)]
struct ChartChanges {
    watched: Option<HashMap<String, YmixWatched>>,
    ended: Vec<String>,
}

fn chart_top(confined: &Confined) -> Arc<[Arc<YmixCandidate>]> {
    let values = confined.chart.values();
    values[..confined.chart_size.min(values.len())].iter().cloned().collect()
}

/// Keeps `incoming` over `held` when it is newer; true when it was.
fn newer(held: &mut Option<YmixMe>, incoming: YmixMe) -> bool {
    if held.as_ref().is_some_and(|held| incoming.ver <= held.ver) {
        return false;
    }
    *held = Some(incoming);
    true
}

/// Keeps `incoming` over `held` unless `held` is the same station at a ver as high; true when it was kept.
fn newer_station(held: &mut Option<YmixStation>, incoming: YmixStation) -> bool {
    if held.as_ref().is_some_and(|held| held.id == incoming.id && incoming.ver <= held.ver) {
        return false;
    }
    *held = Some(incoming);
    true
}

/// A station's view is `playlist` and `chat`, a room's `chart` and `chat`; both say whether the socket `listen`s.
fn view_fields(view: View, station: bool) -> Value {
    if station {
        json!({ "playlist": view.playlist, "chat": view.chat, "listen": view.listen })
    } else {
        json!({ "chart": view.chart, "chat": view.chat, "listen": view.listen })
    }
}

/// `changes` over the held songs, each only when newer than the one held.
fn merge_watched(held: &mut HashMap<String, YmixWatched>, changes: Option<HashMap<String, YmixWatched>>) {
    for (video_id, change) in changes.into_iter().flatten() {
        if held.get(&video_id).is_none_or(|held| change.ver > held.ver) {
            held.insert(video_id, change);
        }
    }
}

fn watch_message(ids: &[String]) -> Value {
    json!({ "t": "watch", "ids": ids })
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|message| (*message).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic without a message".to_owned())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Take {
    Apply,
    Skip,
    Gap,
}

/// How the frames of one viewed stream (`rank`, or `chat` with `chatHide`) chain up through their `p`.
struct StreamLink {
    /// Nothing to start from (no `state`, `chart` or `chatTail` since the stream was turned on or
    /// missed a frame).
    awaiting: bool,
    /// The last event the held copy covers; `None` when unknown.
    last: Option<i64>,
    /// `last` is the stream's own previous frame, not a snapshot's.
    exact: bool,
}

impl Default for StreamLink {
    fn default() -> Self {
        Self { awaiting: true, last: None, exact: false }
    }
}

impl StreamLink {
    fn reset(&mut self) {
        self.awaiting = true;
    }

    /// A snapshot covering events up to `ev`: a frame after it may link to any event it covers.
    fn baseline(&mut self, ev: Option<i64>) {
        self.awaiting = false;
        self.last = ev;
        self.exact = false;
    }

    fn take(&mut self, ev: i64, previous: i64) -> Take {
        if self.awaiting {
            return Take::Skip;
        }
        let take = match self.last {
            Some(covered) if ev <= covered => Take::Skip,
            covered if self.exact => {
                if Some(previous) == covered {
                    Take::Apply
                } else {
                    Take::Gap
                }
            }
            None => Take::Apply,
            Some(covered) if previous <= covered => Take::Apply,
            Some(_) => Take::Gap,
        };
        if take == Take::Gap {
            self.awaiting = true;
        }
        take
    }

    fn applied(&mut self, ev: i64) {
        self.last = Some(ev);
        self.exact = true;
    }
}

async fn send(socket: &mut LiveSocket, message: Value) -> YmixResult<()> {
    socket.send(Message::text(message.to_string())).await.map_err(|source| YmixError::Socket { status: None, source })
}
