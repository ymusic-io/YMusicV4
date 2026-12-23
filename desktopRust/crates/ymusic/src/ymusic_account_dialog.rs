//! The ymusic account pages (the JVM `YmusicAccountDialog`): the start page leading to create / sign in /
//! recover while signed out, the account and its settings while signed in, and, opened from a room, the
//! tickets with their history and the Play purchases. Settings shows them in a panel over the app
//! ([`YmusicAccountDialog`]); the ymix screen hosts them in its own place ([`YmusicAccountPages::in_screen`]).
//! A call the service guards with a captcha opens [`YmusicCaptchaDialog`] over them and continues once
//! solved.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::channel::mpsc;
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::input::{Input, InputContentType, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Icon, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tokio::runtime::Handle;
use tokio::sync::watch;
use ym_common::log::Logger;
use ym_i18n::{Plural, Str, plural, t, tf};
use ym_ymix::{
    YmixError, YmixMe, YmixPage, YmixProductGroup, YmixProductKind, YmixPurchaseEntry, YmixPurchaseState, YmixRoom,
    YmixStore, YmixTicketEntry, YmixTicketKind,
};
use ym_ymusic_account::{
    REFUSAL_PREFIX, YmusicAccount, YmusicAccountError, YmusicAccountState, YmusicAccounts,
    capture_unless_environmental, rules,
};

use crate::a11y::{FocusList, alert, announced, heading, label};
use crate::action_icon::{action_icon, auto_mirrored, sized_action_icon};
use crate::assets::MaterialIcon;
use crate::elevated_dialog::{ROW_HORIZONTAL, bar_spinner, button_bar, chrome, press, text_button, title_bar};
use crate::graph::{AppGraph, on_core};
use crate::lazy_rows::LazyRows;
use crate::mini_player::clock;
use crate::spinner::Spinner;
use crate::ymix_badges::{badge_chip, badge_colors, highlighted_label};
use crate::ymix_brand::{chip_text, ymix_mark_in};
use crate::ymix_station_parts::{CARD_CORNER, CHIP_ICON, THUMB_CORNER, station_card_ground};
use crate::ymusic_captcha_dialog::{CaptchaOutcome, YmusicCaptchaDialog};

/// Runs `future` on the core runtime from a view's task; `None` when the runtime is shutting down.
fn on_tokio<F>(tokio: &Handle, future: F) -> impl Future<Output = Option<F::Output>> + use<F>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let handle = tokio.spawn(future);
    async move { handle.await.ok() }
}

/// Runs `apply` on the view with every new value `receiver` sees, for as long as the view lives.
pub fn follow<T, V>(
    mut receiver: watch::Receiver<T>,
    cx: &mut Context<V>,
    apply: impl Fn(&mut V, T, &mut Context<V>) + 'static,
) where
    T: Clone + Send + Sync + 'static,
    V: 'static,
{
    let (sender, mut values) = mpsc::unbounded::<T>();
    let forward = on_core(cx, async move {
        while receiver.changed().await.is_ok() {
            let value = receiver.borrow_and_update().clone();
            if sender.unbounded_send(value).is_err() {
                return;
            }
        }
    });
    cx.background_executor().spawn(forward).detach();
    cx.spawn(async move |this, cx| {
        while let Some(value) = values.next().await {
            if this.update(cx, |view, cx| apply(view, value, cx)).is_err() {
                return;
            }
        }
    })
    .detach();
}

/// Sizes from the account design (ymix full flow, screens 3, 4, 10 and 11; the JVM `AccountMetrics`).
mod metrics {
    /// Below this window width the panel takes the whole window.
    pub const PANEL_FROM: f32 = 600.;
    pub const PANEL_WIDTH: f32 = 420.;
    pub const PANEL_HEIGHT: f32 = 780.;
    pub const PANEL_CORNER: f32 = 16.;
    /// In a screen: the pages keep a phone's width, centred, on a wide window.
    pub const SCREEN_MAX_WIDTH: f32 = 560.;
    pub const FIELD_HEIGHT: f32 = 52.;
    pub const FIELD_CORNER: f32 = 12.;
    pub const BUTTON_HEIGHT: f32 = 52.;
    pub const ROW_HEIGHT: f32 = 56.;
    pub const AVATAR: f32 = 56.;
    pub const ROW_ICON: f32 = 22.;
    pub const CODE_BOX_WIDTH: f32 = 46.;
    pub const CODE_BOX_HEIGHT: f32 = 56.;
    pub const STEP_HEIGHT: f32 = 4.;
    pub const HISTORY_ART: f32 = 40.;
    pub const HISTORY_AMOUNT: f32 = 40.;
    pub const PURCHASE_ROW_HEIGHT: f32 = 64.;
    /// Delete account stands well apart from the rows above it, so it is not hit by mistake.
    pub const DELETE_GAP: f32 = 100.;
    /// Off the spacing scale: the design's page inset and gaps.
    pub const PAGE_INSET: f32 = 24.;
    pub const ROW_INSET: f32 = 20.;
    pub const FORM_TOP: f32 = 28.;
    pub const FORM_GAP: f32 = 18.;
    pub const HIT: f32 = 44.;
    pub const CARD_CORNER: f32 = 14.;
    pub const NICKNAME_EDIT_ICON: f32 = 18.;
    pub const NICKNAME_EDIT_HIT: f32 = 36.;
    pub const NICKNAME_DIALOG_WIDTH: f32 = 420.;
    pub const PREMIUM_PLATE: f32 = 34.;
    pub const PREMIUM_ICON: f32 = 18.;
    pub const PILL_OUTLINE: f32 = 1.5;
    pub const BAR_PILL_HEIGHT: f32 = 36.;
    pub const START_MARK: f32 = 22.;
    pub const START_BOTTOM: f32 = 32.;
    /// The start page's picture: below this much free height it is left out.
    pub const PICTURE_MIN: f32 = 160.;
    pub const PICTURE_FADE_FROM: f32 = 0.45;
    pub const PICTURE_TOP: f32 = 8.;
    pub const PICTURE_INSET: f32 = 10.;
    pub const PICTURE_THUMB: f32 = 56.;
}

const CODE_LENGTH: usize = 6;
const RESEND_AFTER: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_secs(1);
const HISTORY_PREFETCH: usize = 5;
const HISTORY_ROW_ESTIMATE: f32 = 56.;
/// A line as tall as Compose sets a text with no line height of its own: the font's natural height.
const NATURAL_LINE: f32 = 1.2;

/// The palette inks the pages use, under the JVM `DesignColors` names.
#[derive(Clone, Copy)]
struct Tones {
    accent: Hsla,
    on_accent: Hsla,
    accent_soft: Hsla,
    warn_ink: Hsla,
    warn_soft: Hsla,
    error: Hsla,
    on_error: Hsla,
    ink_strong: Hsla,
    ink: Hsla,
    ink_muted: Hsla,
    ink_soft: Hsla,
    ink_secondary: Hsla,
    outline: Hsla,
    outline_soft: Hsla,
    divider: Hsla,
    surface: Hsla,
    settings_card: Hsla,
}

impl Tones {
    fn of(cx: &App) -> Self {
        let theme = cx.theme();
        let dark = theme.mode.is_dark();
        let hex =
            |dark_value: u32, light_value: u32| -> Hsla { rgb(if dark { dark_value } else { light_value }).into() };
        Self {
            accent: theme.primary,
            on_accent: theme.primary_foreground,
            accent_soft: theme.background.blend(theme.primary.opacity(if dark { 0.22 } else { 0.08 })),
            warn_ink: hex(0xF6C9A6, 0x6B2F0A),
            warn_soft: hex(0x3D261A, 0xFCEBDD),
            // Material 3's baseline error / onError, as the JVM pages take them from the color scheme.
            error: hex(0xF2B8B5, 0xB3261E),
            on_error: hex(0x601410, 0xFFFFFF),
            ink_strong: hex(0xEDEDED, 0x222222),
            ink: theme.foreground,
            ink_muted: hex(0xC6C6C6, 0x555555),
            ink_soft: hex(0xB2B2B2, 0x666666),
            ink_secondary: theme.muted_foreground,
            outline: theme.input,
            outline_soft: hex(0x525252, 0xD8D8D8),
            divider: theme.border,
            surface: theme.background,
            settings_card: theme.secondary,
        }
    }
}

/// What the account pages show of ymix when opened from a room (the JVM `AccountYmix`): the badge and
/// the tickets from `room`'s account, the store, and the history.
#[derive(Clone)]
pub struct AccountYmix {
    pub room: Arc<YmixRoom>,
    pub on_get_more: Option<OnGetMore>,
    pub store: Option<Arc<YmixStore>>,
}

pub type OnGetMore = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AccountPage {
    Start,
    SignIn,
    SignUp,
    Recover,
    Account,
    BindEmail,
    ChangePassword,
    Delete,
    TicketHistory,
    Purchases,
}

impl AccountPage {
    fn signed_in_only(self) -> bool {
        matches!(
            self,
            AccountPage::Account
                | AccountPage::BindEmail
                | AccountPage::ChangePassword
                | AccountPage::Delete
                | AccountPage::TicketHistory
                | AccountPage::Purchases
        )
    }
}

/// A solved sign-up captcha: the service lets it cover 3 sign-up calls within 10 minutes.
#[derive(Clone)]
struct SignUpToken {
    value: String,
    obtained: Instant,
    uses: u32,
}

impl SignUpToken {
    fn new(value: String) -> Self {
        Self { value, obtained: Instant::now(), uses: 0 }
    }

    fn usable(&self) -> bool {
        self.uses < 3 && self.obtained.elapsed() < Duration::from_secs(9 * 60)
    }
}

/// What a field holds, which decides how it reads and what typing may put in it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldKind {
    Text,
    Nickname,
    Username,
    Email,
    Password,
    Code,
}

/// An account history read a page at a time (the JVM `HistoryPager`).
struct HistoryPager<T> {
    items: Vec<T>,
    loading: bool,
    error: Option<String>,
    done: bool,
    next: Option<String>,
    task: Option<Task<()>>,
}

impl<T> HistoryPager<T> {
    fn new() -> Self {
        Self { items: Vec::new(), loading: false, error: None, done: false, next: None, task: None }
    }

    fn ready(&self) -> bool {
        !self.loading && !self.done
    }
}

/// One page's state: dropped with the page, as the JVM page's remembered state and coroutine scope.
struct PageForm {
    fields: Vec<Entity<InputState>>,
    /// Per field: a password shown in clear.
    shown: Vec<bool>,
    error: Option<String>,
    busy: bool,
    /// Recover: the code went out. Bind email: the code is asked for.
    code_stage: bool,
    sign_up_token: Option<SignUpToken>,
    /// Sign up: the name the service said is taken, marked until it changes.
    taken_name: Option<String>,
    /// Sign up: the nickname the service refused and its reason, marked until it changes.
    nickname_refusal: Option<(String, String)>,
    /// Account: a moderator's nickname reset has opened Edit nickname once.
    reset_prompted: bool,
    /// Bind email: when the code last went out; `None` lets it be sent again at once.
    sent_at: Option<Instant>,
    /// The first field's starting text, put in when the inputs are built.
    prefill: Option<String>,
    /// The field to focus; on the start page, which has none, its first button.
    focus_pending: Option<usize>,
    tickets: Option<HistoryPager<YmixTicketEntry>>,
    purchases: Option<HistoryPager<YmixPurchaseEntry>>,
    task: Option<Task<()>>,
    /// Account: re-reading the account as the page opens.
    refresh: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl PageForm {
    fn new(page: AccountPage, state: &YmusicAccountState) -> Self {
        let prefill = match (state, page) {
            (YmusicAccountState::SignedIn(account), AccountPage::BindEmail) => {
                account.pending_email.clone().or_else(|| account.email.clone())
            }
            _ => None,
        };
        let code_stage = matches!((state, page), (YmusicAccountState::SignedIn(account), AccountPage::BindEmail) if account.pending_email.is_some());
        let kinds = page_fields(page);
        let focuses = !kinds.is_empty() || page == AccountPage::Start;
        Self {
            fields: Vec::new(),
            shown: vec![false; kinds.len()],
            error: None,
            busy: false,
            code_stage,
            sign_up_token: None,
            taken_name: None,
            nickname_refusal: None,
            reset_prompted: false,
            sent_at: None,
            prefill,
            focus_pending: focuses.then_some(if code_stage { BIND_CODE } else { 0 }),
            tickets: (page == AccountPage::TicketHistory).then(HistoryPager::new),
            purchases: (page == AccountPage::Purchases).then(HistoryPager::new),
            task: None,
            refresh: None,
            _subscriptions: Vec::new(),
        }
    }

    fn value(&self, field: usize, cx: &App) -> String {
        self.fields.get(field).map(|input| input.read(cx).value().to_string()).unwrap_or_default()
    }
}

const SIGN_IN_LOGIN: usize = 0;
const SIGN_IN_PASSWORD: usize = 1;
const SIGN_UP_NICKNAME: usize = 0;
const SIGN_UP_USERNAME: usize = 1;
const SIGN_UP_PASSWORD: usize = 2;
const SIGN_UP_CONFIRM: usize = 3;
const SIGN_UP_EMAIL: usize = 4;
const RECOVER_LOGIN: usize = 0;
const RECOVER_CODE: usize = 1;
const RECOVER_PASSWORD: usize = 2;
const BIND_EMAIL: usize = 0;
const BIND_CODE: usize = 1;
const CHANGE_CURRENT: usize = 0;
const CHANGE_NEXT: usize = 1;
const DELETE_PASSWORD: usize = 0;
const NICKNAME_REFUSAL: &str = "nickname_";
/// The focus stop of every page's back arrow; a page's own count from the next one.
const BACK_STOP: usize = 0;
const START_SIGN_UP_STOP: usize = BACK_STOP + 1;

fn page_fields(page: AccountPage) -> &'static [FieldKind] {
    match page {
        AccountPage::SignIn => &[FieldKind::Text, FieldKind::Password],
        AccountPage::SignUp => {
            &[FieldKind::Nickname, FieldKind::Username, FieldKind::Password, FieldKind::Password, FieldKind::Email]
        }
        AccountPage::Recover => &[FieldKind::Text, FieldKind::Code, FieldKind::Password],
        AccountPage::BindEmail => &[FieldKind::Email, FieldKind::Code],
        AccountPage::ChangePassword => &[FieldKind::Password, FieldKind::Password],
        AccountPage::Delete => &[FieldKind::Password],
        AccountPage::Start | AccountPage::Account | AccountPage::TicketHistory | AccountPage::Purchases => &[],
    }
}

