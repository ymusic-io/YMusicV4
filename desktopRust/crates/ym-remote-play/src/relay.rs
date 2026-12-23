use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::future::BoxFuture;
use futures::{FutureExt, SinkExt, StreamExt};
use serde_json::Value;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use ym_common::log::Logger;

use crate::byte_pipe::{BytePipe, MAX_FRAME_BYTES};
use crate::error::{PipeError, PipeResult};
use crate::identity::monotonic_ms;
use crate::json;
use crate::outbox::{Outbox, TrySendError};
use crate::secure_channel::TYPE_HELLO;

/// A relay pair's web socket, as the service's upgrade answered it.
pub type RelayStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

const BURST_FRAMES: f64 = 60.0;
const FRAMES_PER_SECOND: f64 = 12.0;
/// Room for the largest frame and half again.
const BURST_BYTES: f64 = 384.0 * 1024.0;
pub(crate) const BYTES_PER_SECOND: f64 = 56.0 * 1024.0;

/// What one side of a pair may send now. The relay closes a side (4429) that sends more than 200 frames or 1 MiB in
/// any 10 s it counts, over however many sockets: [`Self::take`] makes a frame wait for its turn instead, so a burst
/// is slowed, never cut off. One budget lives as long as its pair, through every socket this side opens for it.
///
/// Two buckets that refill with time: 60 frames at once and 12 a second after, 384 KiB at once and 56 KiB a second
/// after, so no 10 s sees more than 180 frames or 944 KiB.
pub(crate) struct RelayBudget {
    turn: tokio::sync::Mutex<Buckets>,
}

struct Buckets {
    frames: f64,
    bytes: f64,
    filled_at: i64,
}

impl RelayBudget {
    pub fn new() -> Self {
        Self {
            turn: tokio::sync::Mutex::new(Buckets {
                frames: BURST_FRAMES,
                bytes: BURST_BYTES,
                filled_at: monotonic_ms(),
            }),
        }
    }

    /// Returns once a frame of `size` bytes may go; frames go in the order they asked.
    pub async fn take(&self, size: usize) {
        let size = size as f64;
        let mut buckets = self.turn.lock().await;
        loop {
            let now = monotonic_ms();
            let elapsed_ms = (now - buckets.filled_at).max(0) as f64;
            buckets.filled_at = now;
            buckets.frames = BURST_FRAMES.min(buckets.frames + elapsed_ms * FRAMES_PER_SECOND / 1000.0);
            buckets.bytes = BURST_BYTES.min(buckets.bytes + elapsed_ms * BYTES_PER_SECOND / 1000.0);
            if buckets.frames >= 1.0 && buckets.bytes >= size {
                break;
            }
            let wait_ms = ((1.0 - buckets.frames) * 1000.0 / FRAMES_PER_SECOND)
                .max((size - buckets.bytes) * 1000.0 / BYTES_PER_SECOND);
            tokio::time::sleep(Duration::from_millis((wait_ms.ceil() as u64).max(1))).await;
        }
        buckets.frames -= 1.0;
        buckets.bytes -= size;
    }
}

const NORMAL_CLOSURE: u16 = 1000;
const STAY_INBOX_FRAMES: usize = 256;
const FINAL_CLOSE_CODES: [u16; 7] = [4401, 4404, 4408, 4409, 4429, 1001, 1009];
const CLOSE_SEND_TIMEOUT: Duration = Duration::from_secs(1);

enum Outgoing {
    Frame(Vec<u8>),
    Close,
}

/// One side's web socket to the relay of a pair. The relay forwards binary messages verbatim and tells presence in
/// text frames (`{"t":"peer","on":true|false}`); this turns that into [`Self::next_stay`]: one [`BytePipe`] per stay
/// of the peer, so a handshake and a session run over each exactly as over a TCP connection.
///
/// A stay begins at `peer on`, and also at a hello frame that arrives when no stay is open or the open one has
/// already had its hello: the peer started over (it rejoined, and the relay said nothing or said it late). It ends
/// at `peer off`, at the next stay's beginning, and when the socket goes.
pub(crate) struct RelaySocket {
    stays: Arc<Outbox<Arc<Stay>>>,
    outgoing: mpsc::UnboundedSender<Outgoing>,
    task: tokio::task::JoinHandle<()>,
}

