//! Settings › Accounts (the JVM `SettingsAccounts.kt`): the YouTube account (opens Discover's Library; none in a
//! guest launch) and the ymusic account (its pages; hidden while the ymix service says ymix is off). Signed out, an
//! account's row offers Sign in. Link devices is the phone's: the desktop has no scanner.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, FocusableExt, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ym_i18n::{Str, t};
use ym_ymix::YmixBadge;
use ym_ymusic_account::YmusicAccountState;

use crate::a11y::FocusList;
use crate::account::AccountController;
use crate::assets::MaterialIcon;
use crate::graph::AppGraph;
use crate::settings_view::SettingsView;
use crate::spinner::Spinner;
use crate::ymix_badges::{badge_chip, badge_colors, badge_donor_name};
use crate::ymix_view::Tones;
use crate::youtube_thumbnails::thumb_request_sources;

const LEADING: f32 = 40.;
const MARK_CORNER: f32 = 10.;
const MARK_ICON: f32 = 26.;
const YOUTUBE_RED: u32 = 0xFF0000;

/// The YouTube account row was tapped signed in: Discover's Library tab, over whatever Discover had open.
pub struct OpenYouTubeAccount;

impl EventEmitter<OpenYouTubeAccount> for SettingsView {}

/// The Accounts group's rows; `None` without any (a guest launch while ymix is off).
pub(crate) fn accounts_rows(
    focus: &FocusList,
    next: &dyn Fn() -> usize,
    cx: &mut Context<SettingsView>,
) -> Option<Vec<AnyElement>> {
    let guest = cx.global::<AppGraph>().guest;
    let services = crate::ymix_services::current(cx).filter(|ymix| ymix.room.enabled());
    if guest && services.is_none() {
        return None;
    }
    let mut rows = Vec::new();
    if !guest {
        rows.push(youtube_account_row(focus, next, cx));
    }
    if let Some(services) = services {
        let tones = Tones::of(cx);
        let accounts = services.accounts.clone();
        let row = match accounts.state() {
            YmusicAccountState::SignedIn(account) => {
                let badge = services.room.me().and_then(|me| me.badge);
                let (fill, ink) = match badge {
                    Some(badge) => (badge_colors(badge, cx).ink, tones.surface),
                    None => (tones.accent, tones.on_accent),
                };
                AccountsRow {
                    leading: initial_avatar(Some(&account.nickname), fill, ink),
                    title: t(Str::YmusicAccountTitle),
                    subtitle: Some(account.nickname.clone()),
                    subtitle_end: badge,
                    detail: None,
                    trailing: None,
                }
            }
            YmusicAccountState::SignedOut => AccountsRow {
                leading: div()
                    .size_full()
                    .rounded_full()
                    .bg(tones.accent_soft)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(MaterialIcon::Person).size(px(24.)).text_color(tones.accent))
                    .into_any_element(),
                title: t(Str::YmusicAccountTitle),
                subtitle: Some(t(Str::YmusicAccountRowSignedOut).to_owned()),
                subtitle_end: None,
                detail: None,
                trailing: Some(Trailing::SignIn),
            },
        };
        let button = row.button("ymusic-account", cx).on_click(move |_, window, cx| {
            crate::ymusic_account_dialog::YmusicAccountDialog::open(accounts.clone(), None, false, window, cx);
        });
        rows.push(focus.row_button(next(), button, cx).w_full().into_any_element());
    }
    Some(rows)
}

fn youtube_account_row(focus: &FocusList, next: &dyn Fn() -> usize, cx: &mut Context<SettingsView>) -> AnyElement {
    let controller = AccountController::global(cx);
    let (ready, signed_in, account) = {
        let controller = controller.read(cx);
        (controller.profile_ready, controller.signed_in, controller.account.clone())
    };
    let title = t(Str::SettingsYoutubeAccount);
    if !ready {
        let row = AccountsRow {
            leading: youtube_mark(),
            title,
            subtitle: None,
            subtitle_end: None,
            detail: None,
            trailing: Some(Trailing::Busy),
        };
        return row.body(cx).px_4().py(px(14.)).into_any_element();
    }
    let button = if !signed_in {
        let row = AccountsRow {
            leading: youtube_mark(),
            title,
            subtitle: None,
            subtitle_end: None,
            detail: None,
            trailing: Some(Trailing::SignIn),
        };
        row.button("youtube-account", cx)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(crate::shortcuts::OpenSignIn), cx))
    } else {
        let name = account.as_ref().and_then(|account| account.name.clone());
        let fallback = initial_avatar(name.as_deref(), cx.theme().foreground, cx.theme().background);
        let leading = match account.as_ref().and_then(|account| thumb_request_sources(&account.thumbs)) {
            Some(request) => ym_image_loader::async_image::async_image_of(Some(request))
                .size_full()
                .rounded_full()
                .object_fit(ObjectFit::Cover)
                .placeholder(fallback)
                .into_any_element(),
            None => fallback,
        };
        let detail = account.as_ref().and_then(|account| account.email.clone().or_else(|| account.handle.clone()));
        let row = AccountsRow {
            leading,
            title,
            subtitle: name.filter(|name| !name.trim().is_empty()),
            subtitle_end: None,
            detail: detail.filter(|detail| !detail.trim().is_empty()),
            trailing: None,
        };
        row.button("youtube-account", cx).on_click(cx.listener(|_, _, _, cx| cx.emit(OpenYouTubeAccount)))
    };
    focus.row_button(next(), button, cx).w_full().into_any_element()
}