/// A failure for the user: a refusal reason as its own sentence, otherwise network / "Something went
/// wrong (R…)".
pub fn account_error_text(error: &YmusicAccountError) -> String {
    let code = error.code().unwrap_or_else(|| "R97001".to_owned());
    match code.strip_prefix(REFUSAL_PREFIX).and_then(refusal_text) {
        Some(text) => t(text).to_owned(),
        None if code == "network" => t(Str::ErrorNetwork).to_owned(),
        None => tf(Str::ErrorGeneric, &[&code]),
    }
}

fn refusal_text(reason: &str) -> Option<Str> {
    Some(match reason {
        "invalid_username" => Str::YmusicAccountErrorInvalidUsername,
        "reserved_username" => Str::YmusicAccountErrorReservedUsername,
        "invalid_email" => Str::YmusicAccountErrorInvalidEmail,
        "username_taken" => Str::YmusicAccountErrorUsernameTaken,
        "nickname_length" => Str::YmusicAccountErrorNicknameLength,
        "nickname_characters" => Str::YmusicAccountErrorNicknameCharacters,
        "nickname_taken" => Str::YmusicAccountErrorNicknameTaken,
        "nickname_not_allowed" => Str::YmusicAccountErrorNicknameNotAllowed,
        "bad_credentials" => Str::YmusicAccountErrorBadCredentials,
        "too_many" => Str::YmusicAccountErrorTooMany,
        "too_soon" => Str::YmusicAccountErrorTooSoon,
        "code_wrong" => Str::YmusicAccountErrorCodeWrong,
        "code_expired" => Str::YmusicAccountErrorCodeExpired,
        "email_taken" => Str::YmusicAccountErrorEmailTaken,
        "mail_unavailable" | "mail_failed" => Str::YmusicAccountErrorMail,
        "unauthorized" => Str::YmusicAccountErrorSignedOut,
        _ => return None,
    })
}

/// Where the pages are shown, which decides what dismissing them does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Host {
    /// Settings: a panel over the app; dismissing closes it.
    Dialog,
    /// The ymix screen's own place: each page's back arrow and title take the app bar; dismissing tells
    /// the screen ([`AccountPagesEvent::Dismiss`]).
    Screen,
}

/// What the pages ask of the screen hosting them.
pub enum AccountPagesEvent {
    Dismiss,
}

/// The ymusic account as pages (the JVM `YmusicAccountPages`).
pub struct YmusicAccountPages {
    accounts: Arc<YmusicAccounts>,
    log: Logger,
    tokio: Handle,
    host: Host,
    start_on_email: bool,
    ymix: Option<AccountYmix>,
    /// Opened signed out to sign in for what the opener does next (a vote), the pages close once signed in
    /// instead of going on to the account (the JVM `closeOnSignIn`).
    close_on_sign_in: bool,
    opened_signed_out: bool,
    /// The account last signed in: on show from signing out until the pages have closed.
    last_account: Option<YmusicAccount>,
    leaving: bool,
    page: AccountPage,
    form: PageForm,
    notice: Option<Str>,
    scroll: ScrollHandle,
    history_rows: LazyRows,
    /// The history list's rows as last rendered.
    history_count: Cell<usize>,
    focus: FocusList,
    _tick: Option<Task<()>>,
    _remote_play: Subscription,
}

impl EventEmitter<AccountPagesEvent> for YmusicAccountPages {}

