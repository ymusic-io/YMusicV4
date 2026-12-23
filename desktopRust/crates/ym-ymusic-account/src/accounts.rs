use std::sync::{Arc, PoisonError};

use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::{Mutex, watch};
use ym_common::log::Logger;
use ym_settings::SettingsStore;

use crate::api::{
    BoxError, CaptchaAnswer, CaptchaChallenge, HttpYmusicAccountApi, SignUpResult, SignedInSession, TrackPoint,
    YmusicAccount, YmusicAccountApi, YmusicAccountError, YmusicAccountRefusal, YmusicAccountResult, YmusicDevice,
};

/// The ymusic account's bearer token; empty = signed out.
pub const TOKEN_KEY: &str = "ymusicAccount.token";
/// The account as the service last described it (JSON), shown until the next refresh answers.
pub const ACCOUNT_KEY: &str = "ymusicAccount.account";
/// A random UUID per install for the account service's sign-up limits; never the telemetry device
/// id, which stays account-free.
pub const INSTALL_ID_KEY: &str = "ymusicAccount.installId";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YmusicAccountState {
    SignedOut,
    SignedIn(YmusicAccount),
}

/// A network failure is the user's environment, worth a warning; anything else is captured.
pub fn capture_unless_environmental(log: &Logger, error: &YmusicAccountError, message: &str) {
    if error.is_network() {
        log.warn(message, Some(error));
    } else {
        log.capture_error(message, error);
    }
}

/// The process's ymusic account: the session token kept in the settings, the account it belongs to,
/// and every account call made with it. One per process (AppGraph); screens only read
/// [`Self::state`] and call these. A call the service answers `unauthorized` (the session ended
/// elsewhere) signs out here. A call's answer only acts on the session while it is still the one the
/// call was made with.
pub struct YmusicAccounts<Api = HttpYmusicAccountApi> {
    api: Api,
    settings: Arc<dyn SettingsStore>,
    log: Logger,
    /// Held while a call's answer acts on the session, and while signing in.
    session_lock: Mutex<()>,
    install_id_lock: Mutex<()>,
    /// Stored beside a cached account that can't be read: signed out, and sent once more only to end its session.
    unreadable_token: Option<String>,
    state: watch::Sender<YmusicAccountState>,
    /// The start's refresh, or its ending of an unreadable account's session, while it runs;
    /// [`Self::close`] ends it.
    starting: std::sync::Mutex<Option<tokio::task::AbortHandle>>,
}

