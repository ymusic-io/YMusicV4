//! Settings: appearance, playback, downloads, privacy and about.

use std::cell::Cell;
use std::path::PathBuf;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem, PopupMenuStyle};
use gpui_kit::component::{
    ActiveTheme, Colorize, FocusableExt, Icon, Side, StyledExt, Theme, ThemeMode, WindowExt, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_engine::yt::YtLocales;
use ym_i18n::{Str, t, tf};
use ym_settings::SettingsStore;

use crate::a11y::{FocusList, heading};
use crate::accent::{ACCENT_KEY, AccentPicker, accent_color, oklab_lerp};
use crate::caption_style::{CaptionLook, CaptionStyleDialog};
use crate::downloads::download_folder;
use crate::feedback_view::link;
use crate::graph::{AppGraph, on_core};
use crate::playback::STABLE_VOLUME_KEY;
use crate::settings_lists::{Licenses, RegionPicker};
use crate::spinner::BusyButton;
use crate::sponsor_block::SPONSOR_BLOCK_KEY;
use crate::telemetry::STATS_KEY;
use crate::ymix_services::YmixServicesHandle;

pub const THEME_KEY: &str = "app.theme";
/// The JVM app's hover: the accent at Material's hover alpha (its `AccentRipple`).
pub const HOVER_ALPHA: f32 = 0.08;
pub const LANGUAGE_KEY: &str = "app.uiLanguage";
const CRASH_REPORTS_KEY: &str = "telemetry.crashReports";
const AUTO_UPDATE_KEY: &str = "update.autoDownload";
pub const SHOW_FPS_KEY: &str = "debug.showFps";
const SOURCE_CODE_URL: &str = "https://github.com/ymusic-io/YMusicV4";
const TERMS_URL: &str = "https://github.com/ymusic-io/YMusicV4/blob/master/TERMS.md";
pub const CHANGELOG_URL: &str = "https://github.com/ymusic-io/YMusicV4/blob/master/CHANGELOG.md";

/// The saved theme: unset is dark (as in the JVM app), blank follows the system.
fn saved_theme(settings: &dyn SettingsStore) -> String {
    settings.get_raw(THEME_KEY).ok().flatten().unwrap_or_else(|| "dark".to_owned())
}

pub fn apply_saved_theme(settings: &dyn SettingsStore, cx: &mut App) {
    apply_theme(&saved_theme(settings), &saved(settings, ACCENT_KEY), cx);
}

/// `light`, `dark`, `amoled` (dark on pure black) or anything else for the system's, with the
/// accent (`RRGGBB`, blank = default) on every primary surface.
fn apply_theme(choice: &str, accent: &str, cx: &mut App) {
    match choice {
        "light" => Theme::change(ThemeMode::Light, None, cx),
        "dark" | "amoled" => Theme::change(ThemeMode::Dark, None, cx),
        _ => Theme::sync_system_appearance(None, cx),
    }
    let accent = accent_color(accent);
    crate::desktop::set_pin_accent(accent);
    let on_accent = white();
    let amoled = choice == "amoled";
    let ui_font = linux_ui_font(cx);
    let mut tones = ChromeTones { flat: black(), lifted: black(), dialog: black() };
    let mut stack = StackTones { near: black(), far: black(), tab: black() };
    let mut container = AccentTones { ground: black(), ink: black() };
    let mut card = CardTones { ground: black(), ink: black() };
    let mut menu = PopupMenuStyle::default();
    Theme::update(cx, |theme| {
        if let Some(font) = ui_font {
            theme.font_family = font;
        }
        theme.primary = accent;
        theme.primary_hover = accent.lighten(0.1);
        theme.primary_active = accent.darken(0.1);
        theme.primary_foreground = on_accent;
        theme.button_primary = accent;
        theme.button_primary_hover = accent.lighten(0.1);
        theme.button_primary_active = accent.darken(0.1);
        theme.button_primary_foreground = on_accent;
        theme.sidebar_primary = accent;
        theme.sidebar_primary_foreground = on_accent;
        theme.progress_bar = accent;
        theme.slider_bar = accent;
        theme.slider_thumb = accent;
        theme.switch_thumb = on_accent;
        // Material 3's extra-small shape, the JVM app's menus.
        theme.radius = px(4.);
        let palette = Palette::for_mode(theme.mode.is_dark(), amoled);
        theme.background = palette.surface;
        theme.foreground = palette.ink;
        theme.muted_foreground = palette.ink_secondary;
        theme.border = palette.divider;
        theme.sidebar = palette.surface;
        theme.sidebar_border = palette.divider;
        theme.title_bar = palette.surface_elevated;
        theme.title_bar_border = palette.divider;
        theme.tab_bar = palette.surface;
        theme.colors.list = palette.surface;
        theme.accordion = palette.surface;
        theme.popover = palette.surface_dim;
        theme.popover_foreground = palette.ink;
        theme.secondary = palette.settings_card;
        theme.secondary_foreground = palette.ink;
        theme.muted = palette.placeholder;
        theme.input = palette.outline;
        // The kit halves this token on a dark ghost button.
        theme.accent = accent.opacity(if theme.mode.is_dark() { 2. * HOVER_ALPHA } else { HOVER_ALPHA });
        theme.accent_foreground = palette.ink;
        // Adwaita's faint window outline. Corners stay square: gpui clips content to rectangles, so
        // a rounded frame needs every surface touching a bottom corner rounded too.
        if cfg!(target_os = "linux") {
            theme.window_border = if theme.mode.is_dark() { white().opacity(0.07) } else { black().opacity(0.15) };
        }
        // Material 3's snackbar shape on the theme's elevated surface; the toast keeps its shadow.
        let (snackbar, snackbar_ink) = (palette.surface_elevated, palette.ink);
        theme.notification.style = StyleRefinement::default()
            .bg(snackbar)
            .text_color(snackbar_ink)
            .border_0()
            .rounded(px(4.))
            .px(px(16.))
            .py(px(14.));
        theme.notification.close_color = Some(snackbar_ink);
        theme.notification.fit_content = true;
        theme.notification.always_expanded = true;
        // On dark the full elevated lift reads too strongly against the body (ElevatedBarDialog).
        let dialog = if theme.mode.is_dark() { palette.surface_dim } else { palette.surface_elevated };
        tones = ChromeTones { flat: palette.surface, lifted: palette.surface_elevated, dialog };
        stack = StackTones { near: palette.stack_near, far: palette.stack_far, tab: palette.stack_tab };
        card = CardTones { ground: palette.surface_dim, ink: palette.ink_muted };
        menu = menu_style(&palette, accent);
        container = if theme.mode.is_dark() {
            AccentTones { ground: oklab_lerp(palette.surface, accent, 0.3), ink: oklab_lerp(accent, white(), 0.35) }
        } else {
            AccentTones { ground: oklab_lerp(palette.surface, accent, 0.15), ink: oklab_lerp(accent, black(), 0.4) }
        };
    });
    cx.set_global(tones);
    cx.set_global(stack);
    cx.set_global(container);
    cx.set_global(card);
    cx.set_global(menu);
}

/// The JVM app's `primaryContainer` / `onPrimaryContainer`: a selected rail or drawer entry, the
/// armed sleep timer card.
#[derive(Clone, Copy)]
pub struct AccentTones {
    pub ground: Hsla,
    pub ink: Hsla,
}

impl Global for AccentTones {}

/// The bars' grounds: flat over a page at its top, lifted while the page is scrolled from it, and a
/// dialog's title and button bars.
#[derive(Clone, Copy)]
pub struct ChromeTones {
    pub flat: Hsla,
    pub lifted: Hsla,
    pub dialog: Hsla,
}

impl Global for ChromeTones {}

/// The cards stacked behind a playlist's thumbnail: the two edges behind a list row's, the tab over
/// a grid card's.
#[derive(Clone, Copy)]
pub struct StackTones {
    pub near: Hsla,
    pub far: Hsla,
    pub tab: Hsla,
}

impl Global for StackTones {}

/// A notification action's ink: the accent, lifted toward white on the dark theme's snackbar.
pub fn snackbar_action(cx: &App) -> Hsla {
    let accent = cx.theme().primary;
    if cx.theme().mode.is_dark() { oklab_lerp(accent, white(), 0.35) } else { accent }
}

/// Every menu as the JVM app draws Material 3's `DropdownMenu` (androidx material3 1.4 `Menu.kt`,
/// `MenuTokens`, `ListTokens`) with its theme and `MoreMenuItem` / `MoreMenuDivider`.
fn menu_style(palette: &Palette, accent: Hsla) -> PopupMenuStyle {
    PopupMenuStyle {
        background: Some(palette.surface_dim),
        radius: Some(px(4.)),
        // Elevation level 2 (3dp), as Material's own CSS spells it; gpui's blur is CSS's halved.
        shadow: Some(vec![
            BoxShadow::new(px(0.), px(1.), black().opacity(0.3)).blur_radius(px(1.)),
            BoxShadow::new(px(0.), px(2.), black().opacity(0.15)).blur_radius(px(3.)).spread_radius(px(2.)),
        ]),
        offset: Some(px(0.)),
        padding_x: Some(px(0.)),
        padding_y: Some(px(8.)),
        item_gap: Some(px(0.)),
        min_width: Some(px(112.)),
        max_width: Some(px(280.)),
        item_height: Some(px(48.)),
        item_padding_x: Some(px(12.)),
        item_radius: Some(px(0.)),
        highlight: Some(accent.opacity(HOVER_ALPHA)),
        text_size: Some(px(14.)),
        line_height: Some(px(20.)),
        font_weight: Some(FontWeight::MEDIUM),
        disabled_color: Some(palette.ink.opacity(0.38)),
        icon_size: Some(px(20.)),
        icon_color: Some(palette.ink_muted),
        icon_slot: Some(px(24.)),
        icon_gap: Some(px(12.)),
        trailing_gap: Some(px(12.)),
        trailing_slot: Some(px(24.)),
        check_side: Some(Side::Right),
        check_size: Some(px(24.)),
        check_color: Some(accent),
        check_visible: None,
        // Compose's DropdownMenu opens at its top whatever is selected.
        scroll_to_checked: Some(false),
        checked_color: None,
        checked_weight: None,
        submenu_icon_size: Some(px(18.)),
        submenu_icon_color: Some(palette.ink_secondary),
        detail_text_size: Some(px(13.)),
        detail_weight: Some(FontWeight::NORMAL),
        detail_color: Some(palette.ink_secondary),
        detail_max_width: Some(px(96.)),
        separator_color: Some(palette.stack_near),
        separator_thickness: Some(px(1.)),
        separator_margin_y: Some(px(4.)),
        // `MenuGroupLabel`.
        label_text_size: Some(px(11.)),
        label_line_height: Some(px(13.)),
        label_weight: Some(FontWeight::SEMIBOLD),
        label_color: Some(palette.ink_secondary),
        label_padding_x: Some(px(16.)),
        label_padding_y: Some(px(8.)),
    }
}

/// A picker's menu whose current choice reads in the accent, the others in regular weight (the JVM
/// app's quality, rotation and audio-track menus).
pub fn accent_choice_menu(menu: PopupMenu, cx: &App) -> PopupMenu {
    let accent = cx.theme().primary;
    menu.restyle(|style| {
        style.font_weight = Some(FontWeight::NORMAL);
        style.checked_color = Some(accent);
        style.checked_weight = Some(FontWeight::SEMIBOLD);
    })
}

/// A dropdown field's menu (the JVM app's `DropdownField` / `ChoiceMenuItems`): on the page's own
/// ground, with a smaller check.
pub fn field_menu(menu: PopupMenu, cx: &App) -> PopupMenu {
    let ground = cx.theme().background;
    menu.restyle(|style| {
        style.background = Some(ground);
        style.check_size = Some(px(18.));
    })
}

/// The JVM app's `CompactSwitch`: Material 3's switch drawn at 0.8 scale in its full 52 × 32 slot.
/// It only draws the state; the row around it is the control.
pub fn compact_switch(checked: bool, cx: &App) -> Div {
    const SCALE: f32 = 0.8;
    let theme = cx.theme();
    let (track_width, track_height) = (52. * SCALE, 32. * SCALE);
    let outline = 2. * SCALE;
    let handle = if checked { 24. } else { 16. } * SCALE;
    let handle_center = if checked { track_width - 16. * SCALE } else { 16. * SCALE };
    let (track, border, handle_color) = if checked {
        (theme.primary, theme.primary, theme.primary_foreground)
    } else {
        (theme.muted, theme.input, theme.input)
    };
    div().w(px(52.)).h(px(32.)).flex_shrink_0().flex().items_center().justify_center().child(
        div()
            .w(px(track_width))
            .h(px(track_height))
            .flex()
            .items_center()
            .rounded_full()
            .bg(track)
            .border(px(outline))
            .border_color(border)
            .child(
                div().ml(px(handle_center - handle / 2. - outline)).size(px(handle)).rounded_full().bg(handle_color),
            ),
    )
}

/// A sort menu (the JVM app's feed and Library sorts): the current order checked at the start.
pub fn sort_menu(menu: PopupMenu) -> PopupMenu {
    menu.restyle(|style| {
        style.check_side = Some(Side::Left);
        style.check_size = Some(px(18.));
    })
}

/// The JVM app's `SurfaceDim` / `InkMuted`: a card lifted off the page and its secondary text.
#[derive(Clone, Copy)]
pub struct CardTones {
    pub ground: Hsla,
    pub ink: Hsla,
}

impl Global for CardTones {}

/// The JVM app's `DesignPalette` grounds and inks (commonUi Theme.kt), per mode.
struct Palette {
    surface: Hsla,
    surface_dim: Hsla,
    surface_elevated: Hsla,
    settings_card: Hsla,
    placeholder: Hsla,
    stack_near: Hsla,
    stack_far: Hsla,
    stack_tab: Hsla,
    outline: Hsla,
    divider: Hsla,
    ink: Hsla,
    ink_muted: Hsla,
    ink_secondary: Hsla,
}

impl Palette {
    fn for_mode(dark: bool, amoled: bool) -> Self {
        let palette = if dark {
            Self {
                surface: rgb(0x272727).into(),
                surface_dim: rgb(0x313131).into(),
                surface_elevated: rgb(0x292929).into(),
                settings_card: rgb(0x333333).into(),
                placeholder: rgb(0x454545).into(),
                stack_near: rgb(0x454545).into(),
                stack_far: rgb(0x3d3d3d).into(),
                stack_tab: rgb(0x424242).into(),
                outline: rgb(0x5c5c5c).into(),
                divider: rgb(0x2a2a2a).into(),
                ink: rgb(0xe2e2e2).into(),
                ink_muted: rgb(0xc6c6c6).into(),
                ink_secondary: rgb(0x9a9a9a).into(),
            }
        } else {
            Self {
                surface: rgb(0xffffff).into(),
                surface_dim: rgb(0xfafafa).into(),
                surface_elevated: rgb(0xf5f5f5).into(),
                settings_card: rgb(0xf2f2f2).into(),
                placeholder: rgb(0xe3e3e3).into(),
                stack_near: rgb(0xececec).into(),
                stack_far: rgb(0xf3f3f3).into(),
                stack_tab: rgb(0xededed).into(),
                outline: rgb(0xcfcfcf).into(),
                divider: rgb(0xe6e6e6).into(),
                ink: rgb(0x333333).into(),
                ink_muted: rgb(0x555555).into(),
                ink_secondary: rgb(0x8a8a8a).into(),
            }
        };
        if !amoled {
            return palette;
        }
        let ground: Hsla = black();
        Self { surface: ground, surface_dim: ground, surface_elevated: ground, settings_card: ground, ..palette }
    }
}

/// Linux desktops' UI fonts, in the order GNOME and fontconfig fall back. gpui's system font there
/// is IBM Plex Sans, rarely installed, which leaves each glyph to a different fallback face and
/// breaks Vietnamese diacritics.
const LINUX_UI_FONTS: [&str; 5] = ["Adwaita Sans", "Cantarell", "Noto Sans", "Ubuntu Sans", "DejaVu Sans"];

fn linux_ui_font(cx: &App) -> Option<SharedString> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let installed = cx.text_system().all_font_names();
    LINUX_UI_FONTS.into_iter().find(|font| installed.iter().any(|name| name == font)).map(SharedString::from)
}

