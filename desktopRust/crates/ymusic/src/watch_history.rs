//! Removing a video from the signed-in YouTube account's watch history (the JVM `WatchHistory.kt`).

use gpui_kit::component::WindowExt;
use gpui_kit::*;
use serde_json::Map;
use ym_engine::yt::YtFeedItem;
use ym_i18n::{Str, tf};

use crate::feed::{capture_unless_environmental, error_text};
use crate::graph::{AppGraph, on_core};
use crate::shell::ShellHandle;

/// Takes `video`, with every view of it, out of the account's watch history, then off each open feed that lists it
/// there; a failure keeps the rows and says why.
pub fn remove_from_watch_history(video: YtFeedItem, window: &mut Window, cx: &mut App) {
    let Some(token) = video.history_remove_token.clone() else { return };
    let mut props = Map::new();
    props.insert("videoId".into(), video.id.clone().into());
    let graph = cx.global::<AppGraph>();
    let (engine, log) = (graph.engine(), graph.log.fork_with("watch-history", props));
    let trail = log.clone();
    let request = on_core(cx, async move { engine.remove_from_watch_history(&token, &trail).await });
    window
        .spawn(cx, async move |cx| {
            let Some(result) = request.await else { return };
            cx.update(|window, cx| {
                let message = match result {
                    Ok(()) => {
                        drop_from_open_feeds(&video.id, window, cx);
                        tf(Str::YtHistoryRemovedVideo, &[&video.title])
                    }
                    Err(error) => {
                        capture_unless_environmental(&log, &error, "remove from watch history failed");
                        error_text(&error)
                    }
                };
                window.push_notification(message, cx);
            })
            .ok();
        })
        .detach();
}

/// The history page and the Library tab beneath it list the same views, so a removed video leaves both.
fn drop_from_open_feeds(video_id: &str, window: &mut Window, cx: &mut App) {
    let Some(shell) = cx.try_global::<ShellHandle>().and_then(|handle| handle.0.upgrade()) else { return };
    for feed in shell.read(cx).open_feeds() {
        feed.update(cx, |feed, cx| {
            feed.remove_items(|item| item.id == video_id && item.history_remove_token.is_some(), window, cx)
        });
    }
}