enum Trailing {
    Busy,
    /// Drawn inside the row's own tap area: it shows what a tap does, and is no target of its own.
    SignIn,
}

/// A row of the Accounts group (the JVM `AccountsRow`): a `leading` picture, `title` over `subtitle` (with the
/// `subtitle_end` badge after it) over `detail`, then `trailing`.
struct AccountsRow {
    leading: AnyElement,
    title: &'static str,
    subtitle: Option<String>,
    subtitle_end: Option<YmixBadge>,
    detail: Option<String>,
    trailing: Option<Trailing>,
}

impl AccountsRow {
    /// What the row reads as: its texts in order, the badge by its full name.
    fn spoken(&self) -> String {
        let trailing = matches!(self.trailing, Some(Trailing::SignIn)).then(|| t(Str::SigninButton));
        [
            Some(self.title),
            self.subtitle.as_deref(),
            self.subtitle_end.map(badge_donor_name),
            self.detail.as_deref(),
            trailing,
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
    }

    /// The row as one button: the whole row is the stop, the click target and the spoken name.
    fn button(self, id: &'static str, cx: &App) -> Button {
        let label = self.spoken();
        Button::new(id)
            .ghost()
            .focus_ring(false)
            .w_full()
            .h_auto()
            .px_4()
            .py(px(14.))
            .rounded(px(0.))
            .accessibility_label(label)
            .child(self.body(cx))
    }

    fn body(self, cx: &App) -> Div {
        let theme = cx.theme();
        let one_line = self.subtitle_end.is_some() || self.detail.is_some();
        let secondary = |text: Div| text.text_xs().text_color(theme.muted_foreground);
        let subtitle = self.subtitle.map(|subtitle| {
            h_flex()
                .max_w_full()
                .gap_2()
                .items_center()
                .child(
                    secondary(div().min_w_0())
                        .map(|text| if one_line { text.truncate() } else { text.line_clamp(2) })
                        .child(subtitle),
                )
                .when_some(self.subtitle_end, |row, badge| row.child(badge_chip("accounts-badge", badge, false, cx)))
        });
        h_flex()
            .w_full()
            .gap_4()
            .items_center()
            .child(div().size(px(LEADING)).flex_shrink_0().child(self.leading))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .items_start()
                    .gap(px(2.))
                    .child(div().text_sm().font_semibold().text_color(theme.foreground).child(self.title))
                    .children(subtitle)
                    .when_some(self.detail, |column, detail| {
                        column.child(secondary(div().max_w_full().truncate()).child(detail))
                    }),
            )
            .when_some(self.trailing, |row, trailing| {
                row.child(match trailing {
                    Trailing::Busy => div()
                        .flex_shrink_0()
                        .text_color(theme.primary)
                        .child(Spinner::new().with_size(px(18.)))
                        .into_any_element(),
                    Trailing::SignIn => sign_in_pill(cx).into_any_element(),
                })
            })
    }
}

fn sign_in_pill(cx: &App) -> Div {
    let accent = cx.theme().primary;
    div()
        .flex_shrink_0()
        .rounded_full()
        .border_1()
        .border_color(accent)
        .px_4()
        .py_2()
        .whitespace_nowrap()
        .text_size(px(13.))
        .font_semibold()
        .text_color(accent)
        .child(t(Str::SigninButton))
}

fn youtube_mark() -> AnyElement {
    div()
        .size_full()
        .rounded(px(MARK_CORNER))
        .bg(rgb(YOUTUBE_RED))
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(MaterialIcon::PlayArrow).size(px(MARK_ICON)).text_color(white()))
        .into_any_element()
}

fn initial_avatar(name: Option<&str>, fill: Hsla, ink: Hsla) -> AnyElement {
    let initial = name.and_then(|name| name.chars().next()).map(|first| first.to_uppercase().collect::<String>());
    div()
        .size_full()
        .rounded_full()
        .bg(fill)
        .flex()
        .items_center()
        .justify_center()
        .text_color(ink)
        .map(|disc| match initial {
            Some(initial) => disc.text_size(px(17.)).font_weight(FontWeight::EXTRA_BOLD).child(initial),
            None => disc.child(Icon::new(MaterialIcon::Person).size(px(24.))),
        })
        .into_any_element()
}