/// Writes a setting off the UI thread, then redraws every window so its readers see it.
pub fn save_setting(key: &'static str, value: String, cx: &mut App) {
    save_setting_then(key, value, cx, |_| {});
}

/// [`save_setting`], then `saved` once the store holds the value (readers that pull it, like the
/// player bundle, see the new one).
fn save_setting_then(key: &'static str, value: String, cx: &mut App, saved: impl FnOnce(&mut App) + 'static) {
    if key == crate::telemetry::CRASH_REPORTS_KEY {
        crate::telemetry::crash_reports_changed(&value);
    }
    let graph = cx.global::<AppGraph>();
    let (settings, log) = (graph.settings.clone(), graph.log.fork("settings"));
    settings.stage_raw(key, value);
    let write = graph.tokio.spawn_blocking(move || settings.commit(key));
    cx.spawn(async move |cx| {
        match write.await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => log.warn(&format!("R93000 setting {key} not saved"), Some(error.as_ref())),
            Err(error) => log.warn(&format!("R93000 setting {key} not saved"), Some(&error)),
        }
        cx.update(|cx| {
            if key == SPONSOR_BLOCK_KEY {
                crate::sponsor_block::setting_changed(cx);
            }
            saved(cx);
            cx.refresh_windows();
        });
    })
    .detach();
}