impl YmusicAccountPages {
    fn new(
        accounts: Arc<YmusicAccounts>,
        host: Host,
        start_on_email: bool,
        ymix: Option<AccountYmix>,
        close_on_sign_in: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let graph = cx.global::<AppGraph>();
        let (log, tokio) = (graph.log.fork("ymusic-account"), graph.tokio.clone());
        follow(accounts.subscribe(), cx, |_: &mut Self, _, cx| cx.notify());
        let tick = ymix.as_ref().map(|ymix| {
            follow(ymix.room.subscribe(), cx, |_: &mut Self, _, cx| cx.notify());
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            })
        });
        let remote_play = crate::remote_play::observe(cx);
        let state = accounts.state();
        let page = Self::first_of(&state, start_on_email);
        let scroll = ScrollHandle::new();
        let focus = match host {
            Host::Dialog => FocusList::modal(Some(scroll.clone()), cx),
            Host::Screen => FocusList::new(Some(scroll.clone())),
        };
        let mut pages = Self {
            accounts,
            log,
            tokio,
            host,
            start_on_email,
            ymix,
            close_on_sign_in,
            opened_signed_out: !matches!(state, YmusicAccountState::SignedIn(_)),
            last_account: None,
            leaving: false,
            page,
            form: PageForm::new(page, &state),
            notice: None,
            history_rows: LazyRows::new(scroll.clone(), HISTORY_ROW_ESTIMATE),
            history_count: Cell::new(0),
            scroll,
            focus,
            _tick: tick,
            _remote_play: remote_play,
        };
        pages.start_history(cx);
        pages.refresh_on_open(cx);
        pages
    }

    /// The pages in a screen's place, as Search opens in Discover (the JVM `YmusicAccountInScreen`):
    /// the screen renders the entity in place of its content and closes it on
    /// [`AccountPagesEvent::Dismiss`]; its back goes to [`Self::step_back`].
    pub fn in_screen(
        accounts: Arc<YmusicAccounts>,
        start_on_email: bool,
        ymix: Option<AccountYmix>,
        close_on_sign_in: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new(accounts, Host::Screen, start_on_email, ymix, close_on_sign_in, cx)
    }

    /// Debug builds: `YMUSIC_DEV_ROUTE`'s `…account:<page>` opens that page (`signin`, `signup`,
    /// `recover`, `email`, `password`, `delete`, `history`, `purchases`).
    pub fn dev_page(&mut self, name: &str, cx: &mut Context<Self>) {
        let page = match name {
            "signin" => AccountPage::SignIn,
            "signup" => AccountPage::SignUp,
            "recover" => AccountPage::Recover,
            "email" => AccountPage::BindEmail,
            "password" => AccountPage::ChangePassword,
            "delete" => AccountPage::Delete,
            "history" => AccountPage::TicketHistory,
            "purchases" => AccountPage::Purchases,
            _ => return,
        };
        self.go(page, cx);
    }

    fn first_of(state: &YmusicAccountState, start_on_email: bool) -> AccountPage {
        match state {
            YmusicAccountState::SignedOut => AccountPage::Start,
            YmusicAccountState::SignedIn(_) if start_on_email => AccountPage::BindEmail,
            YmusicAccountState::SignedIn(_) => AccountPage::Account,
        }
    }

    /// Read from the accounts, not the followed copy: a page that just signed in shows the account.
    fn signed_in(&self) -> Option<YmusicAccount> {
        match self.accounts.state() {
            YmusicAccountState::SignedIn(account) => Some(account),
            YmusicAccountState::SignedOut => None,
        }
    }

    /// Signed out (here or elsewhere) on a page of the account: the pages close, that page on show until they have.
    fn leave_signed_in_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.leaving && self.page.signed_in_only() && self.signed_in().is_none() {
            self.leaving = true;
            cx.defer_in(window, |pages, window, cx| pages.dismiss(window, cx));
        }
    }

    /// One step back through the pages (the JVM pages' `back`); false on the first page, where the
    /// host dismisses them.
    pub fn step_back(&mut self, cx: &mut Context<Self>) -> bool {
        let first = Self::first_of(&self.accounts.state(), self.start_on_email);
        let target = match self.page {
            page if page == first => None,
            AccountPage::SignIn | AccountPage::SignUp => Some(AccountPage::Start),
            AccountPage::Recover => Some(AccountPage::SignIn),
            AccountPage::BindEmail
            | AccountPage::ChangePassword
            | AccountPage::Delete
            | AccountPage::TicketHistory
            | AccountPage::Purchases => Some(AccountPage::Account),
            AccountPage::Start | AccountPage::Account => None,
        };
        match target {
            Some(page) => {
                self.go(page, cx);
                true
            }
            None => false,
        }
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.step_back(cx) {
            self.dismiss(window, cx);
        }
    }

    /// Opened signed out with `close_on_sign_in`, the pages go back to the opener once signed in (the JVM
    /// `signedInFromSignedOut`); otherwise on to the account.
    fn signed_in_from_signed_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        if self.close_on_sign_in && self.opened_signed_out {
            self.dismiss(window, cx);
        } else {
            self.go(AccountPage::Account, cx);
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.host {
            Host::Dialog => window.close_dialog(cx),
            Host::Screen => cx.emit(AccountPagesEvent::Dismiss),
        }
    }

    /// Builds the page's inputs on first render, where a window is at hand.
    fn ensure_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kinds = page_fields(self.page);
        if self.form.fields.len() == kinds.len() {
            return;
        }
        let prefill = self.form.prefill.take();
        for (index, kind) in kinds.iter().copied().enumerate() {
            let input = cx.new(|cx| {
                let state = InputState::new(window, cx).masked(kind == FieldKind::Password);
                match (&prefill, index) {
                    (Some(value), 0) => state.default_value(value.clone()),
                    _ => state,
                }
            });
            let subscription =
                cx.subscribe_in(&input, window, move |pages: &mut Self, input, event: &InputEvent, window, cx| {
                    match event {
                        InputEvent::Change => {
                            let raw = input.read(cx).value().to_string();
                            let cleaned = match kind {
                                FieldKind::Username => raw.to_lowercase(),
                                FieldKind::Code => raw.chars().filter(char::is_ascii_digit).take(CODE_LENGTH).collect(),
                                _ => raw.clone(),
                            };
                            if cleaned != raw {
                                input.update(cx, |input, cx| input.set_value(cleaned, window, cx));
                            }
                        }
                        InputEvent::PressEnter { .. } => pages.entered(index, window, cx),
                        _ => {}
                    }
                    cx.notify();
                });
            self.form.fields.push(input);
            self.form._subscriptions.push(subscription);
        }
    }

    /// Enter in `field`: on to the page's next field, or the page's action in its last (the JVM
    /// `fieldActions`).
    fn entered(&mut self, field: usize, window: &mut Window, cx: &mut Context<Self>) {
        match (self.page, field) {
            (AccountPage::SignIn, SIGN_IN_PASSWORD) => self.sign_in(window, cx),
            (AccountPage::SignUp, SIGN_UP_EMAIL) => self.sign_up(window, cx),
            (AccountPage::Recover, RECOVER_LOGIN) => self.send_recovery_code(window, cx),
            (AccountPage::Recover, RECOVER_PASSWORD) => self.recover(window, cx),
            (AccountPage::BindEmail, BIND_EMAIL) => self.bind_email(window, cx),
            (AccountPage::BindEmail, BIND_CODE) => self.verify_email(window, cx),
            (AccountPage::ChangePassword, CHANGE_NEXT) => self.change_password(window, cx),
            _ => {
                if let Some(next) = self.form.fields.get(field + 1) {
                    next.update(cx, |input, cx| input.focus(window, cx));
                }
            }
        }
    }

    fn go(&mut self, page: AccountPage, cx: &mut Context<Self>) {
        self.page = page;
        self.form = PageForm::new(page, &self.accounts.state());
        self.focus = match self.host {
            Host::Dialog => FocusList::modal(Some(self.scroll.clone()), cx),
            Host::Screen => FocusList::new(Some(self.scroll.clone())),
        };
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.history_rows = LazyRows::new(self.scroll.clone(), HISTORY_ROW_ESTIMATE);
        self.start_history(cx);
        self.refresh_on_open(cx);
        cx.notify();
    }

    /// The account page re-reads the account as it opens, so a nickname changed or reset elsewhere shows.
    fn refresh_on_open(&mut self, cx: &mut Context<Self>) {
        if self.page != AccountPage::Account || self.signed_in().is_none() {
            return;
        }
        let (accounts, log) = (self.accounts.clone(), self.log.clone());
        let call = on_tokio(&self.tokio, async move {
            if let Err(error) = accounts.refresh().await {
                log.warn("ymusic account: re-reading the account failed", Some(&error));
            }
        });
        self.form.refresh = Some(cx.spawn(async move |_, _| {
            call.await;
        }));
    }

    fn edit_nickname(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = self.signed_in() else { return };
        NicknameDialog::open(self.accounts.clone(), account, self.log.clone(), self.tokio.clone(), window, cx);
    }

    /// Logs a failure that is not a refusal where it was caught and words it for the page.
    fn failed(&mut self, what: &str, error: &YmusicAccountError, cx: &mut Context<Self>) {
        if error.refusal().is_none() {
            capture_unless_environmental(&self.log, error, &format!("ymusic account: {what} failed"));
        }
        self.form.error = Some(account_error_text(error));
        self.form.busy = false;
        cx.notify();
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.form.busy = true;
        self.form.error = None;
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.form.busy = false;
        cx.notify();
    }

    /// The captcha rounds ran out without the call going through.
    fn not_verified(&mut self, cx: &mut Context<Self>) {
        self.form.error = Some(t(Str::YmusicAccountErrorNotVerified).to_owned());
        self.stop(cx);
    }

    fn sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let login = self.form.value(SIGN_IN_LOGIN, cx);
        let password = self.form.value(SIGN_IN_PASSWORD, cx);
        if login.trim().is_empty() || password.is_empty() || self.form.busy {
            return;
        }
        self.start(cx);
        let (accounts, tokio) = (self.accounts.clone(), self.tokio.clone());
        let login = login.trim().to_lowercase();
        self.form.task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut captcha_token: Option<String> = None;
            for _ in 0..3 {
                let (accounts, login, password, token) =
                    (accounts.clone(), login.clone(), password.clone(), captcha_token.clone());
                let attempt =
                    on_tokio(&tokio, async move { accounts.log_in(&login, &password, token.as_deref()).await });
                let Some(result) = attempt.await else { return };
                match result {
                    Ok(()) => {
                        this.update_in(cx, |pages, window, cx| pages.signed_in_from_signed_out(window, cx)).ok();
                        return;
                    }
                    Err(YmusicAccountError::CaptchaRequired(ticket)) => {
                        captcha_token = match solve_captcha(&this, cx, ticket).await {
                            CaptchaOutcome::Passed(token) => Some(token),
                            CaptchaOutcome::Renew => None,
                            CaptchaOutcome::Cancelled => {
                                this.update(cx, |pages, cx| pages.stop(cx)).ok();
                                return;
                            }
                        };
                    }
                    Err(error) => {
                        this.update(cx, |pages, cx| pages.failed("sign-in", &error, cx)).ok();
                        return;
                    }
                }
            }
            this.update(cx, |pages, cx| pages.not_verified(cx)).ok();
        }));
    }

    /// Sign up's fields as typed, checked by the service's own rules (of the nickname only its length): the
    /// nickname's and the name's problems, whether the password, its confirmation and the email pass. A refused
    /// nickname stays marked until it changes.
    fn sign_up_check(&self, cx: &App) -> SignUpCheck {
        let typed_nickname = self.form.value(SIGN_UP_NICKNAME, cx);
        let nickname = rules::normalize_nickname(&typed_nickname);
        let nickname_ok = rules::nickname_length_ok(&typed_nickname);
        let nickname_problem = match &self.form.nickname_refusal {
            Some((refused, reason)) if *refused == nickname => refusal_text(reason),
            _ if !nickname.is_empty() && !nickname_ok => Some(Str::YmusicAccountErrorNicknameLength),
            _ => None,
        };
        let name = self.form.value(SIGN_UP_USERNAME, cx).trim().to_lowercase();
        let password = self.form.value(SIGN_UP_PASSWORD, cx);
        let confirm = self.form.value(SIGN_UP_CONFIRM, cx);
        let email = self.form.value(SIGN_UP_EMAIL, cx);
        let address = Some(email.trim().to_owned()).filter(|address| !address.is_empty());
        let name_problem = if self.form.taken_name.as_deref() == Some(name.as_str()) {
            Some(Str::YmusicAccountErrorUsernameTaken)
        } else {
            rules::username_problem(&name).and_then(refusal_text)
        };
        let password_ok = rules::password_acceptable(&password, Some(name.as_str()).filter(|name| !name.is_empty()));
        let email_ok = address.as_deref().is_none_or(|address| rules::normalize_email(address).is_some());
        let valid = nickname_ok
            && nickname_problem.is_none()
            && !name.is_empty()
            && name_problem.is_none()
            && password_ok
            && confirm == password
            && email_ok;
        SignUpCheck {
            nickname,
            nickname_problem,
            name,
            password,
            confirm,
            address,
            name_problem,
            password_ok,
            email_ok,
            valid,
        }
    }

    fn sign_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let check = self.sign_up_check(cx);
        if self.form.busy || !check.valid {
            return;
        }
        self.start(cx);
        let (accounts, tokio) = (self.accounts.clone(), self.tokio.clone());
        let SignUpCheck { nickname, name, password, address, .. } = check;
        let normalized = address.as_deref().and_then(rules::normalize_email);
        let kept = self.form.sign_up_token.clone().filter(SignUpToken::usable);
        let (requested, requested_nickname) = (name.clone(), nickname.clone());
        self.form.task = Some(cx.spawn_in(window, async move |this, cx| {
            let mut current = kept;
            for _ in 0..3 {
                if let Some(token) = &mut current {
                    token.uses += 1;
                }
                let kept = current.clone();
                this.update(cx, |pages, _| pages.form.sign_up_token = kept).ok();
                let token = current.as_ref().map(|token| token.value.clone());
                let (accounts, nickname, name, password, email) =
                    (accounts.clone(), nickname.clone(), name.clone(), password.clone(), normalized.clone());
                let call = on_tokio(&tokio, async move {
                    accounts.sign_up(&nickname, &name, &password, email.as_deref(), token.as_deref()).await
                });
                let Some(result) = call.await else { return };
                match result {
                    Ok(result) => {
                        this.update_in(cx, |pages, window, cx| {
                            if result.email_error.is_some() {
                                pages.notice = Some(Str::YmusicAccountSignedUpMailFailed);
                                pages.go(AccountPage::Account, cx);
                            } else {
                                pages.signed_in_from_signed_out(window, cx);
                            }
                        })
                        .ok();
                        return;
                    }
                    Err(YmusicAccountError::CaptchaRequired(ticket)) => {
                        current = match solve_captcha(&this, cx, ticket).await {
                            CaptchaOutcome::Passed(token) => Some(SignUpToken::new(token)),
                            CaptchaOutcome::Renew => None,
                            CaptchaOutcome::Cancelled => {
                                this.update(cx, |pages, cx| pages.stop(cx)).ok();
                                return;
                            }
                        };
                    }
                    Err(YmusicAccountError::Refusal(refusal)) if refusal.reason == "username_taken" => {
                        let taken = requested.clone();
                        this.update(cx, |pages, cx| {
                            pages.form.taken_name = Some(taken);
                            pages.stop(cx);
                        })
                        .ok();
                        return;
                    }
                    Err(YmusicAccountError::Refusal(refusal))
                        if refusal.reason.starts_with(NICKNAME_REFUSAL) && refusal_text(&refusal.reason).is_some() =>
                    {
                        let refused = (requested_nickname.clone(), refusal.reason);
                        this.update(cx, |pages, cx| {
                            pages.form.nickname_refusal = Some(refused);
                            pages.stop(cx);
                        })
                        .ok();
                        return;
                    }
                    Err(error) => {
                        this.update(cx, |pages, cx| pages.failed("sign-up", &error, cx)).ok();
                        return;
                    }
                }
            }
            let kept = current;
            this.update(cx, |pages, cx| {
                pages.form.sign_up_token = kept;
                pages.not_verified(cx);
            })
            .ok();
        }));
    }

    fn send_recovery_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let login = self.form.value(RECOVER_LOGIN, cx).trim().to_lowercase();
        if login.is_empty() || self.form.busy {
            return;
        }
        self.start(cx);
        let (accounts, tokio) = (self.accounts.clone(), self.tokio.clone());
        self.form.task = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(result) = on_tokio(&tokio, async move { accounts.recover(&login).await }).await else { return };
            this.update(cx, |pages, cx| match result {
                Ok(()) => {
                    pages.form.code_stage = true;
                    pages.form.focus_pending = Some(RECOVER_CODE);
                    pages.stop(cx);
                }
                Err(error) => pages.failed("recovery request", &error, cx),
            })
            .ok();
        }));
    }

    fn recover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.form.value(RECOVER_CODE, cx);
        let password = self.form.value(RECOVER_PASSWORD, cx);
        if self.form.busy || code.len() != CODE_LENGTH || password.is_empty() {
            return;
        }
        self.form.error = None;
        let login = self.form.value(RECOVER_LOGIN, cx).trim().to_lowercase();
        if !rules::password_acceptable(&password, rules::login_username(&login).as_deref()) {
            self.form.error = Some(t(Str::YmusicAccountErrorWeakPassword).to_owned());
            cx.notify();
            return;
        }
        self.start(cx);
        let (accounts, tokio) = (self.accounts.clone(), self.tokio.clone());
        self.form.task = Some(cx.spawn_in(window, async move |this, cx| {
            let call = on_tokio(&tokio, async move { accounts.recover_confirm(&login, &code, &password).await });
            let Some(result) = call.await else { return };
            this.update_in(cx, |pages, window, cx| match result {
                Ok(()) => pages.signed_in_from_signed_out(window, cx),
                Err(error) => pages.failed("recovery", &error, cx),
            })
            .ok();
        }));
    }

    fn bind_email(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let email = self.form.value(BIND_EMAIL, cx);
        if self.form.busy || email.trim().is_empty() {
            return;
        }
        let Some(address) = rules::normalize_email(&email) else {
            self.form.error = Some(t(Str::YmusicAccountErrorInvalidEmail).to_owned());
            cx.notify();
            return;
        };
        self.send_email_code(address, window, cx);
    }

    fn send_email_code(&mut self, address: String, window: &mut Window, cx: &mut Context<Self>) {
        self.start(cx);
        let (accounts, tokio) = (self.accounts.clone(), self.tokio.clone());
        self.form.task = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(result) = on_tokio(&tokio, async move { accounts.bind_email(&address).await }).await else {
                return;
            };
            this.update(cx, |pages, cx| match result {
                Ok(()) => {
                    pages.form.sent_at = Some(Instant::now());
                    pages.form.code_stage = true;
                    pages.form.focus_pending = Some(BIND_CODE);
                    pages.stop(cx);
                    pages.tick_resend(cx);
                }
                Err(error) => pages.failed("binding an email", &error, cx),
            })
            .ok();
        }));
    }

    fn resend_email_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.busy {
            return;
        }
        if let Some(address) = rules::normalize_email(&self.form.value(BIND_EMAIL, cx)) {
            self.send_email_code(address, window, cx);
        }
    }

    /// Redraws every second until the resend wait is over.
    fn tick_resend(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let waiting = this.update(cx, |pages, cx| {
                    cx.notify();
                    pages.resend_left().is_some()
                });
                if !waiting.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    fn resend_left(&self) -> Option<Duration> {
        let left = RESEND_AFTER.checked_sub(self.form.sent_at?.elapsed())?;
        (!left.is_zero()).then_some(left)
    }

    fn verify_email(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.form.value(BIND_CODE, cx);
        if self.form.busy || code.len() != CODE_LENGTH {
            return;
        }
        self.start(cx);
        let (accounts, tokio) = (self.accounts.clone(), self.tokio.clone());
        self.form.task = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(result) = on_tokio(&tokio, async move { accounts.verify_email(&code).await }).await else {
                return;
            };
            this.update(cx, |pages, cx| match result {
                Ok(()) => pages.go(AccountPage::Account, cx),
                Err(error) => pages.failed("verifying an email", &error, cx),
            })
            .ok();
        }));
    }

    fn change_email(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(code) = self.form.fields.get(BIND_CODE) {
            code.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.form.error = None;
        self.form.code_stage = false;
        self.form.focus_pending = Some(BIND_EMAIL);
        cx.notify();
    }

    fn change_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.form.value(CHANGE_CURRENT, cx);
        let next = self.form.value(CHANGE_NEXT, cx);
        if self.form.busy || current.is_empty() || next.is_empty() {
            return;
        }
        let username = self.signed_in().map(|account| account.username);
        if !rules::password_acceptable(&next, username.as_deref()) {
            self.form.error = Some(t(Str::YmusicAccountErrorWeakPassword).to_owned());
            cx.notify();
            return;
        }
        self.start(cx);
        let (accounts, tokio) = (self.accounts.clone(), self.tokio.clone());
        self.form.task = Some(cx.spawn_in(window, async move |this, cx| {
            let call = on_tokio(&tokio, async move { accounts.change_password(&current, &next).await });
            let Some(result) = call.await else { return };
            this.update(cx, |pages, cx| match result {
                Ok(()) => {
                    pages.notice = Some(Str::YmusicAccountPasswordChanged);
                    pages.go(AccountPage::Account, cx);
                }
                Err(error) => pages.failed("changing the password", &error, cx),
            })
            .ok();
        }));
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = self.form.value(DELETE_PASSWORD, cx);
        if self.form.busy || password.is_empty() {
            return;
        }
        self.start(cx);
        let (accounts, tokio) = (self.accounts.clone(), self.tokio.clone());
        self.form.task = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(result) = on_tokio(&tokio, async move { accounts.delete(&password).await }).await else { return };
            this.update_in(cx, |pages, window, cx| match result {
                Ok(()) => pages.leave_signed_in_pages(window, cx),
                Err(error) => pages.failed("deleting the account", &error, cx),
            })
            .ok();
        }));
    }

    fn sign_out(&mut self, cx: &mut Context<Self>) {
        let accounts = self.accounts.clone();
        cx.background_executor().spawn(on_core(cx, async move { accounts.log_out().await })).detach();
    }

    fn toggle_shown(&mut self, field: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = self.form.shown.get_mut(field) else { return };
        *shown = !*shown;
        let masked = !*shown;
        if let Some(input) = self.form.fields.get(field) {
            input.update(cx, |input, cx| input.set_masked(masked, window, cx));
        }
        cx.notify();
    }

    fn start_history(&mut self, cx: &mut Context<Self>) {
        self.load_tickets(cx);
        self.load_purchases(cx);
    }

    fn load_tickets(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.ymix.as_ref().and_then(|ymix| ymix.store.clone()) else { return };
        let Some(pager) = self.form.tickets.as_mut().filter(|pager| pager.ready()) else { return };
        pager.loading = true;
        pager.error = None;
        let before = pager.next.clone();
        let load = on_core(cx, async move { store.ticket_history(before.as_deref()).await });
        pager.task = Some(cx.spawn(async move |this, cx| {
            let Some(result) = load.await else { return };
            this.update(cx, |pages, cx| {
                let log = pages.log.clone();
                if let Some(pager) = pages.form.tickets.as_mut() {
                    settle(pager, result, &log, "ticket history");
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn load_purchases(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.ymix.as_ref().and_then(|ymix| ymix.store.clone()) else { return };
        let Some(pager) = self.form.purchases.as_mut().filter(|pager| pager.ready()) else { return };
        pager.loading = true;
        pager.error = None;
        let before = pager.next.clone();
        let load = on_core(cx, async move { store.purchases(before.as_deref()).await });
        pager.task = Some(cx.spawn(async move |this, cx| {
            let Some(result) = load.await else { return };
            this.update(cx, |pages, cx| {
                let log = pages.log.clone();
                if let Some(pager) = pages.form.purchases.as_mut() {
                    settle(pager, result, &log, "purchases");
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// A history page waits for its next page: none is loading, the last did not fail, more remain.
    fn history_waiting(&self) -> bool {
        let waiting = |ready: Option<(bool, bool)>| ready.is_some_and(|(ready, failed)| ready && !failed);
        self.ymix.as_ref().is_some_and(|ymix| ymix.store.is_some())
            && (waiting(self.form.tickets.as_ref().map(|pager| (pager.ready(), pager.error.is_some())))
                || waiting(self.form.purchases.as_ref().map(|pager| (pager.ready(), pager.error.is_some()))))
    }

    /// The list near its end asks for the next page (the JVM `HistoryList`'s prefetch).
    fn load_near_end(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(visible) = self.history_rows.visible_rows(window) else { return };
        if visible.end + HISTORY_PREFETCH >= self.history_count.get() {
            self.load_tickets(cx);
            self.load_purchases(cx);
        }
    }
}

/// Sign up's fields as typed, and what the rules say of them.
struct SignUpCheck {
    /// Normalized, as it is sent and shown.
    nickname: String,
    nickname_problem: Option<Str>,
    name: String,
    password: String,
    confirm: String,
    address: Option<String>,
    name_problem: Option<Str>,
    password_ok: bool,
    email_ok: bool,
    valid: bool,
}

fn settle<T>(pager: &mut HistoryPager<T>, result: Result<YmixPage<T>, YmixError>, log: &Logger, what: &str) {
    pager.loading = false;
    match result {
        Ok(page) => {
            pager.items.extend(page.items);
            pager.done = page.next.is_none();
            pager.next = page.next;
        }
        Err(error) => {
            if error.refusal().is_none() {
                crate::ymix_view::capture_unless_environmental(
                    log,
                    &error,
                    &format!("ymix: loading the {what} failed"),
                );
            }
            pager.error = Some(crate::ymix_view::ymix_error_text(&error, false));
        }
    }
}

/// Opens the slider check for a 428's `ticket` over the account pages and waits for how it ended.
async fn solve_captcha(
    this: &WeakEntity<YmusicAccountPages>,
    cx: &mut AsyncWindowContext,
    ticket: String,
) -> CaptchaOutcome {
    let Ok(answer) =
        this.update_in(cx, |pages, window, cx| YmusicCaptchaDialog::open(pages.accounts.clone(), ticket, window, cx))
    else {
        return CaptchaOutcome::Cancelled;
    };
    answer.await.unwrap_or(CaptchaOutcome::Cancelled)
}

/// Settings › ymix › ymusic account: the pages in a panel over the app (the JVM `AccountSheet`), the
/// whole window below [`metrics::PANEL_FROM`] wide. Back / Esc steps back through the pages.
pub struct YmusicAccountDialog;

impl YmusicAccountDialog {
    /// `ymix`: opened from a room (Now Playing's ranking), the pages show its tickets; `close_on_sign_in`:
    /// opened signed out, they close once signed in.
    pub fn open(
        accounts: Arc<YmusicAccounts>,
        ymix: Option<AccountYmix>,
        close_on_sign_in: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<YmusicAccountPages> {
        let view = cx.new(|cx| YmusicAccountPages::new(accounts, Host::Dialog, false, ymix, close_on_sign_in, cx));
        let pages = view.clone();
        window.open_dialog(cx, move |dialog, window, _| {
            let viewport = window.viewport_size();
            let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
            let compact = width < metrics::PANEL_FROM;
            let (panel_width, panel_height) = if compact {
                (width, height)
            } else {
                (metrics::PANEL_WIDTH, metrics::PANEL_HEIGHT.min(height * 0.92))
            };
            let back = view.clone();
            dialog
                .p_0()
                .gap_0()
                .border_0()
                .rounded(px(if compact { 0. } else { metrics::PANEL_CORNER }))
                .overflow_hidden()
                .close_button(false)
                .centered()
                .w(px(panel_width))
                .overlay_closable(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, _, cx| !back.update(cx, |pages, cx| pages.step_back(cx)))
                .child(div().w_full().h(px(panel_height)).child(view.clone()))
        });
        pages
    }
}

/// Edit nickname (PB-nickname-edit; the JVM `NicknameDialog`): the field with its length as a reader counts it,
/// the service's refusal under it, and while the 7 days since the last change run, the date it may change again
/// with Save off. After a moderator reset it says so, opens empty and has no wait.
struct NicknameDialog {
    accounts: Arc<YmusicAccounts>,
    log: Logger,
    tokio: Handle,
    account: YmusicAccount,
    input: Entity<InputState>,
    busy: bool,
    error: Option<String>,
    /// The nickname `error` answers; it shows only while the field still holds it.
    refused_name: Option<String>,
    changeable_at: Option<i64>,
    now: i64,
    focused: bool,
    focus: FocusList,
    task: Option<Task<()>>,
    _subscription: Subscription,
}

impl NicknameDialog {
    fn open(
        accounts: Arc<YmusicAccounts>,
        account: YmusicAccount,
        log: Logger,
        tokio: Handle,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| {
            let start = if account.nickname_reset { String::new() } else { account.nickname.clone() };
            let input = cx.new(|cx| InputState::new(window, cx).default_value(start));
            let subscription =
                cx.subscribe_in(&input, window, |dialog: &mut Self, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        dialog.save(window, cx);
                    }
                    cx.notify();
                });
            Self {
                accounts,
                log,
                tokio,
                changeable_at: account.nickname_changeable_at,
                account,
                input,
                busy: false,
                error: None,
                refused_name: None,
                now: chrono::Utc::now().timestamp_millis(),
                focused: false,
                focus: FocusList::modal(None, cx),
                task: None,
                _subscription: subscription,
            }
        });
        window.open_dialog(cx, move |dialog, window, _| {
            let submit = view.clone();
            chrome(dialog, metrics::NICKNAME_DIALOG_WIDTH, window).overlay_closable(false).child(view.clone()).on_ok(
                move |_, window, cx| {
                    submit.update(cx, |dialog, cx| dialog.save(window, cx));
                    false
                },
            )
        });
    }

    fn wait_until(&self) -> Option<i64> {
        self.changeable_at.filter(|at| !self.account.nickname_reset && *at > self.now)
    }

    /// What shows under the field, red: the wait, the service's refusal of what it still holds, or its length.
    fn shown_error(&self, typed: &str) -> Option<String> {
        let normalized = rules::normalize_nickname(typed);
        if let Some(at) = self.wait_until() {
            Some(tf(Str::YmusicAccountNicknameNext, &[&short_date(at)]))
        } else if self.error.is_some() && self.refused_name.as_deref() == Some(normalized.as_str()) {
            self.error.clone()
        } else if !normalized.is_empty() && !rules::nickname_length_ok(typed) {
            Some(t(Str::YmusicAccountErrorNicknameLength).to_owned())
        } else {
            None
        }
    }

    fn can_save(&self, typed: &str) -> bool {
        self.wait_until().is_none()
            && rules::nickname_length_ok(typed)
            && !self.busy
            && self.shown_error(typed).is_none()
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.input.read(cx).value().to_string();
        if !self.can_save(&typed) {
            return;
        }
        let normalized = rules::normalize_nickname(&typed);
        if normalized == self.account.nickname && !self.account.nickname_reset {
            window.close_dialog(cx);
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let (accounts, wanted) = (self.accounts.clone(), normalized.clone());
        let call = on_tokio(&self.tokio, async move { accounts.set_nickname(&wanted).await });
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(result) = call.await else { return };
            this.update_in(cx, |dialog, window, cx| {
                dialog.busy = false;
                match result {
                    Ok(()) => window.close_dialog(cx),
                    Err(YmusicAccountError::Refusal(refusal))
                        if refusal.reason == "nickname_too_soon" && refusal.next_at.is_some() =>
                    {
                        dialog.changeable_at = refusal.next_at;
                    }
                    Err(error) => {
                        if error.refusal().is_none() {
                            capture_unless_environmental(
                                &dialog.log,
                                &error,
                                "ymusic account: changing the nickname failed",
                            );
                        }
                        dialog.refused_name = Some(normalized);
                        dialog.error = Some(account_error_text(&error));
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }
}

impl Render for NicknameDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focused {
            self.focused = true;
            let input = self.input.clone();
            window.defer(cx, move |window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
        }
        let tones = Tones::of(cx);
        let typed = self.input.read(cx).value().to_string();
        let error = self.shown_error(&typed);
        let can_save = self.can_save(&typed);
        let handle = self.input.focus_handle(cx);
        let focused = handle.is_focused(window);
        let (edge, edge_width) = match (&error, focused) {
            (Some(_), _) => (tones.error, 2.),
            (None, true) => (tones.accent, 2.),
            (None, false) => (tones.outline_soft, 1.),
        };
        let name = t(Str::YmusicAccountNickname);
        let input = Input::new(&self.input)
            .id("ymusic-nickname-input")
            .appearance(false)
            .px_0()
            .py_0()
            .text_size(px(16.))
            .aria_label(name)
            .content_type(InputContentType::Nickname);
        let counter = format!("{}/{}", rules::nickname_length(&typed), rules::NICKNAME_MAX);
        let boxed = h_flex()
            .w_full()
            .h(px(metrics::FIELD_HEIGHT))
            .rounded(px(metrics::FIELD_CORNER))
            .bg(tones.surface)
            .border(px(edge_width))
            .border_color(edge)
            .px(px(16. - edge_width))
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(metrics::FIELD_HEIGHT - 2. * edge_width))
                    .flex()
                    .items_center()
                    .text_size(px(16.))
                    .text_color(tones.ink)
                    .child(input),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .font_features(tabular())
                    .text_color(tones.ink_soft)
                    .child(counter),
            );
        let note = match error {
            Some(error) => alert("ymusic-nickname-error", error).text_color(tones.error),
            None => label("ymusic-nickname-hint", t(Str::YmusicAccountNicknameEditHint)).text_color(tones.ink_soft),
        };
        let body = v_flex()
            .w_full()
            .px(px(ROW_HORIZONTAL))
            .py_4()
            .gap_3()
            .when(self.account.nickname_reset, |body| {
                body.child(
                    label("ymusic-nickname-reset", t(Str::YmusicAccountNicknameReset))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(tones.ink),
                )
            })
            .child(
                v_flex()
                    .w_full()
                    .gap_2()
                    .child(self.focus.field(0, &handle, boxed, cx))
                    .child(note.text_size(px(12.)).line_height(px(17.))),
            );
        let save = if self.busy {
            bar_spinner()
        } else {
            press(
                &self.focus,
                2,
                text_button("ymusic-nickname-save", t(Str::DialogSave), true, can_save, cx),
                can_save,
                cx.listener(|dialog, _, window, cx| dialog.save(window, cx)),
                cx,
            )
        };
        let buttons = h_flex()
            .child(press(
                &self.focus,
                1,
                text_button("ymusic-nickname-cancel", t(Str::DialogCancel), false, true, cx),
                true,
                |_, window, cx| window.close_dialog(cx),
                cx,
            ))
            .child(save);
        let column = v_flex()
            .w_full()
            .line_height(relative(NATURAL_LINE))
            .child(title_bar(name, cx))
            .child(body)
            .child(button_bar(buttons, cx));
        self.focus.container(column, 0..3, cx)
    }
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

/// A page as its frame lays it out (the JVM `AccountPageFrame`): the title in the bar and what ends the
/// bar, the content, and the footer held at the page's foot; `scroll` false for a page whose content is
/// its own list.
struct PageFrame {
    title: Option<String>,
    trailing: Option<AnyElement>,
    content: Vec<AnyElement>,
    footer: Vec<AnyElement>,
    scroll: bool,
}

impl PageFrame {
    fn new(title: Option<String>) -> Self {
        Self { title, trailing: None, content: Vec::new(), footer: Vec::new(), scroll: true }
    }
}

/// The pages' building blocks, with the focus stops counted as they are built.
struct Builder<'a> {
    pages: &'a YmusicAccountPages,
    weak: WeakEntity<YmusicAccountPages>,
    tones: Tones,
    stop: usize,
}

impl Builder<'_> {
    fn next_stop(&mut self) -> usize {
        self.stop += 1;
        self.stop - 1
    }

    fn act(
        &self,
        on_press: impl Fn(&mut YmusicAccountPages, &mut Window, &mut Context<YmusicAccountPages>) + 'static,
    ) -> Act {
        let weak = self.weak.clone();
        Rc::new(move |window, cx| {
            weak.update(cx, |pages, cx| on_press(pages, window, cx)).ok();
        })
    }

    /// `element` pressed by a click, by Enter or Space while focused, and by Enter inside a dialog,
    /// whose Enter binding takes the key first.
    fn pressable(element: Stateful<Div>, act: Option<Act>) -> Stateful<Div> {
        match act {
            Some(act) => {
                let click = act.clone();
                element
                    .cursor_pointer()
                    .on_click(move |_, window, cx| click(window, cx))
                    .on_action(move |_: &Confirm, window, cx| act(window, cx))
            }
            None => element,
        }
    }

    /// The large title and its subtitle under it (the JVM `PageHeading`).
    fn heading(&self, id: &'static str, level: usize, title: String, subtitle: Option<String>) -> AnyElement {
        let tones = self.tones;
        v_flex()
            .w_full()
            .px(px(metrics::PAGE_INSET))
            .pt_2()
            .gap_2()
            .child(heading(id, level, title).text_size(px(26.)).font_bold().text_color(tones.ink_strong))
            .when_some(subtitle, |column, subtitle| {
                column.child(
                    label(SharedString::from(format!("{id}-sub")), subtitle)
                        .text_size(px(15.))
                        .line_height(px(22.))
                        .text_color(tones.ink_muted),
                )
            })
            .into_any_element()
    }

    /// The form's column of fields and its button (the JVM `Form`).
    fn form(rows: Vec<AnyElement>) -> AnyElement {
        v_flex()
            .w_full()
            .px(px(metrics::PAGE_INSET))
            .pt(px(metrics::FORM_TOP))
            .pb_6()
            .gap(px(metrics::FORM_GAP))
            .children(rows)
            .into_any_element()
    }

    /// A labelled box field, the label above and `hint` (or `error`, red) under it; a password field
    /// has the show/hide eye (the JVM `LabeledField`).
    fn field(
        &mut self,
        field: usize,
        name: &str,
        hint: Option<String>,
        error: Option<String>,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let stop = self.next_stop();
        let pages = self.pages;
        let tones = self.tones;
        let Some(state) = pages.form.fields.get(field) else { return div().into_any_element() };
        let kind = page_fields(pages.page)[field];
        let password = kind == FieldKind::Password;
        let handle = state.focus_handle(cx);
        let focused = handle.is_focused(window);
        let (edge, edge_width) = match (&error, focused) {
            (Some(_), _) => (tones.error, 2.),
            (None, true) => (tones.accent, 2.),
            (None, false) => (tones.outline_soft, 1.),
        };
        let content_type = match kind {
            FieldKind::Text | FieldKind::Username => InputContentType::Username,
            FieldKind::Nickname => InputContentType::Nickname,
            FieldKind::Email => InputContentType::EmailAddress,
            FieldKind::Password => InputContentType::Password,
            FieldKind::Code => InputContentType::OneTimeCode,
        };
        let id = |part: &str| SharedString::from(format!("ymusic-account-{:?}-{field}-{part}", pages.page));
        let input = Input::new(state)
            .id(id("input"))
            .appearance(false)
            .px_0()
            .py_0()
            .text_size(px(16.))
            .aria_label(name.to_owned())
            .content_type(content_type);
        let eye = password.then(|| {
            let shown = pages.form.shown.get(field).copied().unwrap_or(false);
            let (icon, spoken) = if shown {
                (MaterialIcon::VisibilityOffOutlined, Str::YmusicAccountHidePassword)
            } else {
                (MaterialIcon::VisibilityOutlined, Str::YmusicAccountShowPassword)
            };
            let act = self.act(move |pages, window, cx| pages.toggle_shown(field, window, cx));
            let eye_stop = self.next_stop();
            let button = sized_action_icon(id("eye"), icon, t(spoken), metrics::ROW_ICON, metrics::HIT)
                .text_color(tones.ink_muted)
                .on_click(move |_, window, cx| act(window, cx));
            pages.focus.button(eye_stop, button, cx)
        });
        let edge_inset = metrics::FIELD_HEIGHT - 2. * edge_width;
        let boxed = h_flex()
            .w_full()
            .h(px(metrics::FIELD_HEIGHT))
            .rounded(px(metrics::FIELD_CORNER))
            .bg(tones.surface)
            .border(px(edge_width))
            .border_color(edge)
            .pl(px(16. - edge_width))
            .pr(px(if password { 4. } else { 16. } - edge_width))
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(edge_inset))
                    .flex()
                    .items_center()
                    .text_size(px(16.))
                    .text_color(tones.ink)
                    .child(input),
            )
            .children(eye);
        let note = match (error, hint) {
            (Some(error), _) => Some(alert(id("error"), error).text_color(tones.error)),
            (None, Some(hint)) => Some(label(id("hint"), hint).text_color(tones.ink_soft)),
            (None, None) => None,
        };
        v_flex()
            .w_full()
            .gap_2()
            .child(div().text_size(px(13.)).font_medium().text_color(tones.ink_secondary).child(name.to_owned()))
            .child(pages.focus.field(stop, &handle, boxed, cx))
            .when_some(note, |column, note| column.child(note.text_size(px(12.)).line_height(px(17.))))
            .into_any_element()
    }

    /// The 6-digit code as six boxes over one hidden field; the box the next digit goes in is outlined
    /// (the JVM `CodeBoxes`).
    fn code_boxes(&mut self, field: usize, cx: &App) -> AnyElement {
        let stop = self.next_stop();
        let pages = self.pages;
        let tones = self.tones;
        let Some(state) = pages.form.fields.get(field) else { return div().into_any_element() };
        let code = pages.form.value(field, cx);
        let digits: Vec<char> = code.chars().collect();
        let boxes = (0..CODE_LENGTH).map(|index| {
            let next = index == digits.len();
            div()
                .w(px(metrics::CODE_BOX_WIDTH))
                .h(px(metrics::CODE_BOX_HEIGHT))
                .rounded(px(metrics::FIELD_CORNER))
                .border(px(if next { 2. } else { 1. }))
                .border_color(if next { tones.accent } else { tones.outline_soft })
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(24.))
                .font_bold()
                .text_color(tones.ink_strong)
                .children(digits.get(index).map(char::to_string))
        });
        let input = Input::new(state)
            .id(SharedString::from(format!("ymusic-account-{:?}-code", pages.page)))
            .appearance(false)
            .h_full()
            .aria_label(t(Str::YmusicAccountCode))
            .content_type(InputContentType::OneTimeCode);
        let container = div()
            .relative()
            .w_full()
            .layout_direction(LayoutDirection::Ltr)
            .child(h_flex().w_full().justify_between().children(boxes))
            .child(div().absolute().inset_0().opacity(0.).child(input));
        pages.focus.field(stop, &state.focus_handle(cx), container, cx).into_any_element()
    }

    /// The page's main action, a full-width pill; a spinner while busy (the JVM `PillButton`).
    fn pill(
        &mut self,
        id: &'static str,
        text: Str,
        enabled: bool,
        destructive: bool,
        on_press: impl Fn(&mut YmusicAccountPages, &mut Window, &mut Context<YmusicAccountPages>) + 'static,
        cx: &App,
    ) -> AnyElement {
        let stop = self.next_stop();
        let tones = self.tones;
        let busy = self.pages.form.busy;
        let (fill, ink) = if destructive { (tones.error, tones.on_error) } else { (tones.accent, tones.on_accent) };
        let act = (enabled && !busy).then(|| self.act(on_press));
        let element = div()
            .id(id)
            .role(Role::Button)
            .aria_label(t(text))
            .w_full()
            .h(px(metrics::BUTTON_HEIGHT))
            .rounded_full()
            .bg(if enabled { fill } else { fill.opacity(0.38) })
            .flex()
            .items_center()
            .justify_center()
            .map(|button| {
                if busy {
                    button.child(div().text_color(ink).child(Spinner::new()))
                } else {
                    button.text_size(px(16.)).font_medium().text_color(ink).child(t(text))
                }
            });
        let element = Self::pressable(self.pages.focus.item(stop, element, cx), act);
        crate::a11y::disabled(element, !enabled || busy).into_any_element()
    }

    /// A pill of only its edge: a page's second action, or one in the top bar (the JVM `OutlinedPill`).
    fn outlined_pill(
        &mut self,
        id: &'static str,
        text: Str,
        edge: Hsla,
        ink: Hsla,
        on_press: impl Fn(&mut YmusicAccountPages, &mut Window, &mut Context<YmusicAccountPages>) + 'static,
        cx: &App,
    ) -> Stateful<Div> {
        let stop = self.next_stop();
        let act = self.act(on_press);
        let element = div()
            .id(id)
            .role(Role::Button)
            .aria_label(t(text))
            .flex_shrink_0()
            .rounded_full()
            .border(px(metrics::PILL_OUTLINE))
            .border_color(edge)
            .flex()
            .items_center()
            .justify_center()
            .text_color(ink)
            .child(t(text));
        Self::pressable(self.pages.focus.item(stop, element, cx), Some(act))
    }

    /// A short accent text that acts (the JVM `TextLink`).
    fn link(
        &mut self,
        id: &'static str,
        text: String,
        enabled: bool,
        on_press: impl Fn(&mut YmusicAccountPages, &mut Window, &mut Context<YmusicAccountPages>) + 'static,
        cx: &App,
    ) -> Stateful<Div> {
        let stop = self.next_stop();
        let tones = self.tones;
        let act = enabled.then(|| self.act(on_press));
        let element = div()
            .id(id)
            .role(Role::Button)
            .aria_label(text.clone())
            .flex_shrink_0()
            .rounded(px(6.))
            .mx(px(-6.))
            .p_2()
            .text_size(px(14.))
            .font_medium()
            .text_color(if enabled { tones.accent } else { tones.ink_soft })
            .child(text);
        Self::pressable(self.pages.focus.item(stop, element, cx), act)
    }

    fn error_line(&self) -> Option<AnyElement> {
        let error = self.pages.form.error.clone()?;
        Some(alert("ymusic-account-error", error).text_size(px(13.)).text_color(self.tones.error).into_any_element())
    }

    /// A section's heading over its rows (the JVM `SectionLabel`).
    /// The nickname and its pencil, then the private `@username` and the donor badge (PB-account; the JVM
    /// `AccountHeader`). No Premium tag here.
    fn account_header(&mut self, account: &YmusicAccount, me: Option<&YmixMe>, cx: &App) -> AnyElement {
        let tones = self.tones;
        let badge = me.and_then(|me| me.badge);
        let (plate, ink) = match badge {
            Some(badge) => (badge_colors(badge, cx).ink, tones.surface),
            None => (tones.accent, tones.on_accent),
        };
        let initial =
            account.nickname.chars().next().map(|first| first.to_uppercase().collect::<String>()).unwrap_or_default();
        let stop = self.next_stop();
        let act = self.act(|pages, window, cx| pages.edit_nickname(window, cx));
        let pencil = sized_action_icon(
            "ymusic-account-edit-nickname",
            MaterialIcon::EditOutlined,
            t(Str::YmusicAccountEditNickname),
            metrics::NICKNAME_EDIT_ICON,
            metrics::NICKNAME_EDIT_HIT,
        )
        .text_color(tones.ink_muted)
        .on_click(move |_, window, cx| act(window, cx));
        h_flex()
            .w_full()
            .px(px(metrics::ROW_INSET))
            .pt_1()
            .pb_4()
            .gap(px(14.))
            .items_center()
            .child(
                div()
                    .size(px(metrics::AVATAR))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(plate)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(24.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(ink)
                    .child(initial),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap(px(2.))
                            .items_center()
                            .child(
                                heading("ymusic-account-nickname", 2, account.nickname.clone())
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .text_color(tones.ink_strong),
                            )
                            // The tap area adds no height, which would push the name off the avatar's middle.
                            .child(
                                div()
                                    .my(px((metrics::NICKNAME_EDIT_ICON - metrics::NICKNAME_EDIT_HIT) / 2.))
                                    .child(self.pages.focus.button(stop, pencil, cx)),
                            ),
                    )
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap_2()
                            .items_center()
                            .child(
                                label("ymusic-account-username", format!("@{}", account.username))
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(tones.ink_muted),
                            )
                            .children(badge.map(|badge| badge_chip("ymusic-account-badge", badge, true, cx))),
                    ),
            )
            .into_any_element()
    }

    fn section_label(&self, id: impl Into<ElementId>, text: &str) -> AnyElement {
        heading(id, 2, text.to_uppercase())
            .px(px(metrics::ROW_INSET))
            .pt(px(metrics::FORM_GAP))
            .pb_2()
            .text_size(px(12.))
            .font_bold()
            .text_color(self.tones.ink_secondary)
            .into_any_element()
    }

    /// One row of the account page: an icon, the title (with the warning icon after it), a second line,
    /// what trails it and a chevron (the JVM `AccountRow`).
    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        id: &'static str,
        icon: MaterialIcon,
        title: String,
        subtitle: Option<String>,
        warning: bool,
        icon_tint: Option<Hsla>,
        chevron: bool,
        trailing: Option<AnyElement>,
        act: Option<Act>,
        cx: &App,
    ) -> AnyElement {
        let tones = self.tones;
        let spoken = [Some(title.clone()), subtitle.clone()].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let element = div()
            .id(id)
            .w_full()
            .min_h(px(metrics::ROW_HEIGHT))
            .px(px(metrics::ROW_INSET))
            .py_2()
            .flex()
            .items_center()
            .gap_4()
            .child(
                Icon::new(icon)
                    .size(px(metrics::ROW_ICON))
                    .flex_shrink_0()
                    .text_color(icon_tint.unwrap_or(tones.ink_muted)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(div().text_size(px(15.)).text_color(tones.ink).child(title))
                            .when(warning, |line| {
                                line.child(
                                    Icon::new(MaterialIcon::WarningAmberOutlined)
                                        .size(px(16.))
                                        .text_color(tones.warn_ink),
                                )
                            }),
                    )
                    .when_some(subtitle, |column, subtitle| {
                        column.child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(18.))
                                .text_color(if warning { tones.warn_ink } else { tones.ink_soft })
                                .child(subtitle),
                        )
                    }),
            )
            .children(trailing)
            .when(chevron, |row| {
                row.child(
                    Icon::new(auto_mirrored(MaterialIcon::KeyboardArrowRightOutlined))
                        .size(px(18.))
                        .flex_shrink_0()
                        .text_color(tones.ink_soft),
                )
            });
        match act {
            Some(act) => {
                let stop = self.next_stop();
                let element = element.role(Role::Button).aria_label(spoken).hover(|style| style.bg(tones.accent_soft));
                Self::pressable(self.pages.focus.item(stop, element, cx), Some(act)).into_any_element()
            }
            None => element.role(Role::Label).aria_value(spoken).into_any_element(),
        }
    }

    /// On a computer the account's other devices may control: the switch that lets them, and who controls it now
    /// (the JVM `RemoteControlRows`).
    fn remote_control_rows(&mut self, cx: &App) -> Vec<AnyElement> {
        let Some(remote_play) = crate::remote_play::current(cx) else { return Vec::new() };
        let tones = self.tones;
        let remote = remote_play.read(cx);
        let allowed = remote.control_allowed();
        let (title, hint) = (t(Str::RemoteControlAllow), t(Str::RemoteControlAllowHint));
        let switch = div()
            .id("ymusic-account-remote-control")
            .w_full()
            .min_h(px(metrics::ROW_HEIGHT))
            .px(px(metrics::ROW_INSET))
            .py_2()
            .flex()
            .items_center()
            .gap_4()
            .child(
                Icon::new(MaterialIcon::DevicesOutlined)
                    .size(px(metrics::ROW_ICON))
                    .flex_shrink_0()
                    .text_color(tones.ink_muted),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(div().text_size(px(15.)).text_color(tones.ink).child(title))
                    .child(div().text_size(px(13.)).line_height(px(18.)).text_color(tones.ink_soft).child(hint)),
            )
            .child(crate::settings_view::compact_switch(allowed, cx))
            .role(Role::Switch)
            .aria_label(title)
            .aria_description(hint)
            .aria_toggled(if allowed { Toggled::True } else { Toggled::False })
            .hover(|style| style.bg(tones.accent_soft));
        let toggled = remote_play.clone();
        let toggle = self.act(move |_, _, cx| {
            toggled.update(cx, |remote, cx| remote.set_control_allowed(!allowed, cx));
        });
        let stop = self.next_stop();
        let mut rows = vec![Self::pressable(self.pages.focus.item(stop, switch, cx), Some(toggle)).into_any_element()];
        let mut names: Vec<&str> = Vec::new();
        for name in remote.controllers().iter().filter_map(|controller| controller.name.as_deref()) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        if allowed && !names.is_empty() {
            let controlled_by = tf(Str::RemoteControlBy, &[&names.join(", ")]);
            rows.push(
                div()
                    .id("ymusic-account-remote-controlled-by")
                    .w_full()
                    .min_h(px(metrics::ROW_HEIGHT))
                    .px(px(metrics::ROW_INSET))
                    .py_2()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        Icon::new(MaterialIcon::SmartphoneOutlined)
                            .size(px(metrics::ROW_ICON))
                            .flex_shrink_0()
                            .text_color(tones.accent),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(15.))
                            .text_color(tones.accent)
                            .child(controlled_by.clone()),
                    )
                    .role(Role::Label)
                    .aria_value(controlled_by)
                    .into_any_element(),
            );
        }
        rows
    }

    /// The tickets held, when the free one is back, and Get more (the JVM `TicketsRow`).
    fn tickets_row(&mut self, ymix: &AccountYmix, get_more: bool, cx: &App) -> Option<AnyElement> {
        let total = ymix.room.state().me.as_ref()?.paid_tickets;
        let on_get_more = ymix.on_get_more.clone().filter(|_| get_more);
        let trailing = on_get_more.as_ref().map(|_| {
            div()
                .flex_shrink_0()
                .text_size(px(14.))
                .font_medium()
                .text_color(self.tones.accent)
                .child(t(Str::YmixStoreGetMore))
                .into_any_element()
        });
        let act = on_get_more.map(|open| Rc::new(move |window: &mut Window, cx: &mut App| open(window, cx)) as Act);
        let tickets = plural(Plural::YmixTicketCount, i64::from(total), &[&crate::ymix_view::format_count(total)]);
        let accent = self.tones.accent;
        Some(self.row(
            "ymusic-account-tickets",
            MaterialIcon::ConfirmationNumberOutlined,
            tickets,
            None,
            false,
            Some(accent),
            false,
            trailing,
            act,
            cx,
        ))
    }
}

/// A ticket history row: a day's header, or the entry at that index.
enum TicketRow {
    Day(String),
    Entry(usize),
}

fn local_date(epoch_ms: i64) -> Option<chrono::NaiveDate> {
    use chrono::TimeZone;
    Some(chrono::Local.timestamp_millis_opt(epoch_ms).single()?.date_naive())
}

pub(crate) fn time_of_day(epoch_ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(epoch_ms).single().map(|at| at.format("%H:%M").to_string()).unwrap_or_default()
}

fn short_date(epoch_ms: i64) -> String {
    crate::downloads_view::short_date(epoch_ms).unwrap_or_default()
}

/// "Today", "Yesterday", then the date (the JVM `DayHeader`).
fn day_label(date: chrono::NaiveDate, epoch_ms: i64) -> String {
    let today = chrono::Local::now().date_naive();
    if date == today {
        t(Str::YmixHistoryToday).to_owned()
    } else if today.pred_opt() == Some(date) {
        t(Str::YmixHistoryYesterday).to_owned()
    } else {
        short_date(epoch_ms)
    }
}

/// A small filled tag (the JVM `Tag`).
/// For an account that hasn't bought anything (PB-account-free; the JVM `PremiumLine`): what makes it Premium,
/// and that it opens the chat.
fn premium_line(tones: Tones) -> AnyElement {
    let premium = t(Str::YmixPremium);
    let line = tf(Str::YmixPremiumPitch, &[&premium]);
    let bold =
        HighlightStyle { font_weight: Some(FontWeight::BOLD), color: Some(tones.ink_strong), ..Default::default() };
    div()
        .w_full()
        .px(px(metrics::ROW_INSET))
        .py_1()
        .child(
            h_flex()
                .w_full()
                .rounded(px(metrics::CARD_CORNER + 2.))
                .bg(tones.settings_card)
                .border_1()
                .border_color(tones.divider)
                .px_4()
                .py(px(14.))
                .gap_3()
                .items_center()
                .child(
                    div()
                        .size(px(metrics::PREMIUM_PLATE))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(tones.accent_soft)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            auto_mirrored(MaterialIcon::ChatOutlined)
                                .size(px(metrics::PREMIUM_ICON))
                                .text_color(tones.accent),
                        ),
                )
                .child(
                    highlighted_label("ymusic-account-premium", line, premium, bold)
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.))
                        .line_height(px(19.))
                        .text_color(tones.ink_secondary),
                ),
        )
        .into_any_element()
}

