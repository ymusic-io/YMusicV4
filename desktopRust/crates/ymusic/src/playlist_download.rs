//! Download a whole YouTube playlist: every loaded video listed with a box (all start unchecked,
//! Load more's too), one set of picks for all of them (the Quick download preset's fields), the
//! folder, an index prefix for the file names and an optional Library playlist the songs join.

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::base::actions::Confirm;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme, Icon, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_engine::yt::{YtFeedItem, YtFeedPage, YtLocaleOption};
use ym_i18n::{Plural, Str, plural, t, tf};
use ym_image_loader::async_image::async_image_of;
use ym_store::Playlist;

use crate::a11y::{FocusList, LoadMoreFocus};
use crate::action_icon::{action_icon, chip};
use crate::assets::MaterialIcon;
use crate::download_dialog::{DownloadTarget, download_primary, dropdown_field, ink_soft, location_name};
use crate::downloads::{download_folder, offline_ids, pick_download_folder, usable_download_folder};
use crate::elevated_dialog::{
    ConfirmDialog, DEFAULT_WIDTH, ROW_HORIZONTAL, bar_spinner, button_bar, chrome, press, text_button, title_bar,
};
use crate::feed::{FeedSource, error_text};
use crate::graph::{AppGraph, on_core};
use crate::lazy_rows::LazyRows;
use crate::offline::offline_mark;
use crate::quick_download::{
    PRESET_FIELD_STOPS, QuickPreset, load_languages, option_line, preset_fields, saved_preset,
};
use crate::settings_view::{HOVER_ALPHA, compact_switch};
use crate::spinner::Spinner;
use crate::youtube_thumbnails::thumb_request_sources;

type CheckAction = fn(&mut PlaylistDownload);
type OnCreated = Rc<dyn Fn(Playlist, &mut App)>;

const STOP_LOAD_MORE: usize = 0;
const STOP_MENU: usize = 1;
const STOP_PRESET: usize = 2;
const STOP_FOLDER: usize = STOP_PRESET + PRESET_FIELD_STOPS;
const STOP_PREFIX: usize = STOP_FOLDER + 1;
const STOP_TARGET: usize = STOP_PREFIX + 1;
const STOP_ROWS: usize = STOP_TARGET + 1;
const VIDEO_ROW_ESTIMATE: f32 = 62.;
/// The JVM page's `CONTENT_MAX_WIDTH`: header, options, rows and the button stay this wide at most.
const CONTENT_MAX_WIDTH: f32 = 760.;
/// Compose's line height for text without one: the font's own, about 1.2 of its size.
const NATURAL_LINE: f32 = 1.2;

/// Asks the shell to push the playlist download page.
pub struct OpenPlaylistDownload(pub Entity<PlaylistDownload>);

/// The downloads are queued: the page closes, as its back would.
pub struct PlaylistDownloadDone;

pub struct PlaylistDownload {
    /// Where Load more reads; none for a list given whole.
    source: Option<FeedSource>,
    title: String,
    videos: Vec<YtFeedItem>,
    continuation: Option<String>,
    loading_more: bool,
    more_focus: LoadMoreFocus,
    /// Every video id listed so far, so a page that repeats one lists it once.
    seen: HashSet<String>,
    checked: HashSet<String>,
    index_prefix: bool,
    preset: QuickPreset,
    languages: Vec<YtLocaleOption>,
    offline: HashSet<String>,
    playlists: Vec<Playlist>,
    target: Option<Playlist>,
    folder: Option<PathBuf>,
    scroll: ScrollHandle,
    rows: LazyRows,
    focus: FocusList,
    bar_focus: FocusList,
}

impl EventEmitter<PlaylistDownloadDone> for PlaylistDownload {}

