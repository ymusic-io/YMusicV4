//! Seeks, skips and queue jumps from every control (the JVM `PlayerTransport`): the app's, the shortcuts', the OS
//! media session's. [`YmixLive`] takes them while it follows a room, the [`RoutedPlayer`] otherwise. Never call it
//! from inside an update of the playback: live mode updates it.

use gpui_kit::*;

use crate::routed_player::RoutedPlayer;
use crate::ymix_live::{YmixLive, YmixLiveHandle};

pub struct PlayerTransport<'a> {
    player: &'a Entity<RoutedPlayer>,
}

impl<'a> PlayerTransport<'a> {
    pub fn of(player: &'a Entity<RoutedPlayer>) -> Self {
        Self { player }
    }

    /// A TV's live mode takes none of them: they reach it as the player's own commands, and it leaves sync for them
    /// as it does for its own (the JVM `RemoteLiveMode`).
    fn live(cx: &App) -> Option<Entity<YmixLive>> {
        if crate::ymix_live::steered(cx).is_some() {
            return None;
        }
        cx.try_global::<YmixLiveHandle>().map(|handle| handle.0.clone())
    }

    pub fn seek_to(&self, position_ms: i64, cx: &mut App) {
        if Self::live(cx).is_some_and(|live| live.update(cx, |live, cx| live.seek_to(position_ms, cx))) {
            return;
        }
        self.player.update(cx, |player, cx| player.seek(position_ms, cx));
    }

    /// `delta_ms` from where playback is, within the item (the JVM `fastForward` / `rewind`).
    pub fn seek_by(&self, delta_ms: i64, cx: &mut App) {
        let player = self.player.read(cx).view(cx);
        let (position_ms, duration_ms) = (player.position_ms(), player.duration_ms());
        let target = (position_ms + delta_ms).max(0);
        let target = if duration_ms > 0 { target.min(duration_ms) } else { target };
        self.seek_to(target, cx);
    }

    pub fn skip_next(&self, cx: &mut App) {
        if Self::live(cx).is_some_and(|live| live.update(cx, |live, cx| live.skip_next(cx))) {
            return;
        }
        self.player.update(cx, |player, cx| player.next(cx));
    }

    pub fn skip_prev(&self, cx: &mut App) {
        if Self::live(cx).is_some_and(|live| live.update(cx, |live, cx| live.skip_prev(cx))) {
            return;
        }
        self.player.update(cx, |player, cx| player.previous(cx));
    }

    pub fn play_at(&self, index: usize, cx: &mut App) {
        if Self::live(cx).is_some_and(|live| live.update(cx, |live, cx| live.play_at(index, cx))) {
            return;
        }
        self.player.update(cx, |player, cx| player.jump_to(index, cx));
    }
}