/// The languages the picker offers (JVM `UiLanguages`): tag and the language's own name. A tag
/// doubles as YouTube's hl, so it uses YouTube's codes (Hebrew `iw`, Chinese `zh-CN` / `zh-TW`).
const UI_LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("af", "Afrikaans"),
    ("az", "Azərbaycan"),
    ("id", "Bahasa Indonesia"),
    ("ms", "Bahasa Melayu"),
    ("ca", "Català"),
    ("cs", "Čeština"),
    ("de", "Deutsch"),
    ("et", "Eesti"),
    ("es", "Español"),
    ("eu", "Euskara"),
    ("fil", "Filipino"),
    ("fr", "Français"),
    ("hr", "Hrvatski"),
    ("sw", "Kiswahili"),
    ("hu", "Magyar"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("ro", "Română"),
    ("sk", "Slovenčina"),
    ("so", "Soomaali"),
    ("it", "Italiano"),
    ("vi", "Tiếng Việt"),
    ("tr", "Türkçe"),
    ("el", "Ελληνικά"),
    ("bg", "Български"),
    ("mk", "Македонски"),
    ("ru", "Русский"),
    ("sr", "Српски"),
    ("uk", "Українська"),
    ("hy", "Հայերեն"),
    ("iw", "עברית"),
    ("ar", "العربية"),
    ("fa", "فارسی"),
    ("ne", "नेपाली"),
    ("mr", "मराठी"),
    ("hi", "हिन्दी"),
    ("bn", "বাংলা"),
    ("gu", "ગુજરાતી"),
    ("ta", "தமிழ்"),
    ("kn", "ಕನ್ನಡ"),
    ("ml", "മലയാളം"),
    ("si", "සිංහල"),
    ("th", "ไทย"),
    ("ko", "한국어"),
    ("ja", "日本語"),
    ("zh-CN", "简体中文"),
    ("zh-TW", "繁體中文"),
];