fn tabular() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// A card of [`stations_picture`]: its listeners, its picture's hue, and the widths of the bars for its title, creator
/// and song.
struct PictureStation {
    listeners: i32,
    hue: f32,
    title: f32,
    creator: f32,
    song: f32,
}

const PICTURE_STATIONS: [PictureStation; 5] = [
    PictureStation { listeners: 187, hue: 205., title: 0.62, creator: 0.34, song: 0.86 },
    PictureStation { listeners: 152, hue: 28., title: 0.48, creator: 0.40, song: 0.70 },
    PictureStation { listeners: 97, hue: 160., title: 0.58, creator: 0.30, song: 0.92 },
    PictureStation { listeners: 64, hue: 320., title: 0.40, creator: 0.36, song: 0.64 },
    PictureStation { listeners: 41, hue: 45., title: 0.52, creator: 0.28, song: 0.78 },
];

/// A decoration: a station list like ymix's, its first one the visitor's own to be, fading out at its foot, in the
/// height the rest of the page leaves (the JVM `StationsPicture`).
fn stations_picture() -> AnyElement {
    let picture = container_query(move |size, _, cx| {
        let tones = crate::ymix_view::Tones::of(cx);
        let height = f32::from(size.height);
        if height < metrics::PICTURE_MIN {
            return div();
        }
        let card_height = metrics::PICTURE_THUMB + 2. * metrics::PICTURE_INSET;
        let cards = PICTURE_STATIONS.len() as f32;
        let cards_height = metrics::PICTURE_TOP + cards * card_height + (cards - 1.) * metrics::PICTURE_INSET;
        let fade = linear_gradient(
            180.,
            linear_color_stop(tones.surface.opacity(0.), metrics::PICTURE_FADE_FROM),
            linear_color_stop(tones.surface, 1.),
        );
        let cards = PICTURE_STATIONS
            .iter()
            .enumerate()
            .map(|(index, station)| picture_card(station, index == 0, tones, cx).h(px(card_height)));
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .child(
                v_flex()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .pt(px(metrics::PICTURE_TOP))
                    .px_4()
                    .gap(px(metrics::PICTURE_INSET))
                    .children(cards),
            )
            .child(div().absolute().top_0().left_0().w_full().h(px(cards_height.min(height))).bg(fade))
    });
    div().relative().flex_1().min_h_0().w_full().child(picture.absolute().inset_0()).into_any_element()
}

