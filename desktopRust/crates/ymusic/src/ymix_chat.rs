//! A ymix room's chat as its screens show it (the JVM `chatItems`, `ChatFooter` and `FollowChat`): the
//! messages with the plays the screen saw start, kept at the newest, and the composer or why one can't
//! write. The voting room and a station each hold one ([`ChatHost`]).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use gpui_kit::base::actions::Confirm;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::{Disableable, Icon, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use regex::Regex;
use ym_common::log::Logger;
use ym_i18n::{Plural, Str, plural, t, tf};
use ym_ymix::{YmixChatMessage, YmixError, YmixMe, YmixPlay, YmixRoom, YmixRoomState};
use ym_ymusic_account::{YmusicAccountState, YmusicAccounts};

use crate::a11y::{FocusList, announced, heading, label, list_item};
use crate::action_icon::{auto_mirrored, sized_action_icon};
use crate::assets::MaterialIcon;
use crate::item_menu::{ItemMenu, on_right_click};
use crate::lazy_rows::LazyRows;
use crate::ymix_badges::{badge_chip, badge_colors, badge_donor_name};
use crate::ymix_view::{
    Tones, YmixVoting, attempt_failed, avatar, badge_avatar, capture_unless_environmental, core, format_count,
    green_button, say, solid_button, solve_captcha, ymix_error_text,
};
use crate::ymusic_captcha_dialog::CaptchaOutcome;

/// The service counts a message's code points, as `chars` does.
const CHAT_MAX_CHARS: usize = 200;
const CHAT_MAX_LINES: usize = 4;
/// The composer counts down the characters left from here.
const CHAT_CHARS_LEFT_SHOWN: usize = 20;
/// What the service takes out of a message.
static CHAT_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:https?://|www\.)\S|\b[a-z0-9-]+\.(?:com|net|org|io|me|ly|gg|xyz|co|tv|app|link|site|info|biz|ru|id|in|br|vn|to|cc|us|uk|be|ws|top|live|shop|club)\b",
    )
    .expect("CHAT_LINK")
});
/// How many of the plays seen the chat keeps among its messages.
const MAX_CHAT_PLAYS: usize = 20;
/// The shortest run of plays, with no message between them, that the chat folds into one line.
const MIN_FOLDED_PLAYS: usize = 3;
/// The chat list this close to its end still counts as at its newest line.
const CHAT_END_SLACK: f32 = 1.;
const CHAT_ROW_ESTIMATE: f32 = 52.;
const CHAT_AVATAR: f32 = 32.;
/// Under the chat: the composer's pill with the send button in it, and the bar inviting who can't write
/// (the JVM `YmixMetrics`).
const COMPOSER_HEIGHT: f32 = 44.;
pub(crate) const CHAT_BAR_INSET: f32 = 12.;
const SEND_BUTTON: f32 = 36.;
const SEND_ICON: f32 = 18.;
/// The paper plane's weight sits left of its middle.
const SEND_ICON_SHIFT: f32 = 2.;
const INVITE_CORNER: f32 = 18.;
const INVITE_PLATE: f32 = 36.;
const INVITE_ICON: f32 = 19.;
const STOP_FIELD: usize = 0;
const STOP_SEND: usize = 1;
const STOP_INVITE: usize = 2;

/// A view that holds a [`YmixChat`]: the chat's controls reach it through the view.
pub(crate) trait ChatHost: 'static {
    fn chat(&mut self) -> &mut YmixChat;
}

/// How long ago a message was: by the minute under an hour, then hours, then days.
fn chat_age(age_ms: i64) -> String {
    let minutes = age_ms / 60_000;
    match minutes {
        ..1 => t(Str::YmixChatNow).to_owned(),
        1..60 => tf(Str::YmixChatMinutesAgo, &[&minutes]),
        60..1440 => tf(Str::YmixChatHoursAgo, &[&(minutes / 60)]),
        _ => tf(Str::YmixChatDaysAgo, &[&(minutes / 1440)]),
    }
}

/// One line of the chat: a message, or an ended play that began between messages.
#[derive(Clone)]
enum ChatEntry {
    Message(Arc<YmixChatMessage>),
    Played(YmixPlay),
    /// Ended plays in a row, shown as one line until the reader opens it.
    FoldedPlays(Vec<YmixPlay>),
}