/// JVM `uiLanguageFor`: a device locale tag onto a [`UI_LANGUAGES`] tag, else English.
fn ui_language_for(locale_tag: &str) -> &'static str {
    let normalized = locale_tag.replace('_', "-");
    let parts: Vec<&str> = normalized.split('-').filter(|part| !part.is_empty()).collect();
    let primary = parts.first().map(|part| part.to_lowercase()).unwrap_or_default();
    let language = match primary.as_str() {
        "he" => "iw".to_owned(),
        "in" => "id".to_owned(),
        "tl" => "fil".to_owned(),
        "zh" => {
            let traditional = parts.iter().skip(1).any(|part| {
                part.eq_ignore_ascii_case("Hant") || ["TW", "HK", "MO"].contains(&part.to_uppercase().as_str())
            });
            (if traditional { "zh-TW" } else { "zh-CN" }).to_owned()
        }
        _ => primary,
    };
    UI_LANGUAGES.iter().find(|(tag, _)| *tag == language).map_or("en", |(tag, _)| tag)
}

/// JVM `ensureUiLanguage(::defaultUiLanguageTag)`: a blank saved language is seeded from the OS
/// language and persisted, so the key is never blank for any reader (the engine's hl included).
fn ensure_ui_language(settings: &dyn SettingsStore) -> Result<String, ym_settings::SettingsError> {
    let held = settings.get_raw(LANGUAGE_KEY)?.unwrap_or_default();
    if !held.trim().is_empty() {
        return Ok(held);
    }
    let resolved = ui_language_for(&ym_i18n::system_locale_tag()).to_owned();
    settings.put_raw(LANGUAGE_KEY, resolved.clone())?;
    Ok(resolved)
}

/// Seeds the UI language when unset and shows the UI in it; before the engine starts.
pub fn apply_language(settings: &dyn SettingsStore) -> Result<(), ym_settings::SettingsError> {
    ym_i18n::set_locale(&ensure_ui_language(settings)?);
    Ok(())
}

/// Mirrors the layout for a right-to-left UI language.
pub fn apply_layout_direction(cx: &mut App) {
    cx.set_layout_direction(if ym_i18n::is_rtl() { LayoutDirection::Rtl } else { LayoutDirection::Ltr });
}

fn saved(settings: &dyn SettingsStore, key: &str) -> String {
    settings.get_raw(key).ok().flatten().unwrap_or_default()
}

/// The content locale changed: locale-shaped feeds refetch.
pub struct LocaleChanged;

pub struct SettingsView {
    playback: Entity<crate::playback::Playback>,
    /// The working region and the region menu, from the engine; None until the first answer.
    pub locales: Option<YtLocales>,
    pub locales_loading: bool,
    /// Bytes the player cache holds, read off the UI thread; 0 until the first answer.
    cache_used: i64,
    scroll: ScrollHandle,
    focus: FocusList,
    _ymix_changed: Subscription,
}

impl EventEmitter<LocaleChanged> for SettingsView {}

impl SettingsView {
    pub fn new(playback: Entity<crate::playback::Playback>, cx: &mut Context<Self>) -> Self {
        let scroll = ScrollHandle::new();
        let ymix_changed = cx.observe_global::<YmixServicesHandle>(|_, cx| {
            Self::follow_ymix(cx);
            cx.notify();
        });
        let mut view = Self {
            playback,
            locales: None,
            locales_loading: false,
            cache_used: 0,
            scroll: scroll.clone(),
            focus: FocusList::new(Some(scroll)),
            _ymix_changed: ymix_changed,
        };
        view.load_locales(cx);
        view.refresh_cache_used(None, cx);
        Self::follow_ymix(cx);
        view
    }

    /// Redraws with the account of ymix's current service and its answer whether ymix is on.
    fn follow_ymix(cx: &mut Context<Self>) {
        let Some(ymix) = crate::ymix_services::current(cx) else { return };
        crate::ymusic_account_dialog::follow(ymix.accounts.subscribe(), cx, |_, _, cx| cx.notify());
        crate::ymusic_account_dialog::follow(ymix.room.subscribe_enabled(), cx, |_, _, cx| cx.notify());
    }

