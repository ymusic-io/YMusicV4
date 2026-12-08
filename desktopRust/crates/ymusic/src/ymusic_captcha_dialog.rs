//! The service's slider check (the JVM `YmusicCaptchaDialog`): drag the piece into the gap. The drop
//! x and the drag track go to the service; a pass answers the caller with the token, a miss loads
//! another puzzle for the same ticket.

use std::sync::Arc;
use std::time::Instant;

use futures::channel::oneshot;
use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::component::slider::Slider;
use gpui_kit::component::{ActiveTheme, WindowExt, h_flex, v_flex};
use gpui_kit::*;
use image::{Frame, RgbaImage};
use ym_common::log::Logger;
use ym_i18n::{Str, t, tf};
use ym_ymusic_account::{
    CaptchaAnswer, CaptchaChallenge, TrackPoint, YmusicAccountError, YmusicAccounts, capture_unless_environmental,
};

use crate::a11y::{FocusList, SliderStop, alert, label};
use crate::elevated_dialog::{DEFAULT_WIDTH, ROW_HORIZONTAL, button_bar, chrome, press, text_button, title_bar};
use crate::graph::{AppGraph, on_core};
use crate::spinner::Spinner;
use crate::ymusic_account_dialog::account_error_text;

const STOP_SLIDER: usize = 0;
const STOP_CANCEL: usize = 1;
const STOP_VERIFY: usize = 2;
const PICTURE_CODE: &str = "R97002";

/// How a slider check ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptchaOutcome {
    /// Repeat the guarded call with this token.
    Passed(String),
    /// The ticket is spent: repeat the guarded call without a token, for a fresh 428 and ticket.
    Renew,
    Cancelled,
}

/// A puzzle with its pictures decoded for drawing.
struct ShownChallenge {
    challenge: CaptchaChallenge,
    picture: Arc<RenderImage>,
    piece: Arc<RenderImage>,
}

#[derive(Debug)]
enum LoadError {
    Account(YmusicAccountError),
    Picture(image::ImageError),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::Account(error) => error.fmt(formatter),
            LoadError::Picture(error) => write!(formatter, "{PICTURE_CODE} captcha picture does not decode: {error}"),
        }
    }
}

impl std::error::Error for LoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LoadError::Account(error) => error.source(),
            LoadError::Picture(error) => Some(error),
        }
    }
}

/// gpui draws BGRA held in an `RgbaImage`.
fn render_image(bytes: &[u8]) -> Result<Arc<RenderImage>, image::ImageError> {
    let mut pixels = image::load_from_memory(bytes)?.to_rgba8();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let frame: RgbaImage = pixels;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(frame)])))
}

fn shown(challenge: CaptchaChallenge) -> Result<ShownChallenge, LoadError> {
    let picture = render_image(&challenge.image).map_err(LoadError::Picture)?;
    let piece = render_image(&challenge.piece).map_err(LoadError::Picture)?;
    Ok(ShownChallenge { challenge, picture, piece })
}

pub struct YmusicCaptchaDialog {
    accounts: Arc<YmusicAccounts>,
    log: Logger,
    ticket: String,
    /// Answered once.
    answer: Option<oneshot::Sender<CaptchaOutcome>>,
    challenge: Option<ShownChallenge>,
    error: Option<String>,
    missed: bool,
    busy: bool,
    drop_x: f32,
    track: Vec<TrackPoint>,
    drag_start: Option<Instant>,
    /// The piece left its start since the puzzle loaded: Verify can send it.
    moved: bool,
    /// A pointer dragged the piece: its release sends the answer.
    dragged: bool,
    /// The slider's changes since the pointer went down on it; `None` while no pointer is down.
    pointer_changes: Option<u32>,
    slider: Entity<SliderState>,
    focus: FocusList,
    task: Option<Task<()>>,
    _slider_subscription: Subscription,
}

