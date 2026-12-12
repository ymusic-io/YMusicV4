//! Which queue item plays next: loop modes, and shuffle with a played-order history so
//! `previous` walks back through what actually played.

use rand::Rng;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopMode {
    /// Stop at the end of the queue.
    #[default]
    None,
    /// Replay the current item when it ends (a user skip still moves on).
    One,
    /// Wrap around at the ends of the queue.
    All,
}

impl LoopMode {
    /// The JVM app's persisted names.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::One => "One",
            Self::All => "All",
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name {
            "One" => Self::One,
            "All" => Self::All,
            _ => Self::None,
        }
    }

    /// The order a repeat button cycles through.
    pub fn cycled(self) -> Self {
        match self {
            Self::None => Self::All,
            Self::All => Self::One,
            Self::One => Self::None,
        }
    }
}

#[derive(Default)]
pub struct QueueNav {
    pub loop_mode: LoopMode,
    pub shuffle: bool,
    /// [`crate::playback::Playback::set_order_locked`]; `loop_mode` and `shuffle` stay the user's (the JVM
    /// QueueController.orderLocked).
    pub order_locked: bool,
    /// Indices in the order they played; the last is the current item.
    played: Vec<usize>,
    /// Indices queued by Play next, played in order before any shuffle pick; a jump, previous, move
    /// or remove clears it (the JVM QueueController.upNext).
    up_next: Vec<usize>,
}

impl QueueNav {
    pub fn new(loop_mode: LoopMode, shuffle: bool) -> Self {
        Self { loop_mode, shuffle, order_locked: false, played: Vec::new(), up_next: Vec::new() }
    }

    /// The loop mode next and previous follow: `loop_mode`, `None` while `order_locked` (the JVM
    /// effectiveLoopMode).
    pub fn effective_loop_mode(&self) -> LoopMode {
        if self.order_locked { LoopMode::None } else { self.loop_mode }
    }

    /// Whether next and previous shuffle: `shuffle`, off while `order_locked` (the JVM effectiveShuffle).
    pub fn effective_shuffle(&self) -> bool {
        self.shuffle && !self.order_locked
    }

    /// A new queue starts its history at `index`.
    pub fn reset(&mut self, index: usize) {
        self.played.clear();
        self.played.push(index);
        self.up_next.clear();
    }

    /// An item was inserted at `index`: history entries at or after it move up one.
    pub fn inserted_at(&mut self, index: usize) {
        for entry in self.played.iter_mut().chain(self.up_next.iter_mut()) {
            if *entry >= index {
                *entry += 1;
            }
        }
    }

    /// Where Play next inserts, behind the songs already queued with it, recorded as queued there
    /// (the JVM QueueController.addNext).
    pub fn add_next(&mut self, current: usize) -> usize {
        let at = self.up_next.last().copied().unwrap_or(current) + 1;
        self.inserted_at(at);
        self.up_next.push(at);
        at
    }

    /// Play next for an item already in the queue: where it moves to, behind the queued songs, and
    /// queued with them (the JVM QueueController.moveNext). The caller moves the item.
    pub fn move_next(&mut self, from: usize, current: usize) -> Option<usize> {
        if from == current {
            return None;
        }
        let queued: Vec<usize> = self.up_next.iter().copied().filter(|index| *index != from).collect();
        let tail = queued.last().copied().unwrap_or(current);
        let to = if from > tail { tail + 1 } else { tail };
        for played in &mut self.played {
            *played = moved_index(*played, from, to);
        }
        self.up_next = queued.into_iter().map(|index| moved_index(index, from, to)).chain([to]).collect();
        Some(to)
    }

