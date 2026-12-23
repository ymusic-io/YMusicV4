use std::collections::VecDeque;
use std::sync::Mutex;

use tokio::sync::Notify;

use crate::error::PipeError;

/// A queue of messages for one writer (a kotlinx `Channel`): what was offered before a close is still received, and
/// a close with a failure fails the receive after it.
pub(crate) struct Outbox<T> {
    state: Mutex<State<T>>,
    ready: Notify,
    capacity: Option<usize>,
}

struct State<T> {
    queue: VecDeque<T>,
    closed: bool,
    failure: Option<PipeError>,
}

impl<T> Outbox<T> {
    pub fn new(capacity: Option<usize>) -> Self {
        Self {
            state: Mutex::new(State { queue: VecDeque::new(), closed: false, failure: None }),
            ready: Notify::new(),
            capacity,
        }
    }

    /// False when it is closed or full.
    pub fn try_send(&self, item: T) -> Result<(), TrySendError> {
        let mut state = self.state.lock().unwrap();
        if state.closed {
            return Err(TrySendError::Closed);
        }
        if self.capacity.is_some_and(|capacity| state.queue.len() >= capacity) {
            return Err(TrySendError::Full);
        }
        state.queue.push_back(item);
        drop(state);
        self.ready.notify_one();
        Ok(())
    }

    pub fn close(&self) {
        self.close_with(None);
    }

    pub fn close_with(&self, failure: Option<PipeError>) {
        let mut state = self.state.lock().unwrap();
        if state.closed {
            return;
        }
        state.closed = true;
        state.failure = failure;
        drop(state);
        self.ready.notify_one();
    }

    /// The next item; `Ok(None)` once it is closed and drained, the failure it was closed with otherwise.
    pub async fn receive(&self) -> Result<Option<T>, PipeError> {
        loop {
            let notified = self.ready.notified();
            if let Some(next) = self.try_receive() {
                return next;
            }
            notified.await;
        }
    }

    /// `None` while it is open and empty.
    pub fn try_receive(&self) -> Option<Result<Option<T>, PipeError>> {
        let mut state = self.state.lock().unwrap();
        if let Some(item) = state.queue.pop_front() {
            return Some(Ok(Some(item)));
        }
        if !state.closed {
            return None;
        }
        Some(match state.failure.take() {
            Some(failure) => Err(failure),
            None => Ok(None),
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TrySendError {
    Full,
    Closed,
}