impl YmusicCaptchaDialog {
    /// Opens the check for a 428's `ticket` over whatever is open; the receiver gets how it ended.
    pub fn open(
        accounts: Arc<YmusicAccounts>,
        ticket: String,
        window: &mut Window,
        cx: &mut App,
    ) -> oneshot::Receiver<CaptchaOutcome> {
        let (sender, receiver) = oneshot::channel();
        let log = cx.global::<AppGraph>().log.fork("ymusic-captcha");
        let view = cx.new(|cx| {
            let (slider, subscription) = Self::new_slider(1., window, cx);
            let mut dialog = Self {
                accounts,
                log,
                ticket,
                answer: Some(sender),
                challenge: None,
                error: None,
                missed: false,
                busy: true,
                drop_x: 0.,
                track: Vec::new(),
                drag_start: None,
                moved: false,
                dragged: false,
                pointer_changes: None,
                slider,
                focus: FocusList::modal(None, cx),
                task: None,
                _slider_subscription: subscription,
            };
            dialog.load(window, cx);
            dialog
        });
        window.open_dialog(cx, move |dialog, window, _| {
            let closing = view.clone();
            chrome(dialog, DEFAULT_WIDTH, window)
                .overlay_closable(false)
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| closing.update(cx, |dialog, _| dialog.finish(CaptchaOutcome::Cancelled)))
                .child(view.clone())
        });
        receiver
    }

    fn new_slider(max: f32, window: &mut Window, cx: &mut Context<Self>) -> (Entity<SliderState>, Subscription) {
        let slider = cx.new(|_| SliderState::new().min(0.).max(max).step(0.1).default_value(0.));
        let subscription = cx.subscribe_in(&slider, window, |dialog: &mut Self, _, event: &SliderEvent, window, cx| {
            match event {
                SliderEvent::Change(value) => {
                    let start = *dialog.drag_start.get_or_insert_with(Instant::now);
                    dialog.drop_x = value.end();
                    let time_ms = i64::try_from(start.elapsed().as_millis()).unwrap_or(i64::MAX);
                    dialog.track.push(TrackPoint { time_ms, x: dialog.drop_x });
                    dialog.moved = true;
                    // The press itself is one change; a second one under the same press is a drag.
                    if let Some(changes) = &mut dialog.pointer_changes {
                        *changes += 1;
                        dialog.dragged |= *changes >= 2;
                    }
                }
                SliderEvent::Release(_) => {
                    dialog.pointer_changes = None;
                    if dialog.dragged && !dialog.track.is_empty() && !dialog.busy {
                        dialog.submit(window, cx);
                    }
                }
            }
            cx.notify();
        });
        (slider, subscription)
    }

    fn finish(&mut self, outcome: CaptchaOutcome) {
        if let Some(answer) = self.answer.take() {
            // The caller stopped waiting (its page closed): nothing is left to answer.
            let _ = answer.send(outcome);
        }
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        self.error = None;
        self.drop_x = 0.;
        self.track.clear();
        self.drag_start = None;
        self.moved = false;
        self.dragged = false;
        self.pointer_changes = None;
        self.slider.update(cx, |slider, cx| slider.set_value(0., window, cx));
        let (accounts, ticket) = (self.accounts.clone(), self.ticket.clone());
        let load = on_core(cx, async move {
            match accounts.captcha(&ticket).await.map_err(LoadError::Account)? {
                Some(challenge) => shown(challenge).map(Some),
                None => Ok(None),
            }
        });
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(result) = load.await else { return };
            this.update_in(cx, |dialog, window, cx| {
                dialog.busy = false;
                match result {
                    Ok(None) => {
                        dialog.finish(CaptchaOutcome::Renew);
                        window.close_dialog(cx);
                    }
                    Ok(Some(shown)) => {
                        let range = (shown.challenge.width - shown.challenge.piece_size) as f32;
                        let (slider, subscription) = Self::new_slider(range, window, cx);
                        dialog.slider = slider;
                        dialog._slider_subscription = subscription;
                        if let Some(old) = dialog.challenge.replace(shown) {
                            window.drop_image(old.picture).ok();
                            window.drop_image(old.piece).ok();
                        }
                    }
                    Err(LoadError::Account(error)) => {
                        capture_unless_environmental(&dialog.log, &error, "loading a captcha failed");
                        dialog.error = Some(account_error_text(&error));
                    }
                    Err(error @ LoadError::Picture(_)) => {
                        dialog.log.capture_error("loading a captcha failed", &error);
                        dialog.error = Some(tf(Str::ErrorGeneric, &[&PICTURE_CODE]));
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.challenge.as_ref().map(|shown| shown.challenge.id.clone()) else { return };
        self.busy = true;
        let (accounts, drop_x, track) = (self.accounts.clone(), self.drop_x, self.track.clone());
        let solve = on_core(cx, async move { accounts.solve_captcha(&id, drop_x, &track).await });
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(result) = solve.await else { return };
            this.update_in(cx, |dialog, window, cx| match result {
                Ok(CaptchaAnswer::Token(token)) => {
                    dialog.finish(CaptchaOutcome::Passed(token));
                    window.close_dialog(cx);
                }
                Ok(CaptchaAnswer::Wrong) => {
                    dialog.missed = true;
                    dialog.load(window, cx);
                }
                Ok(CaptchaAnswer::Expired) => dialog.load(window, cx),
                Err(error) => {
                    capture_unless_environmental(&dialog.log, &error, "solving a captcha failed");
                    dialog.error = Some(account_error_text(&error));
                    dialog.busy = false;
                    cx.notify();
                }
            })
            .ok();
        }));
        cx.notify();
    }

    fn picture(&self, shown: &ShownChallenge) -> impl IntoElement {
        let challenge = &shown.challenge;
        let (width, height) = (challenge.width.max(1) as f32, challenge.height.max(1) as f32);
        let piece = challenge.piece_size as f32;
        div()
            .id("captcha-picture")
            .role(Role::Image)
            .aria_label(t(Str::YmusicAccountCaptchaImage))
            .layout_direction(LayoutDirection::Ltr)
            .relative()
            .w_full()
            .aspect_ratio(width / height)
            .rounded(px(12.))
            .overflow_hidden()
            .child(img(shown.picture.clone()).absolute().inset_0().size_full())
            .child(
                img(shown.piece.clone())
                    .absolute()
                    .left(relative(self.drop_x / width))
                    .top(relative(challenge.piece_y as f32 / height))
                    .w(relative(piece / width))
                    .h(relative(piece / height)),
            )
    }
}