fn picture_card(station: &PictureStation, first: bool, tones: crate::ymix_view::Tones, cx: &App) -> Div {
    let bar = |width: f32, height: f32, ink: Hsla| div().w(relative(width)).h(px(height)).rounded_full().bg(ink);
    let bars = v_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .child(bar(station.title, 10., tones.ink_soft))
        .child(bar(station.creator, 8., tones.outline))
        .child(bar(station.song, 8., tones.outline));
    let thumb = linear_gradient(
        135.,
        linear_color_stop(hsla(station.hue / 360., 0.75, 0.62, 1.), 0.),
        linear_color_stop(hsla((station.hue + 45.) % 360. / 360., 0.60, 0.30, 1.), 1.),
    );
    let ink = if first { tones.accent_ink } else { tones.ink_secondary };
    let listeners = h_flex()
        .flex_shrink_0()
        .gap_1()
        .items_center()
        .child(Icon::new(MaterialIcon::HeadphonesOutlined).size(px(CHIP_ICON)).text_color(ink))
        .child(
            chip_text(crate::ymix_view::format_count(station.listeners), 13., cx)
                .font_bold()
                .font_features(tabular())
                .text_color(ink),
        );
    let card = h_flex()
        .w_full()
        .flex_shrink_0()
        .items_center()
        .gap_3()
        .child(div().size(px(metrics::PICTURE_THUMB)).flex_shrink_0().rounded(px(THUMB_CORNER)).bg(thumb))
        .child(bars)
        .child(listeners);
    if first {
        card.px(px(metrics::PICTURE_INSET - metrics::PILL_OUTLINE))
            .rounded(px(CARD_CORNER))
            .bg(tones.accent_soft)
            .border(px(metrics::PILL_OUTLINE))
            .border_color(tones.accent.opacity(0.45))
    } else {
        station_card_ground(card, tones).px(px(metrics::PICTURE_INSET - 1.))
    }
}

