//! Seeks, skips and queue jumps from every control (the JVM `PlayerTransport`): the app's, the shortcuts', the OS
//! media session's. [`YmixLive`] takes them while it follows a room, the [`Playback`] otherwise. Never call it from
//! inside an update of the playback: live mode updates it.

use gpui_kit::*;

use crate::playback::Playback;
use crate::ymix_live::{YmixLive, YmixLiveHandle};

pub struct PlayerTransport<'a> {
    playback: &'a Entity<Playback>,
}

impl<'a> PlayerTransport<'a> {
    pub fn of(playback: &'a Entity<Playback>) -> Self {
        Self { playback }
    }

    fn live(cx: &App) -> Option<Entity<YmixLive>> {
        cx.try_global::<YmixLiveHandle>().map(|handle| handle.0.clone())
    }

    pub fn seek_to(&self, position_ms: i64, cx: &mut App) {
        if Self::live(cx).is_some_and(|live| live.update(cx, |live, cx| live.seek_to(position_ms, cx))) {
            return;
        }
        self.playback.update(cx, |playback, cx| playback.seek(position_ms, cx));
    }

    /// `delta_ms` from where playback is, within the item (the JVM `fastForward` / `rewind`).
    pub fn seek_by(&self, delta_ms: i64, cx: &mut App) {
        let playback = self.playback.read(cx);
        let target = (playback.position_ms + delta_ms).max(0);
        let target = if playback.duration_ms > 0 { target.min(playback.duration_ms) } else { target };
        self.seek_to(target, cx);
    }

    pub fn skip_next(&self, cx: &mut App) {
        if Self::live(cx).is_some_and(|live| live.update(cx, |live, cx| live.skip_next(cx))) {
            return;
        }
        self.playback.update(cx, |playback, cx| playback.next(cx));
    }

    pub fn skip_prev(&self, cx: &mut App) {
        if Self::live(cx).is_some_and(|live| live.update(cx, |live, cx| live.skip_prev(cx))) {
            return;
        }
        self.playback.update(cx, |playback, cx| playback.previous(cx));
    }

    pub fn play_at(&self, index: usize, cx: &mut App) {
        if Self::live(cx).is_some_and(|live| live.update(cx, |live, cx| live.play_at(index, cx))) {
            return;
        }
        self.playback.update(cx, |playback, cx| playback.jump_to(index, cx));
    }
}