impl<Api: YmusicAccountApi + 'static> YmusicAccounts<Api> {
    /// Starts signed in with the cached account when there is a token (and re-reads it from the
    /// service), so the UI needn't wait for the network; signed out when that account can't be read.
    pub fn new(api: Api, settings: Arc<dyn SettingsStore>, tokio: &Handle, logger: &Logger) -> Arc<Self> {
        let log = logger.fork("ymusic-account");
        let mut accounts = Self {
            api,
            settings,
            log,
            session_lock: Mutex::new(()),
            install_id_lock: Mutex::new(()),
            unreadable_token: None,
            state: watch::Sender::new(YmusicAccountState::SignedOut),
            starting: std::sync::Mutex::new(None),
        };
        let stored = accounts.stored_token();
        let cached = stored.as_ref().and_then(|_| accounts.cached_account());
        match cached {
            Some(account) => {
                accounts.state.send_replace(YmusicAccountState::SignedIn(account));
            }
            None => accounts.unreadable_token = stored.clone(),
        }
        let accounts = Arc::new(accounts);
        let starting = if let Some(token) = accounts.unreadable_token.clone() {
            let ending = accounts.clone();
            Some(tokio.spawn(async move {
                ending.if_current(None, async || ending.forget().await).await;
                ending.end_on_service(&token).await;
            }))
        } else if stored.is_some() {
            let refreshing = accounts.clone();
            Some(tokio.spawn(async move {
                if let Err(error) = refreshing.refresh().await {
                    capture_unless_environmental(&refreshing.log, &error, "ymusic account refresh failed");
                }
            }))
        } else {
            None
        };
        *accounts.starting.lock().unwrap_or_else(PoisonError::into_inner) = starting.map(|task| task.abort_handle());
        accounts
    }

    /// Ends the start's refresh or session ending: the service is going away. The session stays in
    /// the settings.
    pub fn close(&self) {
        if let Some(task) = self.starting.lock().unwrap_or_else(PoisonError::into_inner).take() {
            task.abort();
        }
    }

    pub fn state(&self) -> YmusicAccountState {
        self.state.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<YmusicAccountState> {
        self.state.subscribe()
    }

    /// Re-reads the account from the service; signs out when the session is gone.
    pub async fn refresh(&self) -> YmusicAccountResult<()> {
        self.authed_then(async |token| self.api.me(&token).await, async |account| self.remember(account).await)
            .await
            .map(|_| ())
    }

    pub async fn sign_up(
        &self,
        nickname: &str,
        username: &str,
        password: &str,
        email: Option<&str>,
        captcha_token: Option<&str>,
    ) -> YmusicAccountResult<SignUpResult> {
        let install_id = self.install_id().await;
        let result = self.api.sign_up(nickname, username, password, email, captcha_token, &install_id).await?;
        self.sign_in(&result.session).await;
        Ok(result)
    }

    pub async fn log_in(&self, login: &str, password: &str, captcha_token: Option<&str>) -> YmusicAccountResult<()> {
        let install_id = self.install_id().await;
        let session = self.api.log_in(login, password, captcha_token, &install_id).await?;
        self.sign_in(&session).await;
        Ok(())
    }

    /// This install as the service knows it: what another install needs to open a session for it
    /// ([`Self::create_device_session`]).
    pub async fn device(&self) -> YmusicDevice {
        YmusicDevice { install_id: self.install_id().await, platform: self.api.platform().to_owned() }
    }

    /// A session of this account for another install ([`Self::device`]): the token it signs in with
    /// ([`Self::sign_in_with_token`]).
    pub async fn create_device_session(&self, device: &YmusicDevice, device_name: &str) -> YmusicAccountResult<String> {
        self.authed(async |token| {
            self.api.create_device_session(&token, &device.install_id, &device.platform, device_name).await
        })
        .await
    }

    /// Ends a session [`Self::create_device_session`] opened that never reached its device; best effort (it
    /// expires anyway).
    pub async fn end_device_session(&self, token: &str) {
        self.end_on_service(token).await;
    }

    /// Signs in with a session another install of the account opened for this one; a token the service
    /// turns down is not kept.
    pub async fn sign_in_with_token(&self, token: &str) -> YmusicAccountResult<()> {
        let account = self.api.me(token).await?;
        self.sign_in(&SignedInSession { token: token.to_owned(), account }).await;
        Ok(())
    }

    /// Signed out here at once; ending the session on the service is best effort (it expires anyway).
    pub async fn log_out(&self) {
        let Some(token) = self.token() else { return };
        self.if_current(Some(&token), async || self.forget().await).await;
        self.end_on_service(&token).await;
    }

    pub async fn set_nickname(&self, nickname: &str) -> YmusicAccountResult<()> {
        self.authed_then(
            async |token| self.api.set_nickname(&token, nickname).await,
            async |account| self.remember(account).await,
        )
        .await
        .map(|_| ())
    }

    pub async fn change_password(&self, password: &str, new_password: &str) -> YmusicAccountResult<()> {
        self.authed(async |token| self.api.change_password(&token, password, new_password).await).await
    }

    pub async fn bind_email(&self, email: &str) -> YmusicAccountResult<()> {
        self.authed(async |token| self.api.bind_email(&token, email).await).await?;
        self.refresh().await
    }

    pub async fn verify_email(&self, code: &str) -> YmusicAccountResult<()> {
        self.authed_then(
            async |token| self.api.verify_email(&token, code).await,
            async |account| self.remember(account).await,
        )
        .await
        .map(|_| ())
    }

    pub async fn recover(&self, login: &str) -> YmusicAccountResult<()> {
        self.api.recover(login).await
    }

    pub async fn recover_confirm(&self, login: &str, code: &str, new_password: &str) -> YmusicAccountResult<()> {
        let install_id = self.install_id().await;
        let session = self.api.recover_confirm(login, code, new_password, &install_id).await?;
        self.sign_in(&session).await;
        Ok(())
    }

    pub async fn delete(&self, password: &str) -> YmusicAccountResult<()> {
        self.authed_then(async |token| self.api.delete_account(&token, password).await, async |_| self.forget().await)
            .await
    }

    pub async fn captcha(&self, ticket: &str) -> YmusicAccountResult<Option<CaptchaChallenge>> {
        self.api.captcha(ticket).await
    }

    pub async fn solve_captcha(&self, id: &str, x: f32, track: &[TrackPoint]) -> YmusicAccountResult<CaptchaAnswer> {
        self.api.solve_captcha(id, x, track).await
    }

    /// The bearer token for the other services on this host (ymix); `None` while signed out.
    pub fn session_token(&self) -> Option<String> {
        self.token()
    }

    /// Another service answered `unauthorized` for `token`: that session is over, sign out unless it was
    /// replaced.
    pub async fn session_ended(&self, token: &str) {
        self.if_current(Some(token), async || self.forget().await).await;
    }

    async fn authed<T>(&self, call: impl AsyncFnOnce(String) -> YmusicAccountResult<T>) -> YmusicAccountResult<T> {
        self.authed_then(call, async |_| {}).await
    }

    /// `call` with the session token; its answer reaches `then` (and its `unauthorized` signs out) only
    /// while that token is still the current one.
    async fn authed_then<T>(
        &self,
        call: impl AsyncFnOnce(String) -> YmusicAccountResult<T>,
        then: impl AsyncFnOnce(&T),
    ) -> YmusicAccountResult<T> {
        let Some(token) = self.token() else {
            self.if_current(None, async || self.forget().await).await;
            return Err(YmusicAccountError::Refusal(YmusicAccountRefusal {
                reason: "unauthorized".to_owned(),
                status: 401,
                next_at: None,
            }));
        };
        let result = call(token.clone()).await;
        match &result {
            Err(YmusicAccountError::Refusal(refusal)) if refusal.reason == "unauthorized" => {
                self.if_current(Some(&token), async || self.forget().await).await;
            }
            Ok(answer) => self.if_current(Some(&token), async || then(answer).await).await,
            Err(_) => {}
        }
        result
    }

    async fn if_current(&self, token: Option<&str>, block: impl AsyncFnOnce()) {
        let _session = self.session_lock.lock().await;
        if self.token().as_deref() == token {
            block().await;
        }
    }

    fn setting(&self, key: &str) -> String {
        match self.settings.string(key, "") {
            Ok(value) => value,
            Err(error) => {
                self.log.warn(&format!("{key} not read"), Some(error.as_ref()));
                String::new()
            }
        }
    }

    async fn put(&self, key: &'static str, value: String) {
        self.settings.stage_raw(key, value);
        let settings = self.settings.clone();
        let written = tokio::task::spawn_blocking(move || settings.commit(key))
            .await
            .map_err(|error| -> ym_settings::SettingsError { Box::new(error) })
            .and_then(|result| result);
        if let Err(error) = written {
            self.log.warn(&format!("R32006 setting {key} not saved"), Some(error.as_ref()));
        }
    }

    fn token(&self) -> Option<String> {
        self.stored_token().filter(|token| Some(token) != self.unreadable_token.as_ref())
    }

    fn stored_token(&self) -> Option<String> {
        Some(self.setting(TOKEN_KEY)).filter(|token| !token.is_empty())
    }

    async fn end_on_service(&self, token: &str) {
        if let Err(error) = self.api.log_out(token).await {
            self.log.warn("ymusic account: ending the session on the service failed", Some(&error));
        }
    }

    async fn sign_in(&self, session: &SignedInSession) {
        let _session = self.session_lock.lock().await;
        // The account before the token: a sign-in cut off between the two leaves no token without its account.
        self.cache(&session.account).await;
        self.put(TOKEN_KEY, session.token.clone()).await;
        self.state.send_replace(YmusicAccountState::SignedIn(session.account.clone()));
    }

    async fn remember(&self, account: &YmusicAccount) {
        self.cache(account).await;
        self.state.send_replace(YmusicAccountState::SignedIn(account.clone()));
    }

    async fn cache(&self, account: &YmusicAccount) {
        let text = |value: &Option<String>| serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned());
        // kotlinx's JsonObject.toString, key order included: the JVM app reads the same setting.
        let json = format!(
            "{{\"id\":{},\"username\":{},\"nickname\":{},\"nicknameChangeableAt\":{},\"nicknameReset\":{},\"email\":{},\"pendingEmail\":{}}}",
            account.id,
            text(&Some(account.username.clone())),
            text(&Some(account.nickname.clone())),
            account.nickname_changeable_at.map_or_else(|| "null".to_owned(), |at| at.to_string()),
            account.nickname_reset,
            text(&account.email),
            text(&account.pending_email),
        );
        self.put(ACCOUNT_KEY, json).await;
    }

    async fn forget(&self) {
        self.put(TOKEN_KEY, String::new()).await;
        self.put(ACCOUNT_KEY, String::new()).await;
        self.state.send_replace(YmusicAccountState::SignedOut);
    }

    /// This install's id (`x-install-id`), minted on first use; ymix counts a signed-out station listener by it.
    pub async fn install_id(&self) -> String {
        let _minting = self.install_id_lock.lock().await;
        let saved = self.setting(INSTALL_ID_KEY);
        if !saved.is_empty() {
            return saved;
        }
        let install_id = uuid::Uuid::new_v4().to_string();
        self.put(INSTALL_ID_KEY, install_id.clone()).await;
        install_id
    }

    /// The account the stored token is shown signed in as until `refresh` answers, so the UI needn't
    /// wait for the network.
    fn cached_account(&self) -> Option<YmusicAccount> {
        let read =
            serde_json::from_str::<Value>(&self.setting(ACCOUNT_KEY)).map_err(BoxError::from).and_then(|value| {
                match value.as_object() {
                    Some(object) => crate::api::account(object).map_err(BoxError::from),
                    None => Err(BoxError::from("not a JSON object")),
                }
            });
        match read {
            Ok(account) => Some(account),
            Err(error) => {
                self.log.capture_error("ymusic account: the cached account is unreadable, signing out", error.as_ref());
                None
            }
        }
    }
}