impl ChatEntry {
    fn at(&self) -> i64 {
        match self {
            Self::Message(message) => message.at,
            Self::Played(play) => play.starts_at,
            Self::FoldedPlays(plays) => plays[0].starts_at,
        }
    }
}

/// The room's messages with the ended plays this screen saw start, in time order (a play before messages of its own
/// time); the current play is not a line.
fn chat_entries(chat: &[Arc<YmixChatMessage>], now_seq: Option<i64>, seen: &[YmixPlay]) -> Vec<ChatEntry> {
    let oldest = chat.first().map_or(i64::MIN, |message| message.at);
    let mut entries: Vec<ChatEntry> = seen
        .iter()
        .filter(|play| play.starts_at >= oldest && Some(play.seq) != now_seq)
        .map(|play| ChatEntry::Played(play.clone()))
        .chain(chat.iter().cloned().map(ChatEntry::Message))
        .collect();
    entries.sort_by_key(|entry| (entry.at(), matches!(entry, ChatEntry::Message(_))));
    entries
}

/// `entries` with each run of `MIN_FOLDED_PLAYS` or more plays, no message between them, as one
/// [`ChatEntry::FoldedPlays`], unless `opened` holds the run's first seq.
fn fold_plays(entries: Vec<ChatEntry>, opened: &HashSet<i64>) -> Vec<ChatEntry> {
    let mut lines = Vec::with_capacity(entries.len());
    let mut run: Vec<YmixPlay> = Vec::new();
    let end_run = |run: &mut Vec<YmixPlay>, lines: &mut Vec<ChatEntry>| {
        if run.len() >= MIN_FOLDED_PLAYS && !opened.contains(&run[0].seq) {
            lines.push(ChatEntry::FoldedPlays(std::mem::take(run)));
        } else {
            lines.extend(run.drain(..).map(ChatEntry::Played));
        }
    };
    for entry in entries {
        match entry {
            ChatEntry::Played(play) => run.push(play),
            entry => {
                end_run(&mut run, &mut lines);
                lines.push(entry);
            }
        }
    }
    end_run(&mut run, &mut lines);
    lines
}

/// What the chat's lines are built from: they are rebuilt only when it changes.
type ChatKey = (usize, Option<i64>, Option<i64>, Option<i64>, usize, Option<i64>, usize);