impl Render for YmusicCaptchaDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (prompt, prompt_color) = if self.missed {
            (t(Str::YmusicAccountCaptchaWrong), theme.foreground)
        } else {
            (t(Str::YmusicAccountCaptchaIntro), theme.muted_foreground)
        };
        let mut body =
            v_flex().w_full().px(px(ROW_HORIZONTAL)).py(px(16.)).gap(px(16.)).child(
                label("captcha-prompt", prompt).text_size(px(14.)).line_height(px(20.)).text_color(prompt_color),
            );
        body = match &self.challenge {
            None => body.child(
                h_flex()
                    .w_full()
                    .aspect_ratio(16. / 9.)
                    .justify_center()
                    .items_center()
                    .children(self.busy.then(Spinner::new)),
            ),
            Some(shown) => {
                let range = (shown.challenge.width - shown.challenge.piece_size) as f32;
                let name = t(Str::YmusicAccountCaptchaSlider);
                let stop = SliderStop { step: Some(range / 100.), ..SliderStop::new("captcha-slider", name) };
                let slider = Slider::new(&self.slider).accessibility_label(name).disabled(self.busy);
                body.child(self.picture(shown)).child(
                    div()
                        .w_full()
                        .h(px(48.))
                        .flex()
                        .items_center()
                        .capture_any_mouse_down(cx.listener(|dialog, _: &MouseDownEvent, _, _| {
                            dialog.pointer_changes = Some(0);
                        }))
                        .child(self.focus.slider(STOP_SLIDER, &self.slider, stop, slider, cx).w_full()),
                )
            }
        };
        if let Some(error) = &self.error {
            body = body.child(alert("captcha-error", error.clone()).text_size(px(13.)).text_color(theme.danger));
        }
        let cancel = press(
            &self.focus,
            STOP_CANCEL,
            text_button("captcha-cancel", t(Str::DialogCancel), false, true, cx),
            true,
            cx.listener(|dialog, _: &ClickEvent, window, cx| {
                dialog.finish(CaptchaOutcome::Cancelled);
                window.close_dialog(cx);
            }),
            cx,
        );
        let can_verify = self.moved && !self.busy && self.challenge.is_some();
        let verify = press(
            &self.focus,
            STOP_VERIFY,
            text_button("captcha-verify", t(Str::YmusicAccountVerify), true, can_verify, cx),
            can_verify,
            cx.listener(|dialog, _: &ClickEvent, window, cx| dialog.submit(window, cx)),
            cx,
        );
        v_flex()
            .w_full()
            .child(title_bar(t(Str::YmusicAccountCaptchaTitle), cx))
            .child(body)
            .child(button_bar(h_flex().child(cancel).child(verify), cx))
    }
}