impl PlaylistDownload {
    /// The page for `title`, starting from the videos `page` already holds.
    pub fn new(source: Option<FeedSource>, title: String, page: &YtFeedPage, cx: &mut Context<Self>) -> Self {
        let scroll = ScrollHandle::new();
        let graph = cx.global::<AppGraph>();
        let folder = download_folder(graph.settings.as_ref());
        let mut view = Self {
            source,
            title,
            videos: Vec::new(),
            continuation: page.continuation.clone(),
            loading_more: false,
            more_focus: LoadMoreFocus::new(cx),
            seen: HashSet::new(),
            checked: HashSet::new(),
            index_prefix: false,
            preset: saved_preset(cx),
            languages: Vec::new(),
            offline: HashSet::new(),
            playlists: Vec::new(),
            target: None,
            folder,
            scroll: scroll.clone(),
            rows: LazyRows::new(scroll.clone(), VIDEO_ROW_ESTIMATE),
            focus: FocusList::new(Some(scroll)),
            bar_focus: FocusList::new(None),
        };
        view.add_videos(page);
        let languages = load_languages(cx);
        let offline = offline_ids(cx);
        let media = cx.global::<AppGraph>().media.clone();
        let playlists = on_core(cx, async move { tokio::task::spawn_blocking(move || media.playlists()).await });
        cx.spawn(async move |this, cx| {
            let (languages, offline, playlists) = futures::join!(languages, offline, playlists);
            this.update(cx, |view, cx| {
                view.languages = languages;
                view.offline = offline;
                match playlists {
                    Some(Ok(Ok(playlists))) => view.playlists = playlists,
                    Some(Ok(Err(error))) => {
                        cx.global::<AppGraph>().log.warn("Library playlists could not be read", Some(&error))
                    }
                    Some(Err(error)) => {
                        cx.global::<AppGraph>().log.warn("Library playlists could not be read", Some(&error))
                    }
                    None => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        view
    }

    fn add_videos(&mut self, page: &YtFeedPage) {
        for video in page.sections.iter().flat_map(|section| section.items.iter()).filter(|item| item.kind == "video") {
            if self.seen.insert(video.id.clone()) {
                self.videos.push(video.clone());
            }
        }
    }

    fn load_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(source), Some(continuation)) = (self.source.clone(), self.continuation.clone()) else { return };
        if self.loading_more {
            return;
        }
        self.loading_more = true;
        self.more_focus.start(self.videos.len(), window, cx);
        let graph = cx.global::<AppGraph>();
        let (engine, history, log) = (graph.engine(), graph.history.clone(), graph.log.fork("playlist-download"));
        let load = on_core(cx, source.load(engine, history, Some(continuation), log));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = load.await;
            this.update_in(cx, |view, window, cx| {
                view.loading_more = false;
                match result {
                    Some(Ok(page)) => {
                        view.continuation = page.continuation.clone();
                        view.add_videos(&page);
                    }
                    Some(Err(error)) => window.push_notification(error_text(&error), cx),
                    None => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.checked.remove(id) {
            self.checked.insert(id.to_owned());
        }
        cx.notify();
    }

    fn toggle_prefix(&mut self, cx: &mut Context<Self>) {
        self.index_prefix = !self.index_prefix;
        cx.notify();
    }

    fn pickable(&self) -> impl Iterator<Item = &YtFeedItem> {
        self.videos.iter().filter(|video| !video.live)
    }

    fn picked(&self) -> Vec<YtFeedItem> {
        self.pickable().filter(|video| self.checked.contains(&video.id)).cloned().collect()
    }

    fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pick = pick_download_folder(window, cx);
        cx.spawn(async move |this, cx| {
            let Some(folder) = pick.await else { return };
            this.update(cx, |view, cx| {
                view.folder = Some(folder);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = self.picked();
        if picked.is_empty() {
            return;
        }
        let downloaded = picked.iter().filter(|video| self.offline.contains(&video.id)).count();
        if downloaded == 0 {
            self.start(picked, window, cx);
            return;
        }
        let view = cx.entity().downgrade();
        let message = plural(Plural::PlaylistRedownloadMessage, downloaded as i64, &[&downloaded]);
        let offline = self.offline.clone();
        let (all_view, all_picked) = (view.clone(), picked.clone());
        ConfirmDialog::new(t(Str::RedownloadTitle), message, t(Str::PlaylistSkipDownloaded))
            .alternative(t(Str::PlaylistDownloadAll), move |window, cx| {
                let picked = all_picked.clone();
                all_view.update(cx, |view, cx| view.start(picked, window, cx)).ok();
            })
            .open(window, cx, move |window, cx| {
                let fresh: Vec<YtFeedItem> =
                    picked.iter().filter(|video| !offline.contains(&video.id)).cloned().collect();
                if !fresh.is_empty() {
                    view.update(cx, |view, cx| view.start(fresh, window, cx)).ok();
                }
            });
    }

    /// Queues `picked` with the preset (numbered by playlist position when asked), adds them to
    /// the target Library playlist, then closes. Without a usable folder the picker comes first.
    fn start(&mut self, picked: Vec<YtFeedItem>, window: &mut Window, cx: &mut Context<Self>) {
        let folder = usable_download_folder(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            if folder.await.is_none() {
                return;
            }
            this.update_in(cx, |view, window, cx| {
                let positions: std::collections::HashMap<&str, usize> =
                    view.videos.iter().enumerate().map(|(index, video)| (video.id.as_str(), index + 1)).collect();
                let graph = cx.global::<AppGraph>();
                for video in &picked {
                    let prefix = match positions.get(video.id.as_str()).filter(|_| view.index_prefix) {
                        Some(position) => format!("{position}. "),
                        None => String::new(),
                    };
                    graph.downloads.enqueue(view.preset.request(&DownloadTarget::from_feed(video), &prefix));
                }
                if let Some(target) = &view.target {
                    let (media, log, id) = (graph.media.clone(), graph.log.fork("playlist-download"), target.id);
                    let codes: Vec<String> = picked.iter().map(|video| video.id.clone()).collect();
                    graph.tokio.spawn_blocking(move || {
                        if let Err(error) = media.add_codes_to_playlist(id, &codes) {
                            log.warn("R92000 downloads not added to the Library playlist", Some(&error));
                        }
                    });
                }
                window.push_notification(plural(Plural::PlaylistAdded, picked.len() as i64, &[&picked.len()]), cx);
                cx.emit(PlaylistDownloadDone);
            })
            .ok();
        })
        .detach();
    }

    fn create_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let names = self.playlists.iter().map(|playlist| playlist.name.clone()).collect();
        NewPlaylistName::open(self.title.clone(), names, window, cx, move |playlist, cx| {
            view.update(cx, |view, cx| {
                view.playlists.push(playlist.clone());
                view.target = Some(playlist);
                cx.notify();
            })
            .ok();
        });
    }

    /// The JVM `LoadedHeader`: the playlist's title, the loaded count, Load more and the check menu.
    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let load_more: AnyElement = if self.loading_more {
            self.more_focus
                .indicator("load-more-loading", t(Str::A11yLoading), Spinner::new().small(), cx)
                .into_any_element()
        } else if self.continuation.is_some() {
            let button = chip(Button::new("load-more"))
                .primary()
                .label(t(Str::PlaylistLoadMore))
                .on_click(cx.listener(|view, _, window, cx| view.load_more(window, cx)));
            self.focus.button(STOP_LOAD_MORE, button, cx).into_any_element()
        } else {
            div().into_any_element()
        };
        let loaded = videos_loaded_chip("videos-loaded", self.videos.len(), cx);
        let view = cx.entity().downgrade();
        let more = Icon::new(MaterialIcon::MoreVert).text_color(ink_soft(cx));
        let menu = action_icon("check-menu", more, t(Str::CdMore))
            .track_focus(&self.focus.handle(STOP_MENU, cx))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                let mut menu = crate::settings_view::field_menu(menu, cx);
                let entries: [(Str, CheckAction); 4] = [
                    (Str::PlaylistCheckAll, |view| {
                        view.checked = view.pickable().map(|video| video.id.clone()).collect();
                    }),
                    (Str::PlaylistCheckNotDownloaded, |view| {
                        let fresh: Vec<String> = view
                            .pickable()
                            .filter(|video| !view.offline.contains(&video.id))
                            .map(|video| video.id.clone())
                            .collect();
                        view.checked.extend(fresh);
                    }),
                    (Str::PlaylistUncheckAll, |view| view.checked.clear()),
                    (Str::PlaylistUncheckDownloaded, |view| {
                        let offline = view.offline.clone();
                        view.checked.retain(|id| !offline.contains(id));
                    }),
                ];
                for (label, apply) in entries {
                    let view = view.clone();
                    menu = menu.item(PopupMenuItem::new(t(label)).on_click(move |_, _, cx| {
                        view.update(cx, |view, cx| {
                            apply(view);
                            cx.notify();
                        })
                        .ok();
                    }));
                }
                menu
            });
        v_flex()
            .w_full()
            .max_w(px(CONTENT_MAX_WIDTH))
            .px_4()
            .py_2()
            .gap_1()
            .child(
                div()
                    .text_size(px(18.))
                    .line_height(relative(NATURAL_LINE))
                    .font_bold()
                    .text_color(theme.foreground)
                    .line_clamp(2)
                    .child(self.title.clone()),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(loaded)
                    .child(load_more)
                    .child(div().flex_1())
                    .child(self.focus.wrap(STOP_MENU, menu, cx)),
            )
    }

    /// The JVM `OptionsCard`: the preset's fields, Save to, the index prefix and Add to playlist.
    fn options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let view = cx.entity().downgrade();
        let on_change = Rc::new(move |preset: QuickPreset, _: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| {
                view.preset = preset;
                cx.notify();
            })
            .ok();
        });
        let ffmpeg = cx.global::<AppGraph>().downloads.ffmpeg_available();
        let fields = preset_fields(&self.preset, &self.languages, ffmpeg, on_change, &self.focus, STOP_PRESET, cx);
        let folder_label = location_name(self.folder.as_deref());
        let folder = Button::new("save-to")
            .outline()
            .w_full()
            .h(px(36.))
            .px(px(8.))
            .rounded(px(9.))
            .border_color(theme.input)
            .accessibility_label(format!("{}, {folder_label}", t(Str::DownloadSaveTo)))
            .child(Icon::new(MaterialIcon::FolderOutlined).size(px(16.)).flex_shrink_0().text_color(ink_soft(cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_left()
                    .text_size(px(14.))
                    .text_color(theme.foreground)
                    .truncate()
                    .child(folder_label),
            )
            .on_click(cx.listener(|view, _, window, cx| view.choose_folder(window, cx)));
        let target_label =
            self.target.as_ref().map_or(t(Str::PlaylistSelectLibrary).to_owned(), |playlist| playlist.name.clone());
        let view = cx.entity().downgrade();
        let (playlists, target_id) = (self.playlists.clone(), self.target.as_ref().map(|playlist| playlist.id));
        let target =
            dropdown_field("target-playlist", t(Str::PlaylistAddTo), target_label, &self.focus, STOP_TARGET, cx)
                .dropdown_menu(move |menu, _, cx| {
                    let mut menu = crate::settings_view::field_menu(menu, cx).scrollable(true).max_h(px(320.));
                    let none_view = view.clone();
                    menu = menu.item(
                        PopupMenuItem::new(t(Str::PlaylistTargetNone)).checked(target_id.is_none()).on_click(
                            move |_, _, cx| {
                                none_view
                                    .update(cx, |view, cx| {
                                        view.target = None;
                                        cx.notify();
                                    })
                                    .ok();
                            },
                        ),
                    );
                    let create_view = view.clone();
                    menu =
                        menu.item(PopupMenuItem::new(t(Str::PlaylistTargetCreate)).on_click(move |_, window, cx| {
                            create_view.update(cx, |view, cx| view.create_target(window, cx)).ok();
                        }));
                    for playlist in &playlists {
                        let (pick_view, picked) = (view.clone(), playlist.clone());
                        menu = menu.item(
                            PopupMenuItem::new(playlist.name.clone()).checked(target_id == Some(playlist.id)).on_click(
                                move |_, _, cx| {
                                    let picked = picked.clone();
                                    pick_view
                                        .update(cx, |view, cx| {
                                            view.target = Some(picked);
                                            cx.notify();
                                        })
                                        .ok();
                                },
                            ),
                        );
                    }
                    menu
                });
        let prefix = h_flex()
            .id("index-prefix-row")
            .role(Role::Switch)
            .aria_label(t(Str::PlaylistIndexPrefix))
            .aria_toggled(if self.index_prefix { Toggled::True } else { Toggled::False })
            .mx(px(-8.))
            .my(px(-4.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(8.))
            .gap_4()
            .items_center()
            .cursor_pointer()
            .hover(|style| style.bg(theme.primary.opacity(HOVER_ALPHA)))
            .on_click(cx.listener(|view, _, _, cx| view.toggle_prefix(cx)))
            .on_action(cx.listener(|view, _: &Confirm, _, cx| view.toggle_prefix(cx)))
            .child(
                div()
                    .w(px(112.))
                    .flex_shrink_0()
                    .text_sm()
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child(t(Str::PlaylistIndexPrefix)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(t(Str::PlaylistIndexPrefixHint)),
            )
            .child(compact_switch(self.index_prefix, cx));
        let card = v_flex()
            .w_full()
            .gap_2()
            .p_4()
            .rounded(px(12.))
            .border_1()
            .border_color(tone(cx, 0x525252, 0xd8d8d8))
            .child(
                div()
                    .text_size(px(12.))
                    .font_semibold()
                    .text_color(theme.muted_foreground)
                    .child(t(Str::PlaylistOptions).to_uppercase()),
            )
            .child(fields)
            .child(option_line(t(Str::DownloadSaveTo), self.focus.button(STOP_FOLDER, folder, cx), cx))
            .child(self.focus.item(STOP_PREFIX, prefix, cx))
            .child(option_line(t(Str::PlaylistAddTo), self.focus.wrap(STOP_TARGET, target, cx), cx));
        div().w_full().max_w(px(CONTENT_MAX_WIDTH)).px_4().py_2().child(card)
    }

    /// The JVM `VideoCheckRow`: box, thumbnail with its badges, title and channel.
    fn row(&self, index: usize, video: &YtFeedItem, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let checked = self.checked.contains(&video.id) && !video.live;
        let downloaded = self.offline.contains(&video.id);
        let title = if self.index_prefix { format!("{}. {}", index + 1, video.title) } else { video.title.clone() };
        let kind = if video.live {
            Some(t(Str::A11yKindLive))
        } else if video.music_video {
            Some(t(Str::A11yKindMusicVideo))
        } else {
            None
        };
        let label = [
            Some(title.clone()),
            kind.map(str::to_owned),
            video.duration.clone(),
            video.subtitle_line1.clone(),
            downloaded.then(|| t(Str::A11yDownloaded).to_owned()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
        let (id, enter_id) = (video.id.clone(), video.id.clone());
        let live = video.live;
        let element = h_flex()
            .id(("playlist-video", index))
            .role(Role::CheckBox)
            .aria_label(label)
            .aria_toggled(if checked { Toggled::True } else { Toggled::False })
            .w_full()
            .gap_2()
            .px_2()
            .py_1()
            .items_center()
            .when(!live, |row| row.cursor_pointer().hover(|style| style.bg(theme.primary.opacity(HOVER_ALPHA))))
            .on_click(cx.listener(move |view, _, _, cx| {
                if !live {
                    view.toggle(&id, cx);
                }
            }))
            .on_action(cx.listener(move |view, _: &Confirm, _, cx| {
                if !live {
                    view.toggle(&enter_id, cx);
                }
            }))
            .child(check_box(checked, !live, cx))
            .child(
                div()
                    .relative()
                    .flex_shrink_0()
                    .w(px(96.))
                    .h(px(54.))
                    .rounded(px(6.))
                    .overflow_hidden()
                    .bg(theme.muted)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::new(MaterialIcon::ImageOutlined).size(px(20.)).text_color(tone(cx, 0x767676, 0xb3b3b3)),
                    )
                    .when_some(thumb_request_sources(&video.thumbs), |frame, request| {
                        frame.child(
                            async_image_of(Some(request))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(px(6.))
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    .when_some(badge(video), |frame, badge| {
                        frame.child(div().absolute().bottom(px(2.)).right(px(2.)).child(badge))
                    })
                    .when(downloaded, |frame| frame.child(offline_mark(theme.primary, 6.))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(relative(NATURAL_LINE))
                            .line_clamp(2)
                            .text_color(if live { tone(cx, 0x7e7e7e, 0x9a9a9a) } else { theme.foreground })
                            .child(title),
                    )
                    .when_some(video.subtitle_line1.clone(), |column, line| {
                        column.child(
                            div()
                                .text_size(px(12.))
                                .line_height(relative(NATURAL_LINE))
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(line),
                        )
                    }),
            );
        self.focus.item(STOP_ROWS + index, element, cx)
    }

    /// The full-width download button under the list.
    fn download_button(&self, count: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let enabled = count > 0;
        let label = plural(Plural::PlaylistDownloadAction, count as i64, &[&count]);
        let fill = download_primary(cx);
        let button = div()
            .id("playlist-download")
            .role(Role::Button)
            .aria_label(label.clone())
            .w_full()
            .max_w(px(CONTENT_MAX_WIDTH))
            .h(px(48.))
            .rounded(px(12.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(14.))
            .font_bold()
            .when(enabled, |button| {
                button
                    .bg(fill)
                    .text_color(white())
                    .cursor_pointer()
                    .hover(|style| style.bg(fill.blend(white().opacity(HOVER_ALPHA))))
            })
            .when(!enabled, |button| {
                button.bg(theme.foreground.opacity(0.12)).text_color(theme.foreground.opacity(0.38))
            })
            .child(label)
            .when(enabled, |button| button.on_click(cx.listener(|view, _, window, cx| view.download(window, cx))))
            .on_action(cx.listener(move |view, _: &Confirm, window, cx| {
                if enabled {
                    view.download(window, cx);
                }
            }));
        crate::a11y::disabled(self.bar_focus.item(0, button, cx), !enabled)
    }
}

/// The JVM palette's tone the theme does not carry, per mode.
fn tone(cx: &App, dark: u32, light: u32) -> Hsla {
    rgb(if cx.theme().mode.is_dark() { dark } else { light }).into()
}

/// Material 3's checkbox in its 24 slot, drawn only: the row is the control.
fn check_box(checked: bool, enabled: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let outline = if enabled { theme.muted_foreground } else { theme.foreground.opacity(0.38) };
    let mark = div()
        .size(px(20.))
        .rounded(px(2.))
        .flex()
        .items_center()
        .justify_center()
        .when(checked, |mark| {
            mark.bg(theme.primary)
                .child(Icon::new(MaterialIcon::Check).size(px(18.)).text_color(theme.primary_foreground))
        })
        .when(!checked, |mark| mark.border_2().border_color(outline));
    div().size(px(24.)).flex_shrink_0().flex().items_center().justify_center().child(mark)
}

/// The JVM `Badges` of a video at the list size: LIVE, or its duration after the music-video note.
fn badge(video: &YtFeedItem) -> Option<Div> {
    let chrome = || div().rounded(px(3.)).py(px(2.)).text_size(px(10.)).line_height(relative(NATURAL_LINE));
    let note = || Icon::new(MaterialIcon::MusicNoteOutlined).size(px(12.)).text_color(white());
    if video.live {
        return Some(chrome().px(px(5.)).bg(rgb(0xcc0000)).font_bold().text_color(white()).child(t(Str::BadgeLive)));
    }
    match &video.duration {
        Some(duration) => Some(
            chrome()
                .px(px(5.))
                .bg(rgb(0x333333))
                .flex()
                .items_center()
                .gap(px(2.))
                .when(video.music_video, |badge| badge.child(note()))
                .child(div().font_semibold().text_color(white()).child(duration.clone())),
        ),
        None if video.music_video => Some(chrome().px(px(4.)).bg(rgb(0x333333)).child(note())),
        None => None,
    }
}

/// "N videos loaded" as a chip with no action (the JVM `FeedChip` without `onClick`), read by the screen reader.
pub(crate) fn videos_loaded_chip(id: impl Into<ElementId>, count: usize, cx: &App) -> Stateful<Div> {
    let loaded = plural(Plural::PlaylistVideosLoaded, count as i64, &[&count]);
    crate::a11y::label(id, loaded)
        .flex_shrink_0()
        .px(px(12.))
        .py(px(7.))
        .rounded_full()
        .border_1()
        .border_color(cx.theme().input)
        .text_size(px(13.5))
        .line_height(relative(1.25))
        .text_color(ink_soft(cx))
}

impl Render for PlaylistDownload {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::shell::track_scroll(&self.scroll, cx);
        if let Some(settled) = self.more_focus.settle(self.loading_more, self.videos.len(), window) {
            let control = self.continuation.is_some().then(|| self.focus.handle(STOP_LOAD_MORE, cx));
            let row = |index| Some(self.focus.handle(STOP_ROWS + index, cx));
            if let Some(target) = settled.target(row, control, None) {
                window.focus(&target, cx);
            }
        }
        let count = self.picked().len();
        let videos = self.videos.clone();
        let row_stops = STOP_ROWS..STOP_ROWS + videos.len();
        let kept = self.focus.kept_stops(row_stops.clone(), window);
        let rows = self
            .rows
            .render(videos.len(), 0., kept, window, |index| self.row(index, &videos[index], cx).into_any_element());
        let rows = self.focus.container(div().w_full().max_w(px(CONTENT_MAX_WIDTH)).child(rows), row_stops, cx);
        let body = v_flex().w_full().items_center().child(self.header(cx)).child(self.options(cx)).child(rows);
        let theme = cx.theme().clone();
        v_flex()
            .size_full()
            .bg(theme.background)
            .child(
                div()
                    .id("playlist-download-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(body),
            )
            .child(div().w_full().h(px(1.)).flex_shrink_0().bg(theme.border))
            .child(h_flex().w_full().flex_shrink_0().p_4().justify_center().child(self.download_button(count, cx)))
    }
}

/// Names a new Library playlist (the playlist's title to start), refusing a name already taken.
pub struct NewPlaylistName {
    name: Entity<InputState>,
    taken: Vec<String>,
    on_created: OnCreated,
    busy: bool,
    focus: FocusList,
    _subscription: Subscription,
}

impl NewPlaylistName {
    pub fn open(
        initial: String,
        taken: Vec<String>,
        window: &mut Window,
        cx: &mut App,
        on_created: impl Fn(Playlist, &mut App) + 'static,
    ) {
        let view = cx.new(|cx| {
            let name = cx.new(|cx| {
                InputState::new(window, cx).placeholder(t(Str::PlaylistNameHint)).default_value(initial.clone())
            });
            name.update(cx, |input, cx| input.focus(window, cx));
            let subscription = cx.subscribe_in(&name, window, |view: &mut Self, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.submit(window, cx);
                }
                cx.notify();
            });
            Self {
                name,
                taken,
                on_created: Rc::new(on_created),
                busy: false,
                focus: FocusList::modal(None, cx),
                _subscription: subscription,
            }
        });
        window.open_dialog(cx, move |dialog, window, _| {
            let submit = view.downgrade();
            chrome(dialog, DEFAULT_WIDTH, window).child(view.clone()).on_ok(move |_, window, cx| {
                submit.update(cx, |view, cx| view.submit(window, cx)).ok();
                false
            })
        });
    }

    fn trimmed(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_owned()
    }

    fn duplicate(&self, cx: &App) -> bool {
        let name = self.trimmed(cx);
        !name.is_empty() && self.taken.iter().any(|taken| taken.to_lowercase() == name.to_lowercase())
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.trimmed(cx);
        if self.busy || name.is_empty() || self.duplicate(cx) {
            return;
        }
        self.busy = true;
        let media = cx.global::<AppGraph>().media.clone();
        let create =
            on_core(cx, async move { tokio::task::spawn_blocking(move || media.create_playlist(&name)).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = create.await;
            this.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Some(Ok(Ok(playlist))) => {
                        window.close_dialog(cx);
                        (view.on_created)(playlist, cx);
                    }
                    Some(Ok(Err(error))) => {
                        cx.global::<AppGraph>().log.warn("R92001 Library playlist not created", Some(&error));
                        window.push_notification(tf(Str::ErrorGeneric, &[&"R92001"]), cx);
                    }
                    Some(Err(error)) => {
                        cx.global::<AppGraph>().log.warn("R92001 Library playlist not created", Some(&error));
                        window.push_notification(tf(Str::ErrorGeneric, &[&"R92001"]), cx);
                    }
                    None => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for NewPlaylistName {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let duplicate = self.duplicate(cx);
        let can_submit = !self.busy && !self.trimmed(cx).is_empty() && !duplicate;
        let field = Input::new(&self.name)
            .aria_label(t(Str::PlaylistNameHint))
            .when(duplicate, |input| input.border_color(theme.danger));
        let create = if self.busy {
            bar_spinner()
        } else {
            press(
                &self.focus,
                2,
                text_button("new-playlist-create", t(Str::PlaylistCreateConfirm), true, can_submit, cx),
                can_submit,
                cx.listener(|view, _, window, cx| view.submit(window, cx)),
                cx,
            )
        };
        let buttons = h_flex()
            .child(press(
                &self.focus,
                1,
                text_button("new-playlist-cancel", t(Str::DialogCancel), false, !self.busy, cx),
                !self.busy,
                |_, window, cx| window.close_dialog(cx),
                cx,
            ))
            .child(create);
        v_flex()
            .w_full()
            .child(title_bar(t(Str::PlaylistCreateTitle), cx))
            .child(
                v_flex()
                    .w_full()
                    .px(px(ROW_HORIZONTAL))
                    .py_2()
                    .gap_1()
                    .child(self.focus.field(0, &self.name.focus_handle(cx), field, cx))
                    .when(duplicate, |column| {
                        column.child(
                            div()
                                .id("new-playlist-taken")
                                .px_4()
                                .text_size(px(12.))
                                .text_color(theme.danger)
                                .role(Role::Alert)
                                .aria_label(t(Str::PlaylistNameExists))
                                .child(t(Str::PlaylistNameExists)),
                        )
                    }),
            )
            .child(button_bar(buttons, cx))
    }
}