impl YmusicAccountPages {
    /// The first page signed out: why an account, and both ways in (the JVM `StartPage`).
    fn start_page(&self, builder: &mut Builder, cx: &App) -> PageFrame {
        let mut frame = PageFrame::new(None);
        let tones = builder.tones;
        frame.content.push(stations_picture());
        let create = builder.pill(
            "ymusic-account-start-sign-up",
            Str::YmusicAccountSignUp,
            true,
            false,
            |pages, _, cx| pages.go(AccountPage::SignUp, cx),
            cx,
        );
        let sign_in = builder
            .outlined_pill(
                "ymusic-account-start-sign-in",
                Str::YmusicAccountSignIn,
                tones.outline,
                tones.ink_strong,
                |pages, _, cx| pages.go(AccountPage::SignIn, cx),
                cx,
            )
            .w_full()
            .h(px(metrics::BUTTON_HEIGHT))
            .text_size(px(16.))
            .font_medium();
        frame.content.push(
            v_flex()
                .w_full()
                .flex_shrink_0()
                .px(px(metrics::PAGE_INSET))
                .pt_2()
                .pb(px(metrics::START_BOTTOM))
                .gap_3()
                .child(ymix_mark_in(metrics::START_MARK, tones.ink_strong, cx))
                .child(
                    heading("ymusic-account-heading", 1, t(Str::YmusicAccountStartTitle))
                        .text_size(px(32.))
                        .line_height(px(36.))
                        .font_weight(FontWeight::BLACK)
                        .text_color(tones.ink_strong),
                )
                .child(
                    label("ymusic-account-start-body", t(Str::YmusicAccountStartBody))
                        .mb_3()
                        .text_size(px(15.))
                        .line_height(px(22.))
                        .text_color(tones.ink_muted),
                )
                .child(create)
                .child(sign_in)
                .child(
                    label("ymusic-account-start-note", t(Str::YmusicAccountStartNote))
                        .w_full()
                        .pt(px(2.))
                        .text_size(px(13.))
                        .text_center()
                        .text_color(tones.ink_soft),
                )
                .into_any_element(),
        );
        frame
    }

    fn sign_in_page(&self, builder: &mut Builder, window: &Window, cx: &App) -> PageFrame {
        let mut frame = PageFrame::new(None);
        let tones = builder.tones;
        let filled = !self.form.value(SIGN_IN_LOGIN, cx).trim().is_empty();
        let typed = !self.form.value(SIGN_IN_PASSWORD, cx).is_empty();
        frame.trailing = Some(
            builder
                .outlined_pill(
                    "ymusic-account-to-sign-up",
                    Str::YmusicAccountSignUp,
                    tones.accent,
                    tones.accent,
                    |pages, _, cx| pages.go(AccountPage::SignUp, cx),
                    cx,
                )
                .h(px(metrics::BAR_PILL_HEIGHT))
                .px_4()
                .text_size(px(14.))
                .font_bold()
                .into_any_element(),
        );
        frame.content.push(builder.heading(
            "ymusic-account-heading",
            1,
            t(Str::YmusicAccountSignIn).to_owned(),
            Some(t(Str::YmusicAccountSignInSubtitle).to_owned()),
        ));
        let mut rows = vec![
            builder.field(SIGN_IN_LOGIN, t(Str::YmusicAccountUsernameOrEmail), None, None, window, cx),
            builder.field(SIGN_IN_PASSWORD, t(Str::YmusicAccountPassword), None, None, window, cx),
            h_flex()
                .w_full()
                .justify_end()
                .child(builder.link(
                    "ymusic-account-forgot",
                    t(Str::YmusicAccountForgot).to_owned(),
                    true,
                    |pages, _, cx| pages.go(AccountPage::Recover, cx),
                    cx,
                ))
                .into_any_element(),
        ];
        rows.extend(builder.error_line());
        rows.push(builder.pill(
            "ymusic-account-sign-in",
            Str::YmusicAccountSignIn,
            filled && typed,
            false,
            Self::sign_in,
            cx,
        ));
        frame.content.push(Builder::form(rows));
        frame.footer.push(
            label("ymusic-account-reset-note", t(Str::YmusicAccountResetNote))
                .max_w(px(300.))
                .text_size(px(13.))
                .line_height(px(19.))
                .text_center()
                .text_color(tones.ink_soft)
                .into_any_element(),
        );
        frame
    }