impl RelaySocket {
    /// Opens the socket `connect` makes, on the current runtime.
    pub fn new(connect: BoxFuture<'static, PipeResult<RelayStream>>, log: Logger, budget: Arc<RelayBudget>) -> Self {
        let stays = Arc::new(Outbox::new(None));
        let (outgoing, receiver) = mpsc::unbounded_channel();
        let reader = Reader { stays: stays.clone(), current: None, log, budget, outgoing: outgoing.clone() };
        let task = tokio::spawn(reader.run(connect, receiver));
        Self { stays, outgoing, task }
    }

    /// The peer's next stay; `None` once the socket closed. Fails with what ended the socket otherwise.
    pub async fn next_stay(&self) -> PipeResult<Option<Arc<Stay>>> {
        self.stays.receive().await
    }

    pub fn close(&self) {
        if self.outgoing.send(Outgoing::Close).is_err() {
            self.task.abort();
        }
    }
}

impl Drop for RelaySocket {
    fn drop(&mut self) {
        self.close();
    }
}

/// Only the socket's task touches it.
struct Reader {
    stays: Arc<Outbox<Arc<Stay>>>,
    current: Option<Arc<Stay>>,
    log: Logger,
    budget: Arc<RelayBudget>,
    outgoing: mpsc::UnboundedSender<Outgoing>,
}

impl Reader {
    async fn run(
        mut self,
        connect: BoxFuture<'static, PipeResult<RelayStream>>,
        mut receiver: mpsc::UnboundedReceiver<Outgoing>,
    ) {
        let connected = tokio::select! {
            connected = connect => connected,
            closing = receiver.recv() => match closing {
                Some(Outgoing::Close) | None => return self.end(None),
                Some(Outgoing::Frame(_)) => Err(PipeError::closed("the relay socket is closed")),
            },
        };
        let socket = match connected {
            Ok(socket) => socket,
            Err(failure) => return self.end(Some(failure)),
        };
        let failure = self.pump(socket, &mut receiver).await;
        self.end(failure);
    }

    async fn pump(
        &mut self,
        mut socket: RelayStream,
        receiver: &mut mpsc::UnboundedReceiver<Outgoing>,
    ) -> Option<PipeError> {
        loop {
            tokio::select! {
                incoming = socket.next() => match incoming {
                    Some(Ok(Message::Text(text))) => self.on_text(&text),
                    Some(Ok(Message::Binary(frame))) => self.on_frame(frame.to_vec()),
                    Some(Ok(Message::Close(frame))) => {
                        let (code, reason) = frame.map(|frame| (u16::from(frame.code), frame.reason.to_string())).unwrap_or((1005, String::new()));
                        if FINAL_CLOSE_CODES.contains(&code) {
                            return Some(PipeError::RelayClosed { code, detail: reason });
                        }
                    }
                    Some(Ok(_)) => {}
                    Some(Err(error)) => return Some(PipeError::Io(io::Error::other(error))),
                    None => return None,
                },
                outgoing = receiver.recv() => match outgoing {
                    Some(Outgoing::Frame(frame)) => {
                        if let Err(error) = socket.send(Message::Binary(frame.into())).await {
                            return Some(PipeError::Io(io::Error::other(error)));
                        }
                    }
                    Some(Outgoing::Close) | None => {
                        let close = CloseFrame { code: CloseCode::from(NORMAL_CLOSURE), reason: "".into() };
                        // closeQuietly: the socket is being thrown away; the relay sees it go either way.
                        let _ = tokio::time::timeout(CLOSE_SEND_TIMEOUT, socket.close(Some(close))).await;
                        return None;
                    }
                },
            }
        }
    }

    fn end(&mut self, failure: Option<PipeError>) {
        if let Some(current) = self.current.take() {
            current.end(failure.as_ref().map(duplicate));
        }
        self.stays.close_with(failure);
    }