fn played_line(play: &YmixPlay) -> String {
    [
        Some(play.title.clone()),
        play.score.map(|score| plural(Plural::YmixWonWith, i64::from(score), &[&format_count(score)])),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

/// The composer's pill for an account that may not write now.
fn muted_line(tones: Tones) -> Div {
    h_flex()
        .w_full()
        .min_h(px(COMPOSER_HEIGHT))
        .rounded(px(COMPOSER_HEIGHT / 2.))
        .bg(tones.settings_card)
        .px_4()
        .py_2()
        .gap_2()
        .items_center()
        .text_color(tones.ink_soft)
        .child(Icon::new(MaterialIcon::SpeakerNotesOffOutlined).size(px(SEND_ICON)))
        .child(label("ymix-chat-muted", t(Str::YmixChatMuted)).flex_1().min_w_0().text_size(px(14.)))
}

/// Under the chat for an account that isn't Premium: what opens the chat, and `button`, the way there
/// (the JVM `ChatInvite`).
fn chat_invite(tones: Tones, button: Option<Div>) -> Div {
    h_flex()
        .w_full()
        .rounded(px(INVITE_CORNER))
        .bg(tones.settings_card)
        .border_1()
        .border_color(tones.divider)
        .px(px(CHAT_BAR_INSET))
        .py_2()
        .gap(px(CHAT_BAR_INSET))
        .items_center()
        .child(
            div()
                .flex_shrink_0()
                .size(px(INVITE_PLATE))
                .rounded_full()
                .bg(tones.accent_soft)
                .flex()
                .items_center()
                .justify_center()
                .child(auto_mirrored(MaterialIcon::ChatOutlined).size(px(INVITE_ICON)).text_color(tones.accent)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    heading("ymix-chat-join-title", 3, t(Str::YmixChatJoinTitle))
                        .text_size(px(15.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(tones.ink_strong),
                )
                .child(
                    label("ymix-chat-join", t(Str::YmixChatJoinBody))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(tones.ink_muted),
                ),
        )
        .children(button)
}

pub(crate) struct YmixChat {
    room: Arc<YmixRoom>,
    accounts: Option<Arc<YmusicAccounts>>,
    log: Logger,
    /// The account and the store the invite opens.
    voting: YmixVoting,
    placeholder: Str,
    input: Option<Entity<TextareaState>>,
    sending: bool,
    /// The reader sits at the chat's newest line (the JVM `FollowChat`'s `atEnd`): new lines keep the list there.
    following: Cell<bool>,
    /// A chat list was drawn in the frame being rendered (the JVM `ChatOnScreen`).
    drawn: Cell<bool>,
    /// A chat list was drawn in the last frame: one drawn anew opens at its newest line.
    was_drawn: Cell<bool>,
    /// The plays this screen saw start in `plays_room`, oldest first: the chat shows each where it began.
    plays: Vec<YmixPlay>,
    plays_room: Option<String>,
    /// The folded runs of plays the reader opened, by their first play's seq.
    opened_plays: HashSet<i64>,
    entries: RefCell<Option<(ChatKey, Rc<Vec<ChatEntry>>)>>,
    focus: FocusList,
    footer_focus: FocusList,
    scroll: ScrollHandle,
    rows: LazyRows,
    _input_events: Option<Subscription>,
}

impl YmixChat {
    /// `placeholder` is the composer's empty text.
    pub(crate) fn new(room: Arc<YmixRoom>, voting: YmixVoting, log: Logger, placeholder: Str, cx: &App) -> Self {
        let accounts = crate::ymix_services::current(cx).map(|ymix| ymix.accounts.clone());
        let scroll = ScrollHandle::new();
        Self {
            room,
            accounts,
            log,
            voting,
            placeholder,
            input: None,
            sending: false,
            following: Cell::new(true),
            drawn: Cell::new(false),
            was_drawn: Cell::new(false),
            plays: Vec::new(),
            plays_room: None,
            opened_plays: HashSet::new(),
            entries: RefCell::default(),
            focus: FocusList::new(Some(scroll.clone())),
            footer_focus: FocusList::new(None),
            rows: LazyRows::new(scroll.clone(), CHAT_ROW_ESTIMATE),
            scroll,
            _input_events: None,
        }
    }

    pub(crate) fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// Where messages, reports and blocks go: the room on screen.
    pub(crate) fn set_room(&mut self, room: Arc<YmixRoom>) {
        self.room = room;
    }

    /// A frame begins: no chat list drawn yet.
    pub(crate) fn begin_frame(&self) {
        self.drawn.set(false);
    }

    /// A chat list is drawn in this frame.
    pub(crate) fn mark_drawn(&self) {
        self.drawn.set(true);
    }

    pub(crate) fn drawn(&self) -> bool {
        self.drawn.get()
    }

    /// The frame is built: the chat's scroll (the JVM `FollowChat`): a chat list drawn anew opens at its newest
    /// line; while the reader sits at the end it stays there as lines come and rows are measured, and once they
    /// scroll back new lines leave their place alone until they scroll to the end again. Only the reader moves the
    /// list off its end, so the offset as last laid out tells where they left it. The list keeps to its end as it
    /// is built ([`Self::list`]).
    pub(crate) fn end_frame(&self) {
        if self.drawn.get() {
            let at_end = self.scroll.offset().y <= -self.scroll.max_offset().y + px(CHAT_END_SLACK);
            if !self.was_drawn.get() {
                self.following.set(true);
            } else if self.following.get() != at_end {
                self.following.set(at_end);
            }
        }
        self.was_drawn.set(self.drawn.get());
    }

    /// Keeps the play that started for the chat (the last `MAX_CHAT_PLAYS` of the room shown) while `noting`.
    pub(crate) fn note_play(&mut self, state: &YmixRoomState, noting: bool) {
        if self.plays_room != state.room_id {
            self.plays_room = state.room_id.clone();
            self.forget_plays();
        }
        let Some(now) = &state.now else { return };
        if noting && !self.plays.iter().any(|play| play.seq == now.seq) {
            self.plays.push(now.clone());
            if self.plays.len() > MAX_CHAT_PLAYS {
                self.plays.remove(0);
            }
        }
    }

    pub(crate) fn forget_plays(&mut self) {
        self.plays.clear();
        self.opened_plays.clear();
    }

    /// The chat's lines, built again only when the chat, the current play, the plays seen or the runs opened
    /// changed.
    fn lines(&self, state: &YmixRoomState) -> Rc<Vec<ChatEntry>> {
        let now_seq = state.now.as_ref().map(|now| now.seq);
        let key: ChatKey = (
            state.chat.len(),
            state.chat.first().map(|message| message.id),
            state.chat.last().map(|message| message.id),
            now_seq,
            self.plays.len(),
            self.plays.last().map(|play| play.seq),
            self.opened_plays.len(),
        );
        let mut cached = self.entries.borrow_mut();
        if let Some((cached_key, entries)) = cached.as_ref()
            && *cached_key == key
        {
            return entries.clone();
        }
        let entries = Rc::new(fold_plays(chat_entries(&state.chat, now_seq, &self.plays), &self.opened_plays));
        *cached = Some((key, entries.clone()));
        entries
    }

    /// Opens the folded run of plays that starts at `seq`, for as long as the plays seen are kept.
    fn open_plays(&mut self, seq: i64) -> bool {
        self.opened_plays.insert(seq)
    }

    fn account_id(&self) -> Option<i64> {
        match self.accounts.as_ref()?.state() {
            YmusicAccountState::SignedIn(account) => Some(account.id),
            YmusicAccountState::SignedOut => None,
        }
    }

    /// The composer's field, made once the window is at hand.
    pub(crate) fn ensure_input<V: ChatHost>(&mut self, window: &mut Window, cx: &mut Context<V>) {
        if self.input.is_some() {
            return;
        }
        let placeholder = t(self.placeholder);
        let input = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder(placeholder).auto_grow(1, CHAT_MAX_LINES).submit_on_enter(true)
        });
        let subscription =
            cx.subscribe_in(&input, window, |host: &mut V, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let value = input.read(cx).value().to_string();
                    let kept: String = value.replace(['\r', '\n'], " ").chars().take(CHAT_MAX_CHARS).collect();
                    if kept != value {
                        input.update(cx, |input, cx| {
                            let caret = input.cursor().min(kept.len());
                            input.set_value(kept, window, cx);
                            input.set_selected_range(caret..caret, cx);
                        });
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => Self::send(host, window, cx),
                _ => {}
            });
        self._input_events = Some(subscription);
        self.input = Some(input);
    }

    /// Posts the composer's text; it is cleared once it went out.
    fn send<V: ChatHost>(host: &mut V, window: &mut Window, cx: &mut Context<V>) {
        let chat = host.chat();
        let Some(input) = chat.input.clone() else { return };
        let text = input.read(cx).value().trim().to_owned();
        if text.is_empty() || chat.sending {
            return;
        }
        chat.sending = true;
        cx.notify();
        let (room, log, accounts) = (chat.room.clone(), chat.log.clone(), chat.accounts.clone());
        cx.spawn_in(window, async move |this, cx| {
            let mut captcha_token: Option<String> = None;
            let sent = loop {
                let (chatting, message, token) = (room.clone(), text.clone(), captcha_token.clone());
                let Some(result) = core(cx, async move { chatting.chat(&message, token.as_deref()).await }).await
                else {
                    break false;
                };
                match result {
                    Ok(_) => break true,
                    Err(YmixError::CaptchaRequired(ticket)) => {
                        captcha_token = match solve_captcha(accounts.clone(), cx, ticket).await {
                            CaptchaOutcome::Passed(token) => Some(token),
                            CaptchaOutcome::Renew => None,
                            CaptchaOutcome::Cancelled => break false,
                        };
                    }
                    Err(error @ YmixError::Refusal(_)) => {
                        say(cx, ymix_error_text(&error, true));
                        break false;
                    }
                    Err(error) => {
                        capture_unless_environmental(&log, &error, "ymix: chat failed");
                        say(cx, ymix_error_text(&error, false));
                        break false;
                    }
                }
            };
            this.update_in(cx, |host, window, cx| {
                let chat = host.chat();
                if sent && let Some(input) = &chat.input {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
                chat.sending = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn report(&self, message: Arc<YmixChatMessage>, window: &mut Window, cx: &mut App) {
        let (room, log) = (self.room.clone(), self.log.clone());
        window
            .spawn(cx, async move |cx| {
                let result = core(cx, async move { room.report_message(&message).await }).await;
                match result {
                    Some(Ok(())) => say(cx, t(Str::YmixReported).to_owned()),
                    Some(Err(error)) => attempt_failed(cx, &log, &error, "report message"),
                    None => {}
                }
            })
            .detach();
    }

    fn delete_message(&self, message: Arc<YmixChatMessage>, window: &mut Window, cx: &mut App) {
        let (room, log) = (self.room.clone(), self.log.clone());
        window
            .spawn(cx, async move |cx| {
                let result = core(cx, async move { room.delete_message(&message).await }).await;
                if let Some(Err(error)) = result {
                    attempt_failed(cx, &log, &error, "delete message");
                }
            })
            .detach();
    }

    fn block(&self, message: Arc<YmixChatMessage>, window: &mut Window, cx: &mut App) {
        let (room, log) = (self.room.clone(), self.log.clone());
        let user = message.nickname.clone();
        window
            .spawn(cx, async move |cx| {
                let result = core(cx, async move { room.block(&message).await }).await;
                match result {
                    Some(Ok(())) => say(cx, tf(Str::YmixBlocked, &[&user])),
                    Some(Err(error)) => attempt_failed(cx, &log, &error, "block"),
                    None => {}
                }
            })
            .detach();
    }

    /// The chat's scroll container and lines, kept at the newest while the reader is there; the `reported` messages
    /// show as hidden.
    pub(crate) fn list<V: ChatHost>(
        &self,
        id: &'static str,
        state: &YmixRoomState,
        reported: &BTreeSet<i64>,
        server_now: i64,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> AnyElement {
        // gpui scrolls at the container's next layout: asked from here, it is this one's, not a later frame's
        // after the reader scrolled away.
        if self.following.get() {
            self.scroll.scroll_to_bottom();
        }
        let rows = self.rows(state, reported, server_now, Tones::of(cx), window, cx);
        div()
            .id(id)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(v_flex().w_full().min_h_full().justify_end().child(rows))
            .into_any_element()
    }

    /// The empty state and the chat's lines, oldest first; a play shows as a line where it began (the JVM
    /// `chatItems`).
    fn rows<V: ChatHost>(
        &self,
        state: &YmixRoomState,
        reported: &BTreeSet<i64>,
        server_now: i64,
        tones: Tones,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Div {
        let account_id = self.account_id();
        let signed_in = account_id.is_some();
        let entries = self.lines(state);
        let reported = reported.clone();
        let stops = self.focus.list_stops(0..entries.len(), window, cx);
        let kept = stops.kept();
        let host = cx.entity().downgrade();
        let rows = self.rows.render(entries.len(), 0., kept, window, |index| {
            let message = match &entries[index] {
                ChatEntry::Message(message) => message,
                ChatEntry::Played(play) => {
                    let line = played_line(play);
                    let row = list_item(div().id(("ymix-chat-played", index)), index + 1).aria_label(line.clone());
                    return self
                        .focus
                        .item(index, row, cx)
                        .w_full()
                        .px_4()
                        .py_1()
                        .child(
                            div()
                                .w_full()
                                .rounded(px(8.))
                                .bg(tones.accent_soft)
                                .p_2()
                                .line_clamp(2)
                                .text_center()
                                .text_size(px(12.))
                                .text_color(tones.accent)
                                .child(line),
                        )
                        .into_any_element();
                }
                ChatEntry::FoldedPlays(plays) => {
                    let line =
                        tf(Str::YmixChatPlayedSongs, &[&format_count(i32::try_from(plays.len()).unwrap_or(i32::MAX))]);
                    let seq = plays[0].seq;
                    let open = {
                        let host = host.clone();
                        Rc::new(move |cx: &mut App| {
                            host.update(cx, |host, cx| {
                                if host.chat().open_plays(seq) {
                                    cx.notify();
                                }
                            })
                            .ok();
                        })
                    };
                    let on_enter = open.clone();
                    let row = div().id(("ymix-chat-plays", index)).role(Role::Button).aria_label(line.clone());
                    return self
                        .focus
                        .item(index, row, cx)
                        .w_full()
                        .px_4()
                        .py_1()
                        .child(
                            h_flex()
                                .w_full()
                                .justify_center()
                                .rounded(px(8.))
                                .bg(tones.accent_soft)
                                .p_2()
                                .cursor_pointer()
                                .text_size(px(12.))
                                .text_color(tones.accent)
                                .child(line)
                                .child(Icon::new(MaterialIcon::ExpandMore).size(px(16.)).text_color(tones.accent)),
                        )
                        .on_click(move |_, _, cx| open(cx))
                        .on_action(move |_: &Confirm, _, cx| on_enter(cx))
                        .into_any_element();
                }
            };
            let is_reported = reported.contains(&message.id);
            let mine = account_id.is_some() && message.user_id == account_id;
            let can_menu = signed_in && !is_reported;
            let age = chat_age(server_now - message.at);
            let text = if is_reported { t(Str::YmixChatReported).to_owned() } else { message.text.clone() };
            let badge = message.badge;
            let spoken = [
                Some(message.nickname.clone()),
                badge.map(|badge| badge_donor_name(badge).to_owned()),
                Some(age.clone()),
                Some(text.clone()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let menu = can_menu.then(|| {
                let (host, message) = (host.clone(), message.clone());
                ItemMenu::new(move |menu, _, _| {
                    if mine {
                        let (host, message) = (host.clone(), message.clone());
                        return menu.item(
                            PopupMenuItem::new(t(Str::YmixChatDelete))
                                .icon(Icon::new(MaterialIcon::DeleteOutlined))
                                .on_click(move |_, window, cx| {
                                    host.update(cx, |host, cx| host.chat().delete_message(message.clone(), window, cx))
                                        .ok();
                                }),
                        );
                    }
                    let (report_host, report_message) = (host.clone(), message.clone());
                    let menu = menu.item(
                        PopupMenuItem::new(t(Str::YmixChatReport))
                            .icon(Icon::new(MaterialIcon::FlagOutlined))
                            .on_click(move |_, window, cx| {
                                report_host
                                    .update(cx, |host, cx| host.chat().report(report_message.clone(), window, cx))
                                    .ok();
                            }),
                    );
                    if message.user_id.is_none() {
                        return menu;
                    }
                    let (block_host, block_message) = (host.clone(), message.clone());
                    menu.item(
                        PopupMenuItem::new(tf(Str::YmixChatBlock, &[&message.nickname]))
                            .icon(Icon::new(MaterialIcon::Close))
                            .on_click(move |_, window, cx| {
                                block_host
                                    .update(cx, |host, cx| host.chat().block(block_message.clone(), window, cx))
                                    .ok();
                            }),
                    )
                })
            });
            let more = menu.as_ref().map(|menu| {
                let button = sized_action_icon(
                    ("ymix-chat-more", index),
                    MaterialIcon::MoreVert,
                    t(Str::YmixChatOptions),
                    18.,
                    36.,
                );
                menu.dropdown(self.focus.menu_button(index, button, cx), Anchor::TopRight)
            });
            let row = list_item(h_flex().id(("ymix-chat", index)), index + 1).aria_label(spoken);
            let row = self
                .focus
                .item(index, row, cx)
                .w_full()
                .pl_4()
                .pr_2()
                .py_1()
                .gap_2()
                .items_start()
                .child(match badge {
                    Some(badge) => {
                        badge_avatar(&message.nickname, CHAT_AVATAR, badge_colors(badge, cx).ink, tones.surface)
                    }
                    None => avatar(&message.nickname, CHAT_AVATAR),
                })
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .items_center()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(14.))
                                        .font_bold()
                                        .text_color(tones.ink_strong)
                                        .child(message.nickname.clone()),
                                )
                                .when_some(badge, |line, badge| {
                                    line.child(badge_chip(("ymix-chat-badge", index), badge, false, cx))
                                })
                                .child(div().text_size(px(12.)).text_color(tones.ink_soft).child(age)),
                        )
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(if is_reported { tones.ink_soft } else { tones.ink_strong })
                                .when(is_reported, |line| line.italic())
                                .child(text),
                        ),
                )
                .children(more);
            on_right_click(row, menu.as_ref()).into_any_element()
        });
        let empty = state.chat.is_empty().then(|| {
            announced("ymix-chat-empty", t(Str::YmixChatEmpty))
                .w_full()
                .p_6()
                .text_center()
                .text_size(px(13.))
                .text_color(tones.ink_soft)
        });
        let list = stops.wrap(div().id("ymix-chat-list").w_full().child(rows), Some(t(Str::YmixTabChat).into()), cx);
        v_flex().w_full().children(empty).child(list)
    }

    /// Under the chat: the composer, the muted line for a Premium account, or for the rest the bar
    /// inviting them in (the JVM `ChatFooter`).
    pub(crate) fn footer<V: ChatHost>(&self, me: Option<&YmixMe>, window: &Window, cx: &mut Context<V>) -> Div {
        let tones = Tones::of(cx);
        let signed_in = self.account_id().is_some();
        let footer: AnyElement = if me.is_some_and(|me| me.can_chat) {
            self.composer(tones, window, cx).into_any_element()
        } else if signed_in && me.is_some_and(|me| me.premium) {
            muted_line(tones).into_any_element()
        } else {
            chat_invite(tones, self.invite_button(signed_in, tones, cx)).into_any_element()
        };
        div().w_full().px(px(CHAT_BAR_INSET)).py_2().child(footer)
    }

    /// The way into the chat: sign-in while signed out, then the ticket shop, where there is a store.
    fn invite_button<V: ChatHost>(&self, signed_in: bool, tones: Tones, cx: &mut Context<V>) -> Option<Div> {
        let button = if signed_in {
            if !self.voting.has_store() {
                return None;
            }
            green_button("ymix-get-tickets", t(Str::YmixStoreGetTickets), tones, cx).on_click(cx.listener(
                |host: &mut V, _, window, cx| {
                    let voting = host.chat().voting.clone();
                    voting.open_store(window, cx);
                },
            ))
        } else {
            green_button("ymix-chat-sign-in", t(Str::YmixSignIn), tones, cx).on_click(cx.listener(
                |host: &mut V, _, window, cx| {
                    let voting = host.chat().voting.clone();
                    voting.show_account(window, cx);
                },
            ))
        };
        Some(self.footer_focus.button(STOP_INVITE, button, cx))
    }

    /// The chat's field, a pill that grows with the message and sends it; Enter sends too (the JVM
    /// `ChatComposer`).
    fn composer<V: ChatHost>(&self, tones: Tones, window: &Window, cx: &mut Context<V>) -> Div {
        let Some(input) = self.input.clone() else { return div() };
        let draft = input.read(cx).value();
        let ready = !draft.trim().is_empty() && !self.sending;
        let left = CHAT_MAX_CHARS.saturating_sub(draft.chars().count());
        let focused = input.focus_handle(cx).is_focused(window);
        let fill = if ready { tones.accent } else { transparent_black() };
        let shift = if ym_i18n::is_rtl() { -SEND_ICON_SHIFT } else { SEND_ICON_SHIFT };
        let icon = auto_mirrored(MaterialIcon::Send).size(px(SEND_ICON)).text_color(if ready {
            tones.on_accent
        } else {
            tones.ink_faint
        });
        let send = solid_button(
            "ymix-chat-send",
            (fill, tones.on_accent, tones.accent.opacity(0.9), tones.accent.opacity(0.8)),
            cx,
        )
        .rounded_full()
        .size(px(SEND_BUTTON))
        .p_0()
        .accessibility_label(t(Str::YmixChatSend))
        .tooltip(t(Str::YmixChatSend))
        .disabled(!ready)
        .child(div().relative().left(px(shift)).child(icon))
        .on_click(cx.listener(|host: &mut V, _, window, cx| Self::send(host, window, cx)));
        let field = Textarea::new(&input).appearance(false).text_size(px(15.));
        v_flex()
            .w_full()
            .gap_1()
            .when(CHAT_LINK.is_match(&draft), |composer| {
                composer.child(
                    label("ymix-chat-links", t(Str::YmixChatLinks))
                        .px_4()
                        .text_size(px(12.))
                        .text_color(tones.ink_soft),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .min_h(px(COMPOSER_HEIGHT))
                    .rounded(px(COMPOSER_HEIGHT / 2.))
                    .border_1()
                    .border_color(if focused { tones.accent } else { transparent_black() })
                    .bg(tones.field_pill)
                    .pl(px(6.))
                    .pr(px(3.))
                    .items_end()
                    .child(
                        self.footer_focus
                            .field(STOP_FIELD, &input.focus_handle(cx), field, cx)
                            .flex_1()
                            .min_w_0()
                            .py(px(3.)),
                    )
                    .when(left <= CHAT_CHARS_LEFT_SHOWN, |pill| {
                        pill.child(
                            h_flex()
                                .h(px(COMPOSER_HEIGHT - 2.))
                                .px_2()
                                .items_center()
                                .text_size(px(12.))
                                .font_bold()
                                .text_color(tones.accent)
                                .child(left.to_string()),
                        )
                    })
                    .child(self.footer_focus.button(STOP_SEND, send, cx).mb(px(3.))),
            )
    }
}