    fn sign_up_page(&self, builder: &mut Builder, window: &Window, cx: &App) -> PageFrame {
        let mut frame = PageFrame::new(None);
        let check = self.sign_up_check(cx);
        frame.content.push(builder.heading(
            "ymusic-account-heading",
            1,
            t(Str::YmusicAccountSignUp).to_owned(),
            Some(t(Str::YmusicAccountSignUpSubtitle).to_owned()),
        ));
        let nickname_error = check.nickname_problem.map(|problem| t(problem).to_owned());
        let name_error = check.name_problem.filter(|_| !check.name.is_empty()).map(|problem| t(problem).to_owned());
        let password_error = (!check.password.is_empty() && !check.password_ok)
            .then(|| t(Str::YmusicAccountErrorWeakPassword).to_owned());
        let confirm_error = (!check.confirm.is_empty() && check.confirm != check.password)
            .then(|| t(Str::YmusicAccountErrorPasswordMismatch).to_owned());
        let email_error = (!check.email_ok).then(|| t(Str::YmusicAccountErrorInvalidEmail).to_owned());
        let mut rows = vec![
            builder.field(
                SIGN_UP_NICKNAME,
                t(Str::YmusicAccountNickname),
                Some(t(Str::YmusicAccountNicknameHint).to_owned()),
                nickname_error,
                window,
                cx,
            ),
            builder.field(
                SIGN_UP_USERNAME,
                t(Str::YmusicAccountUsername),
                Some(t(Str::YmusicAccountUsernameHint).to_owned()),
                name_error,
                window,
                cx,
            ),
            builder.field(
                SIGN_UP_PASSWORD,
                t(Str::YmusicAccountPassword),
                Some(t(Str::YmusicAccountPasswordHint).to_owned()),
                password_error,
                window,
                cx,
            ),
            builder.field(SIGN_UP_CONFIRM, t(Str::YmusicAccountConfirmPassword), None, confirm_error, window, cx),
            builder.field(
                SIGN_UP_EMAIL,
                t(Str::YmusicAccountEmailOptional),
                Some(t(Str::YmusicAccountEmailHint).to_owned()),
                email_error,
                window,
                cx,
            ),
        ];
        rows.extend(builder.error_line());
        rows.push(builder.pill(
            "ymusic-account-sign-up",
            Str::YmusicAccountSignUp,
            check.valid,
            false,
            Self::sign_up,
            cx,
        ));
        frame.content.push(Builder::form(rows));
        frame.footer.push(
            builder
                .link(
                    "ymusic-account-to-sign-in",
                    t(Str::YmusicAccountToSignIn).to_owned(),
                    true,
                    |pages, _, cx| pages.go(AccountPage::SignIn, cx),
                    cx,
                )
                .into_any_element(),
        );
        frame
    }

    fn recover_page(&self, builder: &mut Builder, window: &Window, cx: &App) -> PageFrame {
        let mut frame = PageFrame::new(None);
        let sent = self.form.code_stage;
        let intro = if sent { Str::YmusicAccountRecoverCodeSent } else { Str::YmusicAccountRecoverIntro };
        frame.content.push(builder.heading(
            "ymusic-account-heading",
            1,
            t(Str::YmusicAccountForgot).to_owned(),
            Some(t(intro).to_owned()),
        ));
        let mut rows = Vec::new();
        if !sent {
            rows.push(builder.field(RECOVER_LOGIN, t(Str::YmusicAccountUsernameOrEmail), None, None, window, cx));
            rows.extend(builder.error_line());
            let enabled = !self.form.value(RECOVER_LOGIN, cx).trim().is_empty();
            rows.push(builder.pill(
                "ymusic-account-send-code",
                Str::YmusicAccountSendCode,
                enabled,
                false,
                Self::send_recovery_code,
                cx,
            ));
        } else {
            rows.push(builder.code_boxes(RECOVER_CODE, cx));
            rows.push(builder.field(
                RECOVER_PASSWORD,
                t(Str::YmusicAccountNewPassword),
                Some(t(Str::YmusicAccountPasswordHint).to_owned()),
                None,
                window,
                cx,
            ));
            rows.extend(builder.error_line());
            let enabled = self.form.value(RECOVER_CODE, cx).len() == CODE_LENGTH
                && !self.form.value(RECOVER_PASSWORD, cx).is_empty();
            rows.push(builder.pill(
                "ymusic-account-set-password",
                Str::YmusicAccountSetPassword,
                enabled,
                false,
                Self::recover,
                cx,
            ));
        }
        frame.content.push(Builder::form(rows));
        frame
    }

    fn bind_email_page(&self, builder: &mut Builder, window: &Window, cx: &App) -> PageFrame {
        let mut frame = PageFrame::new(Some(t(Str::YmusicAccountRecoveryEmail).to_owned()));
        let tones = builder.tones;
        let ask_code = self.form.code_stage;
        let step = |filled: bool| {
            div().flex_1().h(px(metrics::STEP_HEIGHT)).rounded(px(2.)).bg(if filled {
                tones.accent
            } else {
                tones.divider
            })
        };
        frame.content.push(
            h_flex()
                .w_full()
                .px(px(metrics::PAGE_INSET))
                .pt_1()
                .pb_4()
                .gap_2()
                .child(step(true))
                .child(step(ask_code))
                .into_any_element(),
        );
        if !ask_code {
            frame.content.push(builder.heading(
                "ymusic-account-heading",
                2,
                t(Str::YmusicAccountAddEmail).to_owned(),
                Some(t(Str::YmusicAccountEmailHint).to_owned()),
            ));
            let mut rows = vec![builder.field(BIND_EMAIL, t(Str::YmusicAccountEmail), None, None, window, cx)];
            rows.extend(builder.error_line());
            let enabled = !self.form.value(BIND_EMAIL, cx).trim().is_empty();
            rows.push(builder.pill(
                "ymusic-account-send-code",
                Str::YmusicAccountSendCode,
                enabled,
                false,
                Self::bind_email,
                cx,
            ));
            frame.content.push(Builder::form(rows));
            return frame;
        }
        let email = self.form.value(BIND_EMAIL, cx);
        frame.content.push(builder.heading(
            "ymusic-account-heading",
            2,
            t(Str::YmusicAccountEnterCode).to_owned(),
            Some(tf(Str::YmusicAccountCodeSent, &[&email])),
        ));
        let mut rows = vec![builder.code_boxes(BIND_CODE, cx)];
        rows.extend(builder.error_line());
        let enabled = self.form.value(BIND_CODE, cx).len() == CODE_LENGTH;
        rows.push(builder.pill(
            "ymusic-account-verify",
            Str::YmusicAccountVerify,
            enabled,
            false,
            Self::verify_email,
            cx,
        ));
        let change = builder.link(
            "ymusic-account-change-email",
            t(Str::YmusicAccountChangeEmail).to_owned(),
            true,
            Self::change_email,
            cx,
        );
        let resend: AnyElement = match self.resend_left() {
            Some(left) => label(
                "ymusic-account-resend-in",
                tf(Str::YmusicAccountResendIn, &[&clock(i64::try_from(left.as_millis()).unwrap_or(i64::MAX))]),
            )
            .py_2()
            .text_size(px(14.))
            .text_color(tones.ink_soft)
            .font_features(tabular())
            .into_any_element(),
            None => builder
                .link(
                    "ymusic-account-resend",
                    t(Str::YmusicAccountResendCode).to_owned(),
                    !self.form.busy,
                    Self::resend_email_code,
                    cx,
                )
                .into_any_element(),
        };
        rows.push(
            h_flex().w_full().items_center().child(change).child(div().flex_1()).child(resend).into_any_element(),
        );
        frame.content.push(Builder::form(rows));
        frame
    }

    fn change_password_page(&self, builder: &mut Builder, window: &Window, cx: &App) -> PageFrame {
        let mut frame = PageFrame::new(Some(t(Str::YmusicAccountChangePassword).to_owned()));
        let mut rows = vec![
            builder.field(CHANGE_CURRENT, t(Str::YmusicAccountCurrentPassword), None, None, window, cx),
            builder.field(
                CHANGE_NEXT,
                t(Str::YmusicAccountNewPassword),
                Some(t(Str::YmusicAccountPasswordHint).to_owned()),
                None,
                window,
                cx,
            ),
        ];
        rows.extend(builder.error_line());
        let enabled = !self.form.value(CHANGE_CURRENT, cx).is_empty() && !self.form.value(CHANGE_NEXT, cx).is_empty();
        rows.push(builder.pill(
            "ymusic-account-change-password",
            Str::YmusicAccountChangePassword,
            enabled,
            false,
            Self::change_password,
            cx,
        ));
        frame.content.push(Builder::form(rows));
        frame
    }

    fn delete_page(&self, builder: &mut Builder, window: &Window, cx: &App) -> PageFrame {
        let mut frame = PageFrame::new(Some(t(Str::YmusicAccountDelete).to_owned()));
        let mut rows = vec![
            label("ymusic-account-delete-confirm", t(Str::YmusicAccountDeleteConfirm))
                .text_size(px(15.))
                .line_height(px(22.))
                .text_color(builder.tones.ink)
                .into_any_element(),
            builder.field(DELETE_PASSWORD, t(Str::YmusicAccountPassword), None, None, window, cx),
        ];
        rows.extend(builder.error_line());
        let enabled = !self.form.value(DELETE_PASSWORD, cx).is_empty();
        rows.push(builder.pill("ymusic-account-delete", Str::YmusicAccountDelete, enabled, true, Self::delete, cx));
        frame.content.push(Builder::form(rows));
        frame
    }

    fn overview_page(&self, builder: &mut Builder, account: &YmusicAccount, cx: &App) -> PageFrame {
        let mut frame = PageFrame::new(Some(t(Str::YmusicAccountTitle).to_owned()));
        let tones = builder.tones;
        let ymix = self.ymix.as_ref();
        let me = ymix.and_then(|ymix| ymix.room.state().me.clone());
        frame.content.push(builder.account_header(account, me.as_ref(), cx));
        if let Some(notice) = self.notice {
            frame.content.push(
                announced("ymusic-account-notice", t(notice))
                    .px(px(metrics::ROW_INSET))
                    .py_1()
                    .text_size(px(13.))
                    .text_color(tones.ink)
                    .into_any_element(),
            );
        }
        frame.content.extend(builder.remote_control_rows(cx));
        if ymix.is_some() && me.as_ref().is_some_and(|me| !me.premium) {
            frame.content.push(premium_line(tones));
        }
        if let Some(ymix) = ymix.filter(|_| me.is_some()) {
            frame
                .content
                .push(builder.section_label("ymusic-account-section-tickets", t(Str::YmusicAccountSectionTickets)));
            frame.content.extend(builder.tickets_row(ymix, true, cx));
            if ymix.store.is_some() {
                let to_history = builder.act(|pages, _, cx| pages.go(AccountPage::TicketHistory, cx));
                frame.content.push(builder.row(
                    "ymusic-account-ticket-history",
                    MaterialIcon::HistoryOutlined,
                    t(Str::YmixHistoryTickets).to_owned(),
                    None,
                    false,
                    None,
                    true,
                    None,
                    Some(to_history),
                    cx,
                ));
                let to_purchases = builder.act(|pages, _, cx| pages.go(AccountPage::Purchases, cx));
                frame.content.push(builder.row(
                    "ymusic-account-purchases",
                    MaterialIcon::ReceiptLongOutlined,
                    t(Str::YmixHistoryPurchases).to_owned(),
                    Some(t(Str::YmixHistoryPurchasesSub).to_owned()),
                    false,
                    None,
                    true,
                    None,
                    Some(to_purchases),
                    cx,
                ));
            }
        }
        frame.content.push(builder.section_label("ymusic-account-section-sign-in", t(Str::YmusicAccountSectionSignIn)));
        let (subtitle, warning) = match (&account.pending_email, &account.email) {
            (Some(pending), _) => (tf(Str::YmusicAccountEmailPending, &[pending]), false),
            (None, Some(email)) => (tf(Str::YmusicAccountEmailVerified, &[email]), false),
            (None, None) => (t(Str::YmusicAccountEmailWarning).to_owned(), true),
        };
        let to_bind = builder.act(|pages, _, cx| {
            pages.notice = None;
            pages.go(AccountPage::BindEmail, cx);
        });
        frame.content.push(builder.row(
            "ymusic-account-recovery-email",
            MaterialIcon::MailOutlineOutlined,
            t(Str::YmusicAccountRecoveryEmail).to_owned(),
            Some(subtitle),
            warning,
            None,
            true,
            None,
            Some(to_bind),
            cx,
        ));
        let to_change = builder.act(|pages, _, cx| {
            pages.notice = None;
            pages.go(AccountPage::ChangePassword, cx);
        });
        frame.content.push(builder.row(
            "ymusic-account-change-password",
            MaterialIcon::LockOutlined,
            t(Str::YmusicAccountChangePassword).to_owned(),
            None,
            false,
            None,
            true,
            None,
            Some(to_change),
            cx,
        ));
        let sign_out = builder.act(|pages, _, cx| pages.sign_out(cx));
        frame.content.push(builder.row(
            "ymusic-account-sign-out",
            MaterialIcon::LogoutOutlined,
            t(Str::YmusicAccountSignOut).to_owned(),
            None,
            false,
            None,
            false,
            None,
            Some(sign_out),
            cx,
        ));
        let delete = builder
            .link(
                "ymusic-account-to-delete",
                t(Str::YmusicAccountDelete).to_owned(),
                true,
                |pages, _, cx| {
                    pages.notice = None;
                    pages.go(AccountPage::Delete, cx);
                },
                cx,
            )
            .py_1()
            .px_2()
            .text_size(px(13.))
            .text_color(tones.error);
        frame.content.push(
            h_flex().w_full().justify_center().pt(px(metrics::DELETE_GAP)).pb_6().child(delete).into_any_element(),
        );
        frame
    }

    /// The history's end: its failure with Retry, the spinner while a page loads, or the empty note
    /// (the JVM `HistoryList`'s trailing items).
    fn history_end<T>(
        &self,
        builder: &mut Builder,
        pager: &HistoryPager<T>,
        retry: fn(&mut Self, &mut Context<Self>),
        cx: &App,
    ) -> Option<AnyElement> {
        let tones = builder.tones;
        if let Some(error) = &pager.error {
            let retry = builder.link(
                "ymusic-account-history-retry",
                t(Str::Retry).to_owned(),
                true,
                move |pages, _, cx| retry(pages, cx),
                cx,
            );
            return Some(
                v_flex()
                    .w_full()
                    .p_6()
                    .items_center()
                    .child(
                        alert("ymusic-account-history-error", error.clone())
                            .text_size(px(14.))
                            .text_center()
                            .text_color(tones.ink_muted),
                    )
                    .child(retry)
                    .into_any_element(),
            );
        }
        if pager.loading {
            return Some(
                h_flex()
                    .w_full()
                    .p_6()
                    .justify_center()
                    .text_color(tones.accent)
                    .child(Spinner::new().large())
                    .into_any_element(),
            );
        }
        (pager.done && pager.items.is_empty()).then(|| {
            announced("ymusic-account-history-empty", t(Str::YmixHistoryEmpty))
                .w_full()
                .p_6()
                .text_size(px(14.))
                .text_center()
                .text_color(tones.ink_soft)
                .into_any_element()
        })
    }