    fn on_text(&mut self, text: &str) {
        let message = match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(message)) => message,
            Ok(_) => return,
            Err(error) => {
                self.log.warn("remote play: a relay text frame is not JSON", Some(&error));
                return;
            }
        };
        if json::string(&message, "t").as_deref() != Some("peer") {
            return;
        }
        match json::boolean(&message, "on") {
            Some(true) => {
                if !self.current.as_ref().is_some_and(|stay| stay.open()) {
                    self.begin();
                }
            }
            Some(false) => {
                if let Some(current) = self.current.take() {
                    current.end(None);
                }
            }
            None => {}
        }
    }

    fn on_frame(&mut self, frame: Vec<u8>) {
        let hello = frame.first() == Some(&TYPE_HELLO);
        let restart =
            hello && self.current.as_ref().is_none_or(|stay| stay.hello_seen.load(Ordering::Acquire) || !stay.open());
        if restart {
            if let Some(current) = self.current.take() {
                current.end(None);
            }
            self.begin();
        }
        let Some(stay) = self.current.clone() else { return };
        if hello {
            stay.hello_seen.store(true, Ordering::Release);
        }
        if let Err(TrySendError::Full) = stay.inbox.try_send(frame) {
            stay.end(Some(PipeError::Io(io::Error::other(format!("{STAY_INBOX_FRAMES} relayed frames unread")))));
            self.current = None;
        }
    }

    fn begin(&mut self) {
        let stay = Arc::new(Stay {
            inbox: Outbox::new(Some(STAY_INBOX_FRAMES)),
            hello_seen: AtomicBool::new(false),
            open: AtomicBool::new(true),
            left: AtomicBool::new(false),
            outgoing: self.outgoing.clone(),
            budget: self.budget.clone(),
        });
        self.current = Some(stay.clone());
        // Unbounded: a send fails only once the socket ended, and then this stay is ended too.
        let _ = self.stays.try_send(stay);
    }
}

/// The same failure again, for a second receiver of it.
pub(crate) fn duplicate(failure: &PipeError) -> PipeError {
    match failure {
        PipeError::Io(error) => PipeError::Io(io::Error::new(error.kind(), error.to_string())),
        PipeError::Protocol(message) => PipeError::Protocol(message.clone()),
        PipeError::Version { gap, detail } => PipeError::Version { gap: *gap, detail: detail.clone() },
        PipeError::RelayClosed { code, detail } => PipeError::RelayClosed { code: *code, detail: detail.clone() },
        PipeError::Taken { controller, playing_on } => {
            PipeError::Taken { controller: controller.clone(), playing_on: playing_on.clone() }
        }
    }
}

/// One stay of the peer. [`BytePipe::close`] ends it here only; the socket stays for the peer's next one.
pub(crate) struct Stay {
    inbox: Outbox<Vec<u8>>,
    hello_seen: AtomicBool,
    open: AtomicBool,
    left: AtomicBool,
    outgoing: mpsc::UnboundedSender<Outgoing>,
    budget: Arc<RelayBudget>,
}

impl Stay {
    fn open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }

    /// The peer left or the socket went; false when only this side closed the stay.
    pub fn left(&self) -> bool {
        self.left.load(Ordering::Acquire)
    }

    fn end(&self, failure: Option<PipeError>) {
        self.left.store(true, Ordering::Release);
        self.open.store(false, Ordering::Release);
        self.inbox.close_with(failure);
    }

    async fn write_frame(&self, frame: Vec<u8>) -> PipeResult<()> {
        if frame.len() > MAX_FRAME_BYTES {
            return Err(PipeError::protocol(format!("frame of {} bytes", frame.len())));
        }
        if !self.open() {
            return Err(PipeError::closed("the peer left the relay"));
        }
        self.budget.take(frame.len()).await;
        self.outgoing.send(Outgoing::Frame(frame)).map_err(|_| PipeError::closed("the relay socket is closed"))
    }
}

impl BytePipe for Stay {
    fn read(&self) -> BoxFuture<'_, PipeResult<Option<Vec<u8>>>> {
        self.inbox.receive().boxed()
    }

    fn write(&self, frame: Vec<u8>) -> BoxFuture<'_, PipeResult<()>> {
        self.write_frame(frame).boxed()
    }

    fn close(&self) {
        self.open.store(false, Ordering::Release);
        self.inbox.close();
    }
}