    /// Applies a new cap first when `max_mb` is set (evicting down to it), then re-reads the
    /// player cache's size.
    fn refresh_cache_used(&mut self, max_mb: Option<i32>, cx: &mut Context<Self>) {
        let graph = cx.global::<AppGraph>();
        let Some(cache) = graph.player_cache.clone() else { return };
        let log = graph.log.fork("player-cache");
        let read = on_core(cx, async move {
            let result = tokio::task::spawn_blocking(move || {
                if let Some(max_mb) = max_mb {
                    crate::player_cache::apply_max_size(&cache, max_mb, &log);
                }
                let used = cache.blobs.total_size();
                if let Err(error) = &used {
                    log.warn("player cache size not read", Some(error));
                }
                used.ok()
            })
            .await;
            result.ok().flatten()
        });
        cx.spawn(async move |this, cx| {
            if let Some(Some(used)) = read.await {
                this.update(cx, |view, cx| {
                    view.cache_used = used;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn set_cache_max(&mut self, max_mb: i32, cx: &mut Context<Self>) {
        self.put(crate::player_cache::MAX_MB_KEY, max_mb.to_string(), cx);
        self.refresh_cache_used(Some(max_mb), cx);
    }

    fn load_locales(&mut self, cx: &mut Context<Self>) {
        self.locales_loading = true;
        let graph = cx.global::<AppGraph>();
        let (engine, log) = (graph.engine(), graph.log.fork("settings"));
        let load = on_core(cx, async move {
            let result = engine.locale_options(&log).await;
            if let Err(error) = &result {
                log.warn("locale options fetch failed", Some(error));
            }
            result
        });
        cx.spawn(async move |this, cx| {
            let result = load.await;
            this.update(cx, |view, cx| {
                view.locales_loading = false;
                if let Some(Ok(locales)) = result {
                    view.locales = Some(locales);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Tells the engine about a region pick (`Some`) or a language change (`None`), then re-asks for
    /// the menus (their labels follow the locale) and has the feeds refetch. A failed notify still
    /// refreshes, as the engine may have applied part of it.
    fn apply_locale(&mut self, gl: Option<String>, window: Option<AnyWindowHandle>, cx: &mut Context<Self>) {
        let graph = cx.global::<AppGraph>();
        let (engine, log) = (graph.engine(), graph.log.fork("settings"));
        let apply = on_core(cx, async move {
            let result = engine.apply_locale(gl.as_deref(), &log).await;
            if let Err(error) = &result {
                log.warn("applying the content locale failed", Some(error));
            }
            result
        });
        cx.spawn(async move |this, cx| {
            let result = apply.await;
            this.update(cx, |view, cx| {
                if let (Some(Err(error)), Some(window)) = (&result, window) {
                    let message = crate::feed::error_text(error);
                    window.update(cx, |_, window, cx| window.push_notification(message, cx)).ok();
                }
                view.load_locales(cx);
                cx.emit(LocaleChanged);
            })
            .ok();
        })
        .detach();
    }

    /// Debug: shows the last rows.
    pub fn scroll_to_end(&self) {
        self.scroll.scroll_to_bottom();
    }

    pub fn pick_region(&mut self, gl: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(locales) = &mut self.locales {
            locales.gl = gl.clone();
        }
        cx.notify();
        self.apply_locale(Some(gl), Some(window.window_handle()), cx);
    }

    fn put(&self, key: &'static str, value: String, cx: &mut Context<Self>) {
        if key == STABLE_VOLUME_KEY {
            let (playback, enabled) = (self.playback.clone(), value != "false");
            save_setting_then(key, value, cx, move |cx| {
                playback.update(cx, |playback, cx| playback.set_stable_volume(enabled, cx));
            });
        } else {
            save_setting(key, value, cx);
        }
        cx.notify();
    }

    fn set_theme(&mut self, choice: &'static str, cx: &mut Context<Self>) {
        let accent = saved(cx.global::<AppGraph>().settings.as_ref(), ACCENT_KEY);
        apply_theme(choice, &accent, cx);
        self.put(THEME_KEY, choice.to_owned(), cx);
    }

    fn set_accent(&mut self, hex: String, cx: &mut Context<Self>) {
        let theme = saved_theme(cx.global::<AppGraph>().settings.as_ref());
        apply_theme(&theme, &hex, cx);
        self.put(ACCENT_KEY, hex, cx);
    }

    fn set_language(&mut self, tag: String, window: &mut Window, cx: &mut Context<Self>) {
        ym_i18n::set_locale(&tag);
        apply_layout_direction(cx);
        // Saved before the notify: the engine re-reads the language from settings.
        let graph = cx.global::<AppGraph>();
        let (settings, log) = (graph.settings.clone(), graph.log.fork("settings"));
        settings.stage_raw(LANGUAGE_KEY, tag);
        let write = graph.tokio.spawn_blocking(move || settings.commit(LANGUAGE_KEY));
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            match write.await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => log.warn("R93001 UI language not saved", Some(error.as_ref())),
                Err(error) => log.warn("R93001 UI language not saved", Some(&error)),
            }
            this.update(cx, |view, cx| view.apply_locale(None, Some(handle), cx)).ok();
        })
        .detach();
        cx.refresh_windows();
    }

    fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pick = crate::downloads::pick_download_folder(window, cx);
        cx.spawn(async move |this, cx| {
            if pick.await.is_some() {
                this.update(cx, |_, cx| cx.notify()).ok();
            }
        })
        .detach();
    }
}

/// A header inset 32 (card margin + row padding) over a rounded card of borderless rows.
fn section(label: &'static str, rows: Vec<AnyElement>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    v_flex()
        .child(
            heading(label, 2, label).px_8().pt_6().pb_2().text_sm().font_semibold().text_color(theme.muted_foreground),
        )
        .child(v_flex().mx_4().rounded(px(12.)).bg(theme.secondary).overflow_hidden().children(rows))
}

fn row(title: impl Into<SharedString>, hint: Option<String>, control: impl IntoElement, cx: &App) -> AnyElement {
    row_body(title, hint, control, cx).into_any_element()
}

fn row_body(title: impl Into<SharedString>, hint: Option<String>, control: impl IntoElement, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .gap_4()
        .px_4()
        .py(px(14.))
        .items_center()
        .child(
            v_flex().flex_1().min_w_0().child(div().text_sm().child(title.into())).when_some(hint, |column, hint| {
                column.child(div().pt(px(2.)).text_xs().text_color(theme.muted_foreground).child(hint))
            }),
        )
        .child(div().flex_shrink_0().child(control))
}

/// A row that is one button: its ring, click target and spoken name are the whole row, with `value`
/// (what it is set to, or where it leads) at its end.
fn button_row(
    id: &'static str,
    title: impl Into<SharedString>,
    hint: Option<String>,
    value: impl IntoElement,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    Button::new(id).ghost().focus_ring(false).w_full().h_auto().px_4().py(px(14.)).rounded(px(0.)).child(
        h_flex()
            .w_full()
            .gap_4()
            .items_center()
            .child(
                v_flex().flex_1().min_w_0().items_start().child(div().text_sm().child(title.into())).when_some(
                    hint,
                    |column, hint| {
                        column.child(div().pt(px(2.)).text_xs().text_color(theme.muted_foreground).child(hint))
                    },
                ),
            )
            .child(div().flex_shrink_0().text_sm().child(value)),
    )
}

/// The end of a row that opens a panel or a page.
fn chevron(cx: &App) -> Icon {
    crate::action_icon::auto_mirrored(crate::assets::MaterialIcon::KeyboardArrowRight)
        .text_color(cx.theme().muted_foreground)
}

/// A control's spoken name: the row's title, then the value it shows.
fn spoken(title: &str, value: &str) -> String {
    if value.is_empty() || value == title { title.to_owned() } else { format!("{title}, {value}") }
}

pub(crate) fn language_name(tag: &str) -> String {
    let base = tag.split(['-', '_']).next().unwrap_or(tag);
    let name = match base {
        "en" => "English",
        "vi" => "Tiếng Việt",
        "es" => "Español",
        "pt" => "Português",
        "fr" => "Français",
        "de" => "Deutsch",
        "it" => "Italiano",
        "ru" => "Русский",
        "uk" => "Українська",
        "pl" => "Polski",
        "tr" => "Türkçe",
        "ar" => "العربية",
        "fa" => "فارسی",
        "hi" => "हिन्दी",
        "id" => "Bahasa Indonesia",
        "ms" => "Bahasa Melayu",
        "th" => "ไทย",
        "ja" => "日本語",
        "ko" => "한국어",
        "zh" => "中文",
        "nl" => "Nederlands",
        "sv" => "Svenska",
        "cs" => "Čeština",
        "ro" => "Română",
        "hu" => "Magyar",
        "el" => "Ελληνικά",
        "he" => "עברית",
        "bn" => "বাংলা",
        _ => return tag.to_owned(),
    };
    if tag.len() > base.len() { format!("{name} ({})", &tag[base.len() + 1..]) } else { name.to_owned() }
}

impl SettingsView {
    fn link_row(&self, index: usize, id: &'static str, title: &'static str, url: String, cx: &App) -> AnyElement {
        let link = crate::action_icon::auto_mirrored(crate::assets::MaterialIcon::OpenInNewOutlined)
            .text_color(cx.theme().muted_foreground);
        let button = button_row(id, title, None, link, cx)
            .accessibility_label(title)
            .tooltip(url.clone())
            .on_click(move |_, _, cx| cx.open_url(&url));
        self.wide(self.focus.row_button(index, button, cx))
    }

    fn wide(&self, stop: Div) -> AnyElement {
        stop.w_full().into_any_element()
    }

    fn toggle(
        &self,
        index: usize,
        key: &'static str,
        title: &'static str,
        hint: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let checked = saved(cx.global::<AppGraph>().settings.as_ref(), key) != "false";
        self.toggle_with(index, key, title, hint, checked, cx)
    }

    /// A row that is the switch: the whole row is the stop and the click target.
    fn toggle_with(
        &self,
        index: usize,
        key: &'static str,
        title: &'static str,
        hint: &'static str,
        checked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = row_body(title, Some(hint.to_owned()), compact_switch(checked, cx), cx)
            .id(SharedString::from(format!("{key}-row")))
            .role(Role::Switch)
            .aria_label(title)
            .aria_description(hint)
            .aria_toggled(if checked { Toggled::True } else { Toggled::False })
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.put(key, (!checked).to_string(), cx)));
        self.focus.item(index, body, cx).into_any_element()
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::shell::track_scroll(&self.scroll, cx);
        let graph = cx.global::<AppGraph>();
        let settings = graph.settings.clone();
        let theme_choice = saved_theme(settings.as_ref());
        let accent = saved(settings.as_ref(), ACCENT_KEY);
        let language = saved(settings.as_ref(), LANGUAGE_KEY);
        let show_fps = saved(settings.as_ref(), SHOW_FPS_KEY) == "true";
        let caption_look = CaptionLook::load(settings.as_ref());
        let folder: Option<PathBuf> = download_folder(settings.as_ref());
        let versions = format!(
            "{} · {} · {}",
            tf(Str::SettingsVersionsApp, &[&crate::graph::APP_VERSION_NAME, &crate::graph::APP_VERSION]),
            tf(Str::SettingsVersionsEngine, &[&graph.engines.backend_version()]),
            tf(Str::SettingsVersionsPlayer, &[&graph.player_source.embedded().1]),
        );
        let changelog_url = link(graph, "changelogUrl", CHANGELOG_URL);
        let source_url = link(graph, "sourceCodeUrl", SOURCE_CODE_URL);
        let terms_url = link(graph, "termsUrl", TERMS_URL);
        let can_update = graph.updates.is_some();
        let cache_saved = graph.player_cache.as_ref().map(|cache| cache.hit_bytes());
        let cache_max_mb = crate::player_cache::saved_max_mb(settings.as_ref());
        let ymix_services = crate::ymix_services::current(cx);
        let graph_accounts = ymix_services.as_ref().map(|ymix| ymix.accounts.clone());
        let ymusic_account_enabled = ymix_services.is_some_and(|ymix| ymix.room.enabled());

        let stops = Cell::new(0);
        let next = || stops.replace(stops.get() + 1);
        let theme_label = t(match theme_choice.as_str() {
            "light" => Str::SettingsThemeLight,
            "dark" => Str::SettingsThemeDark,
            "amoled" => Str::SettingsThemeAmoled,
            _ => Str::SettingsThemeSystem,
        });
        let entity = cx.entity().downgrade();
        let theme_stop = next();
        let theme_row = button_row("theme", t(Str::SettingsTheme), None, theme_label, cx)
            .accessibility_label(spoken(t(Str::SettingsTheme), theme_label))
            .track_focus(&self.focus.handle(theme_stop, cx))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                for (choice, label) in [
                    ("", Str::SettingsThemeSystem),
                    ("light", Str::SettingsThemeLight),
                    ("dark", Str::SettingsThemeDark),
                    ("amoled", Str::SettingsThemeAmoled),
                ] {
                    let view = entity.clone();
                    menu = menu.item(PopupMenuItem::new(t(label)).on_click(move |_, _, cx| {
                        view.update(cx, |view, cx| view.set_theme(choice, cx)).ok();
                    }));
                }
                menu
            });
        let theme_row = self.wide(self.focus.row(theme_stop, theme_row, cx));

        let entity = cx.entity().downgrade();
        let swatch = div().size(px(20.)).rounded_full().bg(accent_color(&accent));
        let accent_row = button_row("accent", t(Str::SettingsAccentColor), None, swatch, cx)
            .accessibility_label(t(Str::SettingsAccentColor))
            .on_click(move |_, window, cx| {
                let view = entity.clone();
                AccentPicker::open(
                    &accent,
                    move |hex, cx| {
                        view.update(cx, |view, cx| view.set_accent(hex, cx)).ok();
                    },
                    window,
                    cx,
                );
            });
        let accent_row = self.wide(self.focus.row_button(next(), accent_row, cx));

        let language_label = UI_LANGUAGES
            .iter()
            .find(|(tag, _)| *tag == language)
            .map_or(language.as_str(), |(_, name)| name)
            .to_owned();
        let entity = cx.entity().downgrade();
        let language_stop = next();
        let language_row = button_row("language", t(Str::SettingsLanguage), None, language_label.clone(), cx)
            .accessibility_label(spoken(t(Str::SettingsLanguage), &language_label))
            .track_focus(&self.focus.handle(language_stop, cx))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                menu = menu.scrollable(true).max_h(px(360.));
                for &(tag, name) in UI_LANGUAGES {
                    let view = entity.clone();
                    menu = menu.item(PopupMenuItem::new(name).on_click(move |_, window, cx| {
                        view.update(cx, |view, cx| view.set_language(tag.to_owned(), window, cx)).ok();
                    }));
                }
                menu
            });
        let language_row = self.wide(self.focus.row(language_stop, language_row, cx));

        let region_label = self
            .locales
            .as_ref()
            .map(|locales| {
                locales
                    .regions
                    .iter()
                    .find(|region| region.code.eq_ignore_ascii_case(&locales.gl))
                    .map(|region| region.label.clone())
                    .unwrap_or_else(|| locales.gl.clone())
            })
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| t(Str::SettingsContentRegion).to_owned());
        let region_row = button_row(
            "region",
            t(Str::SettingsContentRegion),
            Some(t(Str::SettingsContentLocaleHint).to_owned()),
            region_label.clone(),
            cx,
        )
        .accessibility_label(spoken(t(Str::SettingsContentRegion), &region_label))
        .busy(self.locales.is_none() && self.locales_loading)
        .on_click(cx.listener(|_, _, window, cx| RegionPicker::open(cx.entity(), window, cx)));
        let region_row = self.wide(self.focus.row_button(next(), region_row, cx));

        let appearance = vec![theme_row, accent_row, language_row];
        let content = vec![region_row];
        let speed_row =
            button_row("speed-pitch", t(Str::SoundSpeed), Some(t(Str::SettingsSpeedHint).to_owned()), chevron(cx), cx)
                .accessibility_label(t(Str::SoundSpeed))
                .on_click(cx.listener(|view, _, window, cx| {
                    crate::speed_pitch::SpeedPitchDialog::open(view.playback.clone(), window, cx)
                }));
        let equalizer_row =
            button_row("equalizer", t(Str::SoundEq), Some(t(Str::SettingsEqHint).to_owned()), chevron(cx), cx)
                .accessibility_label(t(Str::SoundEq))
                .on_click(cx.listener(|view, _, window, cx| {
                    crate::equalizer::EqualizerDialog::open(view.playback.clone(), window, cx)
                }));
        let caption_row = button_row(
            "caption-style",
            t(Str::SettingsCaptionStyle),
            Some(t(Str::SettingsCaptionStyleHint).to_owned()),
            crate::caption_style::sample(caption_look),
            cx,
        )
        .accessibility_label(t(Str::SettingsCaptionStyle))
        .on_click(|_, window, cx| CaptionStyleDialog::open(window, cx));
        let mut playback = vec![
            self.wide(self.focus.row_button(next(), speed_row, cx)),
            self.wide(self.focus.row_button(next(), equalizer_row, cx)),
            self.wide(self.focus.row_button(next(), caption_row, cx)),
            self.toggle(next(), SPONSOR_BLOCK_KEY, t(Str::SettingsSponsorBlock), t(Str::SettingsSponsorBlockHint), cx),
            self.toggle(next(), STABLE_VOLUME_KEY, t(Str::SettingsStableVolume), t(Str::SettingsStableVolumeHint), cx),
        ];
        if let Some(saved) = cache_saved {
            let summary = if cache_max_mb > 0 {
                tf(
                    Str::SettingsPlayerCacheSummary,
                    &[
                        &crate::player_cache::max_label(cache_max_mb),
                        &crate::player_cache::size_label(self.cache_used),
                        &crate::player_cache::size_label(saved),
                    ],
                )
            } else {
                t(Str::SettingsPlayerCacheOff).to_owned()
            };
            let entity = cx.entity().downgrade();
            let cache_stop = next();
            let cache_row = button_row(
                "player-cache",
                t(Str::SettingsPlayerCache),
                Some(summary.clone()),
                crate::player_cache::max_label(cache_max_mb),
                cx,
            )
            .accessibility_label(spoken(t(Str::SettingsPlayerCache), &summary))
            .track_focus(&self.focus.handle(cache_stop, cx))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                for max_mb in crate::player_cache::SIZE_CHOICES_MB {
                    let view = entity.clone();
                    menu = menu.item(
                        PopupMenuItem::new(crate::player_cache::max_label(max_mb))
                            .checked(max_mb == cache_max_mb)
                            .on_click(move |_, _, cx| {
                                view.update(cx, |view, cx| view.set_cache_max(max_mb, cx)).ok();
                            }),
                    );
                }
                menu
            });
            playback.push(self.wide(self.focus.row(cache_stop, cache_row, cx)));
        }
        let folder = folder
            .map(|folder| folder.display().to_string())
            .unwrap_or_else(|| t(Str::DownloadLocationNotSet).to_owned());
        let folder_row =
            button_row("download-folder", t(Str::MenuDownloadLocation), Some(folder.clone()), chevron(cx), cx)
                .accessibility_label(spoken(t(Str::MenuDownloadLocation), &folder))
                .on_click(cx.listener(|view, _, window, cx| view.choose_folder(window, cx)));
        let quick_preset = crate::quick_download::saved_preset(cx).label();
        let quick_row = button_row("quick-download", t(Str::SettingsQuickDownload), None, quick_preset.clone(), cx)
            .accessibility_label(spoken(t(Str::SettingsQuickDownload), &quick_preset))
            .on_click(|_, window, cx| crate::quick_download::QuickPresetEditor::open(window, cx));
        let downloads = vec![
            self.wide(self.focus.row_button(next(), folder_row, cx)),
            self.wide(self.focus.row_button(next(), quick_row, cx)),
        ];