    /// The JVM QueueController.removeAt's history update: `index` leaves the history, later indices
    /// shift down, and a removed current item's successor `current` is recorded as played.
    pub fn removed_at(&mut self, index: usize, was_current: bool, current: Option<usize>) {
        self.up_next.clear();
        self.played.retain(|played| *played != index);
        for played in &mut self.played {
            if *played > index {
                *played -= 1;
            }
        }
        if was_current
            && let Some(current) = current
            && self.played.last() != Some(&current)
        {
            self.played.push(current);
        }
    }

    /// The item at `from` moved to `to`: history entries follow the items they name.
    pub fn moved(&mut self, from: usize, to: usize) {
        self.up_next.clear();
        for played in &mut self.played {
            *played = moved_index(*played, from, to);
        }
    }

    /// Toggling shuffle restarts the history from the current item.
    pub fn set_shuffle(&mut self, shuffle: bool, current: usize) {
        self.shuffle = shuffle;
        self.reset(current);
    }

    /// The item after `current` ends (`user` false) or is skipped (`user` true); none when the
    /// queue is exhausted.
    pub fn peek_next(&self, user: bool, current: usize, len: usize) -> Option<usize> {
        if len == 0 {
            return None;
        }
        if !user && self.effective_loop_mode() == LoopMode::One {
            return Some(current);
        }
        if let Some(&queued) = self.up_next.first() {
            return Some(queued);
        }
        if !self.effective_shuffle() {
            return match current + 1 {
                next if next < len => Some(next),
                _ if self.effective_loop_mode() == LoopMode::All => Some(0),
                _ => None,
            };
        }
        let unplayed: Vec<usize> = (0..len).filter(|index| !self.played.contains(index)).collect();
        let mut random = rand::rng();
        if !unplayed.is_empty() {
            return Some(unplayed[random.random_range(0..unplayed.len())]);
        }
        if self.effective_loop_mode() != LoopMode::All {
            return None;
        }
        // Every item played: a new cycle, avoiding an immediate repeat when possible.
        let candidates: Vec<usize> = (0..len).filter(|index| len == 1 || *index != current).collect();
        Some(candidates[random.random_range(0..candidates.len())])
    }

    /// Songs queued with Play next are waiting (the JVM QueueController.hasUpNext).
    pub fn has_up_next(&self) -> bool {
        !self.up_next.is_empty()
    }

    /// The items of a `len` queue not yet played in this shuffle cycle (the JVM unplayedCount).
    pub fn unplayed_count(&self, len: usize) -> usize {
        (0..len).filter(|index| !self.played.contains(index)).count()
    }

    /// Makes `index` (from [`Self::peek_next`] or a jump) current.
    pub fn commit(&mut self, index: usize, len: usize) {
        if self.effective_shuffle() && (0..len).all(|candidate| self.played.contains(&candidate)) {
            self.played.clear();
        }
        self.up_next.retain(|queued| *queued != index);
        if self.played.last() != Some(&index) {
            self.played.push(index);
        }
    }

    /// A jump to `index` drops what Play next queued (the JVM QueueController.moveTo).
    pub fn jump(&mut self, index: usize, len: usize) {
        self.up_next.clear();
        self.commit(index, len);
    }

    /// The item to go back to: the previously played one under shuffle, the previous index
    /// otherwise (wrapping under `All`); none at the start.
    pub fn previous(&mut self, current: usize, len: usize) -> Option<usize> {
        if len == 0 {
            return None;
        }
        if self.effective_shuffle() {
            if self.played.len() < 2 {
                return None;
            }
            self.up_next.clear();
            self.played.pop();
            return self.played.last().copied();
        }
        let previous = match current {
            0 if self.effective_loop_mode() == LoopMode::All => len - 1,
            0 => return None,
            current => current - 1,
        };
        self.up_next.clear();
        self.commit(previous, len);
        Some(previous)
    }
}

/// Where the item at `index` sits after the item at `from` moved to `to`.
pub fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < to && (from + 1..=to).contains(&index) {
        index - 1
    } else if to < from && (to..from).contains(&index) {
        index + 1
    } else {
        index
    }
}