    fn ticket_history_page(&self, builder: &mut Builder, window: &Window, cx: &App) -> PageFrame {
        let mut frame = PageFrame::new(Some(t(Str::YmixHistoryTickets).to_owned()));
        frame.scroll = false;
        let Some(ymix) = self.ymix.clone() else { return frame };
        frame.content.extend(builder.tickets_row(&ymix, false, cx));
        let Some(pager) = self.form.tickets.as_ref() else { return frame };
        let mut rows = Vec::new();
        let mut day = None;
        for (index, entry) in pager.items.iter().enumerate() {
            let date = local_date(entry.at);
            if date != day {
                day = date;
                if let Some(date) = date {
                    rows.push(TicketRow::Day(day_label(date, entry.at)));
                }
            }
            rows.push(TicketRow::Entry(index));
        }
        let tones = builder.tones;
        let list = self.history_rows.render(rows.len(), 0., [], window, |row| match &rows[row] {
            TicketRow::Day(text) => builder.section_label(("ymusic-account-day", row), text),
            TicketRow::Entry(index) => ticket_entry_row(*index, &pager.items[*index], tones),
        });
        let end = self.history_end(builder, pager, |pages, cx| pages.load_tickets(cx), cx);
        frame.content.push(self.history_scroll(list, end));
        self.history_count.set(rows.len());
        frame
    }

    fn purchases_page(&self, builder: &mut Builder, window: &Window, cx: &App) -> PageFrame {
        let mut frame = PageFrame::new(Some(t(Str::YmixHistoryPurchases).to_owned()));
        frame.scroll = false;
        let tones = builder.tones;
        frame.footer.push(
            label("ymusic-account-purchases-note", t(Str::YmixPurchasesNote))
                .text_size(px(13.))
                .line_height(px(19.))
                .text_center()
                .text_color(tones.ink_soft)
                .into_any_element(),
        );
        let Some(pager) = self.form.purchases.as_ref() else { return frame };
        let count = pager.items.len();
        let list =
            self.history_rows.render(count, 0., [], window, |index| purchase_row(index, &pager.items[index], tones));
        let end = self.history_end(builder, pager, |pages, cx| pages.load_purchases(cx), cx);
        frame.content.push(self.history_scroll(list, end));
        self.history_count.set(count);
        frame
    }

    fn history_scroll(&self, list: Div, end: Option<AnyElement>) -> AnyElement {
        div()
            .id("ymusic-account-history")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(v_flex().w_full().child(list).children(end))
            .into_any_element()
    }

    /// The page's bar: the back arrow, the title and `trailing` at its end, in the app bar's place in a
    /// screen (the JVM `AccountPageFrame`'s top row / `ReplaceAppBar`).
    fn bar(
        &self,
        title: Option<String>,
        trailing: Option<AnyElement>,
        tones: Tones,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let end = trailing
            .map(|trailing| h_flex().when(title.is_none(), |end| end.flex_1()).justify_end().mr_2().child(trailing));
        let back = cx.listener(|pages, _: &ClickEvent, window, cx| pages.back(window, cx));
        match self.host {
            Host::Screen => crate::shell::top_bar(cx)
                .child(
                    self.focus.button(
                        BACK_STOP,
                        action_icon("ymusic-account-back", auto_mirrored(MaterialIcon::ArrowBack), t(Str::CdBack))
                            .on_click(back),
                        cx,
                    ),
                )
                .when_some(title, |bar, title| {
                    bar.child(
                        heading("ymusic-account-title", 1, title)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_lg()
                            .font_semibold(),
                    )
                })
                .children(end)
                .into_any_element(),
            Host::Dialog => crate::shell::bar_row()
                .w_full()
                .gap_1()
                .items_center()
                .child(
                    self.focus.button(
                        BACK_STOP,
                        action_icon("ymusic-account-back", auto_mirrored(MaterialIcon::ArrowBack), t(Str::CdBack))
                            .text_color(tones.ink)
                            .on_click(back),
                        cx,
                    ),
                )
                .when_some(title, |bar, title| {
                    bar.child(
                        heading("ymusic-account-title", 1, title)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(18.))
                            .font_bold()
                            .text_color(tones.ink_strong),
                    )
                })
                .children(end)
                .into_any_element(),
        }
    }

    fn frame(&self, frame: PageFrame, tones: Tones, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let PageFrame { title, trailing, content, footer, scroll } = frame;
        let footer = (!footer.is_empty()).then(|| {
            v_flex()
                .w_full()
                .px(px(metrics::PAGE_INSET))
                .pt_2()
                .pb(px(metrics::FORM_TOP))
                .gap_4()
                .items_center()
                .children(footer)
        });
        let body = if scroll {
            // The footer scrolls with the page, held at its foot while there is room.
            div()
                .id("ymusic-account-page")
                .flex_1()
                .min_h_0()
                .w_full()
                .line_height(relative(NATURAL_LINE))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(
                    v_flex()
                        .w_full()
                        .min_h_full()
                        .child(v_flex().w_full().flex_grow(1.).children(content))
                        .children(footer),
                )
                .into_any_element()
        } else {
            v_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .line_height(relative(NATURAL_LINE))
                .children(content)
                .children(footer)
                .into_any_element()
        };
        let bar = self.bar(title, trailing, tones, cx);
        match self.host {
            Host::Screen => {
                crate::shell::track_scroll(&self.scroll, cx);
                v_flex()
                    .size_full()
                    .bg(tones.surface)
                    .child(bar)
                    .child(
                        h_flex()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .justify_center()
                            .child(v_flex().h_full().w_full().max_w(px(metrics::SCREEN_MAX_WIDTH)).child(body))
                            .children(crate::shell::bar_shadow(cx)),
                    )
                    .into_any_element()
            }
            Host::Dialog => {
                let compact = f32::from(window.viewport_size().width) < metrics::PANEL_FROM;
                v_flex()
                    .size_full()
                    // The dialog clips its content square: the page paints its own corners.
                    .rounded(px(if compact { 0. } else { metrics::PANEL_CORNER }))
                    .bg(tones.surface)
                    .child(bar)
                    .child(body)
                    .into_any_element()
            }
        }
    }
}

/// A ticket coming or going (the JVM `TicketEntryRow`).
fn ticket_entry_row(index: usize, entry: &YmixTicketEntry, tones: Tones) -> AnyElement {
    let time = time_of_day(entry.at);
    let delta = entry.delta.unwrap_or(0);
    let (title, meta) = match entry.kind {
        YmixTicketKind::Purchase => (
            plural(Plural::YmixTicketCount, i64::from(delta), &[&crate::ymix_view::format_count(delta)]),
            tf(Str::YmixHistoryBought, &[&time]),
        ),
        YmixTicketKind::Refund => (t(Str::YmixHistoryRefundPurchase).to_owned(), time),
        YmixTicketKind::Admin => (t(Str::YmixHistoryGift).to_owned(), time),
        YmixTicketKind::Station => (
            entry.title.clone().unwrap_or_else(|| t(Str::YmixNewStation).to_owned()),
            tf(Str::YmixHistoryStation, &[&time]),
        ),
    };
    let icon = match entry.kind {
        YmixTicketKind::Purchase => MaterialIcon::ConfirmationNumberOutlined,
        YmixTicketKind::Refund => MaterialIcon::UndoOutlined,
        YmixTicketKind::Admin => MaterialIcon::CardGiftcardOutlined,
        YmixTicketKind::Station => MaterialIcon::SensorsOutlined,
    };
    let ink = if entry.kind == YmixTicketKind::Purchase { tones.accent } else { tones.ink_muted };
    let amount = if delta > 0 { format!("+{delta}") } else { format!("−{}", -delta) };
    let spoken = [title.as_str(), meta.as_str(), amount.as_str()].join(", ");
    let trailing = div()
        .flex_shrink_0()
        .min_w(px(metrics::HISTORY_AMOUNT))
        .text_right()
        .text_size(px(15.))
        .font_bold()
        .font_features(tabular())
        .text_color(if delta > 0 { tones.accent } else { tones.ink_strong })
        .child(amount);
    div()
        .id(("ymusic-account-ticket", index))
        .role(Role::Label)
        .aria_value(spoken)
        .w_full()
        .min_h(px(metrics::ROW_HEIGHT))
        .px(px(metrics::ROW_INSET))
        .py_1()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .size(px(metrics::HISTORY_ART))
                .flex_shrink_0()
                .rounded(px(8.))
                .overflow_hidden()
                .bg(tones.settings_card)
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icon).size(px(20.)).text_color(ink)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().truncate().text_size(px(14.)).font_semibold().text_color(tones.ink_strong).child(title))
                .child(div().truncate().text_size(px(12.)).text_color(tones.ink_soft).child(meta)),
        )
        .child(trailing)
        .into_any_element()
}

/// How many coffees a coffee product is: the number its id ends with (`coffee_3`, `coffee_monthly_3`).
pub(crate) fn coffee_count(product_id: &str) -> Option<i32> {
    product_id.rsplit('_').next()?.parse().ok()
}

/// "3 coffees", "3 coffees a month" or "50 tickets" (the JVM `purchaseTitle`).
fn purchase_title(entry: &YmixPurchaseEntry) -> String {
    match coffee_count(&entry.product_id).filter(|_| entry.group == YmixProductGroup::Coffee) {
        Some(coffees) if entry.kind == YmixProductKind::Subscription => {
            plural(Plural::YmixCoffeeMonthlyCount, i64::from(coffees), &[&coffees])
        }
        Some(coffees) => plural(Plural::YmixCoffeeCount, i64::from(coffees), &[&coffees]),
        None => {
            let tickets = entry.tickets.unwrap_or(0);
            plural(Plural::YmixTicketCount, i64::from(tickets), &[&crate::ymix_view::format_count(tickets)])
        }
    }
}

/// A Play order (the JVM `PurchaseRow`).
fn purchase_row(index: usize, entry: &YmixPurchaseEntry, tones: Tones) -> AnyElement {
    let coffee = entry.group == YmixProductGroup::Coffee;
    let live = matches!(entry.state, YmixPurchaseState::Credited | YmixPurchaseState::Active);
    let (plate, ink) = match (live, coffee) {
        (false, _) => (tones.settings_card, tones.ink_soft),
        (true, true) => (tones.warn_soft, tones.warn_ink),
        (true, false) => (tones.accent_soft, tones.accent),
    };
    let title = purchase_title(entry);
    let meta =
        [Some(short_date(entry.at)), entry.order_id.clone()].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let state = match entry.state {
        YmixPurchaseState::Active if entry.kind == YmixProductKind::Subscription => None,
        YmixPurchaseState::Credited | YmixPurchaseState::Active => Some(t(Str::YmixPurchaseAdded).to_owned()),
        YmixPurchaseState::Expired => Some(t(Str::YmixPurchaseEnded).to_owned()),
        YmixPurchaseState::Refunded => Some(t(Str::YmixPurchaseRefunded).to_owned()),
    };
    let spoken =
        [Some(title.clone()), Some(meta.clone()), state.clone()].into_iter().flatten().collect::<Vec<_>>().join(", ");
    div()
        .id(("ymusic-account-purchase", index))
        .role(Role::Label)
        .aria_value(spoken)
        .w_full()
        .min_h(px(metrics::PURCHASE_ROW_HEIGHT))
        .px(px(metrics::ROW_INSET))
        .py_2()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .size(px(metrics::HISTORY_ART))
                .flex_shrink_0()
                .rounded_full()
                .bg(plate)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::new(if coffee {
                        MaterialIcon::LocalCafeOutlined
                    } else {
                        MaterialIcon::ConfirmationNumberOutlined
                    })
                    .size(px(20.))
                    .text_color(ink),
                ),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().text_size(px(15.)).font_semibold().text_color(tones.ink_strong).child(title))
                .child(div().truncate().text_size(px(12.)).text_color(tones.ink_soft).child(meta)),
        )
        .children(state.map(|state| {
            div()
                .flex_shrink_0()
                .rounded(px(10.))
                .bg(plate)
                .px_2()
                .py(px(3.))
                .text_size(px(12.))
                .font_bold()
                .text_color(ink)
                .child(state)
        }))
        .into_any_element()
}

impl Render for YmusicAccountPages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.leave_signed_in_pages(window, cx);
        self.ensure_fields(window, cx);
        if let Some(field) = self.form.focus_pending.take() {
            if let Some(input) = self.form.fields.get(field).cloned() {
                window.defer(cx, move |window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
            } else if self.page == AccountPage::Start {
                let create = self.focus.handle(START_SIGN_UP_STOP, cx);
                window.defer(cx, move |window, cx| create.focus(window, cx));
            }
        }
        if self.history_waiting() {
            cx.on_next_frame(window, |pages, window, cx| pages.load_near_end(window, cx));
        }
        let tones = Tones::of(cx);
        if let Some(account) = self.signed_in() {
            self.last_account = Some(account);
        }
        let account = self.last_account.clone();
        if self.page == AccountPage::Account
            && account.as_ref().is_some_and(|account| account.nickname_reset)
            && !self.form.reset_prompted
        {
            self.form.reset_prompted = true;
            cx.defer_in(window, |pages, window, cx| pages.edit_nickname(window, cx));
        }
        let has_store = self.ymix.as_ref().is_some_and(|ymix| ymix.store.is_some());
        let mut builder = Builder { pages: &*self, weak: cx.entity().downgrade(), tones, stop: BACK_STOP + 1 };
        let frame = match (self.page, &account) {
            (AccountPage::SignUp, _) => self.sign_up_page(&mut builder, window, cx),
            (AccountPage::SignIn, _) => self.sign_in_page(&mut builder, window, cx),
            (AccountPage::Recover, _) => self.recover_page(&mut builder, window, cx),
            (AccountPage::Start, _) | (_, None) => self.start_page(&mut builder, cx),
            (AccountPage::BindEmail, Some(_)) => self.bind_email_page(&mut builder, window, cx),
            (AccountPage::ChangePassword, Some(_)) => self.change_password_page(&mut builder, window, cx),
            (AccountPage::Delete, Some(_)) => self.delete_page(&mut builder, window, cx),
            (AccountPage::TicketHistory, Some(_)) if has_store => self.ticket_history_page(&mut builder, window, cx),
            (AccountPage::Purchases, Some(_)) if has_store => self.purchases_page(&mut builder, window, cx),
            (_, Some(account)) => self.overview_page(&mut builder, account, cx),
        };
        self.frame(frame, tones, window, cx)
    }
}