        let ymix = graph_accounts.filter(|_| ymusic_account_enabled).map(|accounts| {
            let status = match accounts.state() {
                ym_ymusic_account::YmusicAccountState::SignedIn(account) => {
                    tf(Str::YmusicAccountRowSignedIn, &[&account.nickname])
                }
                ym_ymusic_account::YmusicAccountState::SignedOut => t(Str::YmusicAccountRowSignedOut).to_owned(),
            };
            let account_row =
                button_row("ymusic-account", t(Str::YmusicAccountTitle), Some(status.clone()), chevron(cx), cx)
                    .accessibility_label(spoken(t(Str::YmusicAccountTitle), &status))
                    .on_click(move |_, window, cx| {
                        crate::ymusic_account_dialog::YmusicAccountDialog::open(
                            accounts.clone(),
                            None,
                            false,
                            window,
                            cx,
                        );
                    });
            vec![self.wide(self.focus.row_button(next(), account_row, cx))]
        });

        let privacy = vec![
            self.toggle(next(), CRASH_REPORTS_KEY, t(Str::SettingsCrashReports), t(Str::SettingsCrashReportsHint), cx),
            self.toggle(next(), STATS_KEY, t(Str::SettingsStats), t(Str::SettingsStatsHint), cx),
        ];
        let mut about = vec![row(t(Str::SettingsVersions), Some(versions), div(), cx)];
        // Installing still waits for a tap.
        if can_update {
            about.push(self.toggle(
                next(),
                AUTO_UPDATE_KEY,
                t(Str::SettingsAutoUpdate),
                t(Str::SettingsAutoUpdateHint),
                cx,
            ));
        }
        about.extend([
            self.link_row(next(), "changelog", t(Str::SettingsChangelog), changelog_url, cx),
            self.link_row(next(), "source", t(Str::SettingsSourceCode), source_url, cx),
            self.link_row(next(), "terms", t(Str::SettingsTerms), terms_url, cx),
            self.wide(
                self.focus.row_button(
                    next(),
                    button_row("licenses", t(Str::SettingsLicenses), None, chevron(cx), cx)
                        .accessibility_label(t(Str::SettingsLicenses))
                        .on_click(|_, window, cx| Licenses::open(window, cx)),
                    cx,
                ),
            ),
        ]);
        let debug = vec![self.toggle_with(
            next(),
            SHOW_FPS_KEY,
            t(Str::SettingsShowFps),
            t(Str::SettingsShowFpsHint),
            show_fps,
            cx,
        )];
        let content = v_flex()
            .w_full()
            .pb_6()
            .child(section(t(Str::SettingsSectionAppearance), appearance, cx))
            .child(section(t(Str::SettingsSectionContent), content, cx))
            .child(section(t(Str::SettingsSectionPlayback), playback, cx))
            .child(section(t(Str::SettingsSectionDownloads), downloads, cx))
            .when_some(ymix, |content, ymix| content.child(section(t(Str::SettingsSectionYmix), ymix, cx)))
            .child(section(t(Str::SettingsSectionPrivacy), privacy, cx))
            .child(section(t(Str::SettingsSectionAbout), about, cx))
            .child(section(t(Str::SettingsDebug), debug, cx));
        let content = self.focus.container(content, 0..stops.get(), cx);

        div().id("settings-scroll").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(content)
    }
}
