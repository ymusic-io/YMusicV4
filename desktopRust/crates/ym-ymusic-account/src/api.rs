use std::error::Error;
use std::fmt;
use std::future::Future;

use base64::Engine;
use reqwest::Method;
use serde_json::{Map, Value, json};

use crate::password_hash::password_hash;

pub(crate) type BoxError = Box<dyn Error + Send + Sync>;
type JsonObject = Map<String, Value>;

/// A ymusic account as the service describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmusicAccount {
    pub id: i64,
    /// Private: only for signing in, shown to its owner alone.
    pub username: String,
    /// What everyone sees in ymix.
    pub nickname: String,
    /// When the nickname may change again (epoch ms); `None` when it may change now.
    pub nickname_changeable_at: Option<i64>,
    /// A moderator reset the nickname: the account is asked for a new one, with no wait.
    pub nickname_reset: bool,
    /// Verified: the address a forgotten password can be reset through.
    pub email: Option<String>,
    /// An address waiting for its 6-digit code.
    pub pending_email: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SignedInSession {
    pub token: String,
    pub account: YmusicAccount,
}

/// How the service knows an install: its id (`x-install-id`) and its platform (`x-os`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmusicDevice {
    pub install_id: String,
    pub platform: String,
}

/// What sign-up made; `email_error` is a reason the code mail for the given address did not go out.
#[derive(Debug, Clone)]
pub struct SignUpResult {
    pub session: SignedInSession,
    pub email_error: Option<String>,
}

/// One slider puzzle. The piece slides along `piece_y`; the answer is the x of its box's left edge,
/// in the `width` × `height` logical space (the images are drawn at 2x).
#[derive(Debug, Clone)]
pub struct CaptchaChallenge {
    pub id: String,
    pub width: i32,
    pub height: i32,
    pub piece_size: i32,
    pub piece_y: i32,
    // Whole images in memory: the service sends them inline and the image decoder takes a buffer.
    pub image: Vec<u8>,
    pub piece: Vec<u8>,
}

#[derive(Debug, Clone)]
pub enum CaptchaAnswer {
    /// Passed: repeat the guarded call with this. A sign-up token covers 3 sign-up calls.
    Token(String),
    Wrong,
    Expired,
}

/// A drag sample: milliseconds since the drag began, and the piece's x then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackPoint {
    pub time_ms: i64,
    pub x: f32,
}

pub const REFUSAL_PREFIX: &str = "account:";

pub const KNOWN_REASONS: [&str; 18] = [
    "invalid_username",
    "reserved_username",
    "invalid_email",
    "username_taken",
    "nickname_length",
    "nickname_characters",
    "nickname_taken",
    "nickname_not_allowed",
    "nickname_too_soon",
    "bad_credentials",
    "too_many",
    "too_soon",
    "code_wrong",
    "code_expired",
    "email_taken",
    "mail_unavailable",
    "mail_failed",
    "unauthorized",
];

/// The service turned the call down for a reason the user can act on. `next_at` is when a
/// `nickname_too_soon` nickname may change (epoch ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmusicAccountRefusal {
    pub reason: String,
    pub status: u16,
    pub next_at: Option<i64>,
}

impl YmusicAccountRefusal {
    /// The reason as a well-known category (`account:username_taken`, …) for the UI to word; a reason
    /// this build doesn't know is a site code instead.
    pub fn code(&self) -> String {
        if self.known() { format!("{REFUSAL_PREFIX}{}", self.reason) } else { UNKNOWN_REFUSAL_CODE.to_owned() }
    }

    fn known(&self) -> bool {
        KNOWN_REASONS.contains(&self.reason.as_str())
    }
}

const UNKNOWN_REFUSAL_CODE: &str = "R32003";

/// Every way a ymusic account call fails.
#[derive(Debug)]
pub enum YmusicAccountError {
    /// The guarded call needs a slider solved for this ticket (`captcha`) before it is repeated.
    CaptchaRequired(String),
    Refusal(YmusicAccountRefusal),
    /// The service was never reached, or the connection broke: the network category.
    Network(reqwest::Error),
    /// An answer that is not what the contract says.
    Technical {
        code: &'static str,
        message: String,
        cause: Option<BoxError>,
    },
    /// The service's base url does not parse.
    InvalidUrl(String),
}

impl YmusicAccountError {
    fn technical(code: &'static str, message: String, cause: Option<BoxError>) -> Self {
        YmusicAccountError::Technical { code, message, cause }
    }

    /// The code the user is shown: a refusal's category or site code, `network`, or the site code of
    /// an answer off the contract; `None` when the failure carries none.
    pub fn code(&self) -> Option<String> {
        match self {
            YmusicAccountError::CaptchaRequired(_) | YmusicAccountError::InvalidUrl(_) => None,
            YmusicAccountError::Refusal(refusal) => Some(refusal.code()),
            YmusicAccountError::Network(_) => Some("network".to_owned()),
            YmusicAccountError::Technical { code, .. } => Some((*code).to_owned()),
        }
    }

    pub fn is_network(&self) -> bool {
        matches!(self, YmusicAccountError::Network(_))
    }

    pub fn refusal(&self) -> Option<&YmusicAccountRefusal> {
        match self {
            YmusicAccountError::Refusal(refusal) => Some(refusal),
            _ => None,
        }
    }
}

impl fmt::Display for YmusicAccountError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            YmusicAccountError::CaptchaRequired(_) => write!(formatter, "captcha required"),
            YmusicAccountError::Refusal(refusal) if refusal.known() => {
                write!(formatter, "ymusic account service refused: {} {}", refusal.status, refusal.reason)
            }
            YmusicAccountError::Refusal(refusal) => write!(
                formatter,
                "{UNKNOWN_REFUSAL_CODE} ymusic account service refused: {} {}",
                refusal.status, refusal.reason
            ),
            YmusicAccountError::Network(error) => write!(formatter, "network: ymusic account service: {error}"),
            YmusicAccountError::Technical { code, message, .. } => write!(formatter, "{code} {message}"),
            YmusicAccountError::InvalidUrl(url) => write!(formatter, "not a url: {url}"),
        }
    }
}

impl Error for YmusicAccountError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            YmusicAccountError::Network(error) => Some(error),
            YmusicAccountError::Technical { cause: Some(cause), .. } => Some(cause.as_ref()),
            _ => None,
        }
    }
}

pub type YmusicAccountResult<T> = Result<T, YmusicAccountError>;

/// The ymusic account service as the app sees it. Failure is returned: `CaptchaRequired` for a 428,
/// `Refusal` for a refusal with a reason, `Network` when the service was never reached, and
/// `Technical` (R32xxx) for any answer that is not what the contract says.
pub trait YmusicAccountApi: Send + Sync {
    /// The platform name every call is made under (`x-os`).
    fn platform(&self) -> &str;

    fn sign_up(
        &self,
        nickname: &str,
        username: &str,
        password: &str,
        email: Option<&str>,
        captcha_token: Option<&str>,
        install_id: &str,
    ) -> impl Future<Output = YmusicAccountResult<SignUpResult>> + Send;

    fn log_in(
        &self,
        login: &str,
        password: &str,
        captcha_token: Option<&str>,
        install_id: &str,
    ) -> impl Future<Output = YmusicAccountResult<SignedInSession>> + Send;

    fn log_out(&self, token: &str) -> impl Future<Output = YmusicAccountResult<()>> + Send;

    fn me(&self, token: &str) -> impl Future<Output = YmusicAccountResult<YmusicAccount>> + Send;

    /// Opens a session of `token`'s account for another install (`POST /v1/account/sessions/device`) and
    /// answers its token, which that install signs in with. Refused `too_many` when asked too often.
    fn create_device_session(
        &self,
        token: &str,
        install_id: &str,
        platform: &str,
        device_name: &str,
    ) -> impl Future<Output = YmusicAccountResult<String>> + Send;

    /// Sets the nickname (`PUT /v1/account/nickname`); refused `nickname_*` like sign-up,
    /// `nickname_too_soon` with its `next_at`.
    fn set_nickname(
        &self,
        token: &str,
        nickname: &str,
    ) -> impl Future<Output = YmusicAccountResult<YmusicAccount>> + Send;

    /// Ends every other session of the account.
    fn change_password(
        &self,
        token: &str,
        password: &str,
        new_password: &str,
    ) -> impl Future<Output = YmusicAccountResult<()>> + Send;

    /// Mails a 6-digit code to `email`; `verify_email` with it binds the address.
    fn bind_email(&self, token: &str, email: &str) -> impl Future<Output = YmusicAccountResult<()>> + Send;

    fn verify_email(&self, token: &str, code: &str) -> impl Future<Output = YmusicAccountResult<YmusicAccount>> + Send;

    /// Mails a reset code to the account's verified address, if it has one. Answers the same either way.
    fn recover(&self, login: &str) -> impl Future<Output = YmusicAccountResult<()>> + Send;

    /// Sets the new password with the mailed code, ending every session, and signs this install in.
    fn recover_confirm(
        &self,
        login: &str,
        code: &str,
        new_password: &str,
        install_id: &str,
    ) -> impl Future<Output = YmusicAccountResult<SignedInSession>> + Send;

    fn delete_account(&self, token: &str, password: &str) -> impl Future<Output = YmusicAccountResult<()>> + Send;

    /// A puzzle for a 428's `ticket`; `None` once the ticket is spent or gone, when only repeating the
    /// guarded call gets a new one.
    fn captcha(&self, ticket: &str) -> impl Future<Output = YmusicAccountResult<Option<CaptchaChallenge>>> + Send;

    fn solve_captcha(
        &self,
        id: &str,
        x: f32,
        track: &[TrackPoint],
    ) -> impl Future<Output = YmusicAccountResult<CaptchaAnswer>> + Send;
}

/// [`YmusicAccountApi`] over reqwest, against the ymix service at `base_url` (remote config's
/// `ymixUrl`). Holds everything request-shaped: paths, the `x-os` / `x-install-id` / bearer
/// headers, hashing each password before it is sent ([`password_hash`]), and turning an answer into a typed value or an error.
pub struct HttpYmusicAccountApi {
    client: reqwest::Client,
    base_url: String,
    /// Coarse platform name, as the config call sends it: windows, macos, linux.
    os: String,
}

/// One request's parts beyond its method and path.
#[derive(Default)]
struct CallOptions<'a> {
    token: Option<&'a str>,
    install_id: Option<&'a str>,
    query: &'a [(&'a str, &'a str)],
    body: Option<Value>,
}

impl HttpYmusicAccountApi {
    pub fn new(client: reqwest::Client, base_url: String, os: String) -> Self {
        Self { client, base_url, os }
    }

    /// One request; the success body as an object (`None` for 204).
    async fn call(
        &self,
        method: Method,
        path: &str,
        options: CallOptions<'_>,
    ) -> YmusicAccountResult<Option<JsonObject>> {
        let mut url =
            url::Url::parse(&self.base_url).map_err(|_| YmusicAccountError::InvalidUrl(self.base_url.clone()))?;
        url.path_segments_mut()
            .map_err(|()| YmusicAccountError::InvalidUrl(self.base_url.clone()))?
            .pop_if_empty()
            .push("v1")
            .extend(path.split('/'));
        if !options.query.is_empty() {
            url.query_pairs_mut().extend_pairs(options.query);
        }
        let mut request = self.client.request(method, url).header("x-os", &self.os);
        if let Some(install_id) = options.install_id {
            request = request.header("x-install-id", install_id);
        }
        if let Some(token) = options.token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        if let Some(body) = options.body {
            request = request.header("content-type", "application/json").body(body.to_string());
        }
        let response = request.send().await.map_err(|error| YmusicAccountError::Network(error.without_url()))?;
        answer(response).await
    }

    async fn session_call(&self, path: &str, install_id: &str, body: Value) -> YmusicAccountResult<SignedInSession> {
        let options = CallOptions { install_id: Some(install_id), body: Some(body), ..CallOptions::default() };
        parse(self.call(Method::POST, path, options).await?, session)
    }
}

impl YmusicAccountApi for HttpYmusicAccountApi {
    fn platform(&self) -> &str {
        &self.os
    }

    async fn sign_up(
        &self,
        nickname: &str,
        username: &str,
        password: &str,
        email: Option<&str>,
        captcha_token: Option<&str>,
        install_id: &str,
    ) -> YmusicAccountResult<SignUpResult> {
        let mut body = json!({ "nickname": nickname, "username": username, "passwordHash": hashed(password).await });
        if let Some(email) = email {
            body["email"] = json!(email);
        }
        if let Some(captcha_token) = captcha_token {
            body["captchaToken"] = json!(captcha_token);
        }
        let options = CallOptions { install_id: Some(install_id), body: Some(body), ..CallOptions::default() };
        parse(self.call(Method::POST, "account/signup", options).await?, |object| {
            Ok(SignUpResult { session: session(object)?, email_error: string_or_none(object, "emailError") })
        })
    }

    async fn log_in(
        &self,
        login: &str,
        password: &str,
        captcha_token: Option<&str>,
        install_id: &str,
    ) -> YmusicAccountResult<SignedInSession> {
        let mut body = json!({ "login": login, "passwordHash": hashed(password).await });
        if let Some(captcha_token) = captcha_token {
            body["captchaToken"] = json!(captcha_token);
        }
        self.session_call("account/login", install_id, body).await
    }

    async fn log_out(&self, token: &str) -> YmusicAccountResult<()> {
        self.call(Method::POST, "account/logout", CallOptions { token: Some(token), ..CallOptions::default() }).await?;
        Ok(())
    }

    async fn me(&self, token: &str) -> YmusicAccountResult<YmusicAccount> {
        let options = CallOptions { token: Some(token), ..CallOptions::default() };
        parse(self.call(Method::GET, "account/me", options).await?, account)
    }

    async fn create_device_session(
        &self,
        token: &str,
        install_id: &str,
        platform: &str,
        device_name: &str,
    ) -> YmusicAccountResult<String> {
        let body = json!({ "installId": install_id, "platform": platform, "name": device_name });
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        parse(self.call(Method::POST, "account/sessions/device", options).await?, |object| string(object, "token"))
    }

    async fn set_nickname(&self, token: &str, nickname: &str) -> YmusicAccountResult<YmusicAccount> {
        let options =
            CallOptions { token: Some(token), body: Some(json!({ "nickname": nickname })), ..CallOptions::default() };
        parse(self.call(Method::PUT, "account/nickname", options).await?, |object| {
            object_or_none(object, "account").map_or_else(|| account(object), account)
        })
    }

    async fn change_password(&self, token: &str, password: &str, new_password: &str) -> YmusicAccountResult<()> {
        let body = json!({ "passwordHash": hashed(password).await, "newPasswordHash": hashed(new_password).await });
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        self.call(Method::POST, "account/password", options).await?;
        Ok(())
    }

    async fn bind_email(&self, token: &str, email: &str) -> YmusicAccountResult<()> {
        let options =
            CallOptions { token: Some(token), body: Some(json!({ "email": email })), ..CallOptions::default() };
        self.call(Method::POST, "account/email", options).await?;
        Ok(())
    }

    async fn verify_email(&self, token: &str, code: &str) -> YmusicAccountResult<YmusicAccount> {
        let options = CallOptions { token: Some(token), body: Some(json!({ "code": code })), ..CallOptions::default() };
        parse(self.call(Method::POST, "account/email/verify", options).await?, account)
    }

    async fn recover(&self, login: &str) -> YmusicAccountResult<()> {
        let options = CallOptions { body: Some(json!({ "login": login })), ..CallOptions::default() };
        self.call(Method::POST, "account/recover", options).await?;
        Ok(())
    }

    async fn recover_confirm(
        &self,
        login: &str,
        code: &str,
        new_password: &str,
        install_id: &str,
    ) -> YmusicAccountResult<SignedInSession> {
        let body = json!({ "login": login, "code": code, "newPasswordHash": hashed(new_password).await });
        self.session_call("account/recover/confirm", install_id, body).await
    }

    async fn delete_account(&self, token: &str, password: &str) -> YmusicAccountResult<()> {
        let body = json!({ "passwordHash": hashed(password).await });
        let options = CallOptions { token: Some(token), body: Some(body), ..CallOptions::default() };
        self.call(Method::DELETE, "account", options).await?;
        Ok(())
    }

    async fn captcha(&self, ticket: &str) -> YmusicAccountResult<Option<CaptchaChallenge>> {
        let query = [("token", ticket)];
        let options = CallOptions { query: &query, ..CallOptions::default() };
        match self.call(Method::GET, "captcha", options).await {
            Ok(answer) => parse(answer, challenge).map(Some),
            Err(YmusicAccountError::Refusal(refusal)) if SPENT_TICKET_STATUSES.contains(&refusal.status) => Ok(None),
            Err(error) => Err(error),
        }
    }

    async fn solve_captcha(&self, id: &str, x: f32, track: &[TrackPoint]) -> YmusicAccountResult<CaptchaAnswer> {
        let track: Vec<Value> = track.iter().map(|point| json!([point.time_ms, f64::from(point.x)])).collect();
        let body = json!({ "x": f64::from(x), "track": track });
        let options = CallOptions { body: Some(body), ..CallOptions::default() };
        let answer = match self.call(Method::POST, &format!("captcha/{id}"), options).await {
            Ok(answer) => answer,
            Err(YmusicAccountError::Refusal(refusal)) => {
                return match refusal.reason.as_str() {
                    "captcha_wrong" => Ok(CaptchaAnswer::Wrong),
                    "captcha_expired" => Ok(CaptchaAnswer::Expired),
                    _ => Err(YmusicAccountError::Refusal(refusal)),
                };
            }
            Err(error) => return Err(error),
        };
        parse(answer, |object| Ok(CaptchaAnswer::Token(string(object, "token")?)))
    }
}

async fn hashed(password: &str) -> String {
    let password = password.to_owned();
    tokio::task::spawn_blocking(move || password_hash(&password)).await.expect("hashing a password does not panic")
}

async fn read_object(response: reqwest::Response) -> Result<JsonObject, BoxError> {
    let bytes = response.bytes().await?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// A ticket the service no longer renders: expired, unknown, or out of renders.
const SPENT_TICKET_STATUSES: [u16; 3] = [404, 410, 429];

async fn answer(response: reqwest::Response) -> YmusicAccountResult<Option<JsonObject>> {
    let status = response.status();
    if status.is_success() {
        if status.as_u16() == 204 {
            return Ok(None);
        }
        return read_object(response).await.map(Some).map_err(|cause| {
            YmusicAccountError::technical(
                "R32004",
                format!("ymusic account service: {} body is not JSON", status.as_u16()),
                Some(cause),
            )
        });
    }
    let failure = read_object(response).await.map_err(|cause| {
        YmusicAccountError::technical(
            "R32001",
            format!("ymusic account service answered {} without a JSON reason", status.as_u16()),
            Some(cause),
        )
    })?;
    let reason = string_or_none(&failure, "error");
    if let (428, Some("captcha"), Some(ticket)) =
        (status.as_u16(), reason.as_deref(), string_or_none(&failure, "captcha"))
    {
        return Err(YmusicAccountError::CaptchaRequired(ticket));
    }
    match reason {
        Some(reason) => Err(YmusicAccountError::Refusal(YmusicAccountRefusal {
            reason,
            status: status.as_u16(),
            next_at: long(&failure, "nextAt").ok(),
        })),
        None => Err(YmusicAccountError::technical(
            "R32002",
            format!("ymusic account service answered {} without a reason", status.as_u16()),
            None,
        )),
    }
}

/// A success body that lacks what the contract promises is a service bug, worth its own code.
fn parse<T>(body: Option<JsonObject>, read: impl FnOnce(&JsonObject) -> Result<T, String>) -> YmusicAccountResult<T> {
    body.ok_or_else(|| "empty body".to_owned()).and_then(|body| read(&body)).map_err(|shape| {
        YmusicAccountError::technical(
            "R32005",
            "ymusic account service: unexpected answer shape".to_owned(),
            Some(shape.into()),
        )
    })
}

fn session(object: &JsonObject) -> Result<SignedInSession, String> {
    let account = object_or_none(object, "account").ok_or_else(|| "no account".to_owned())?;
    Ok(SignedInSession { token: string(object, "token")?, account: self::account(account)? })
}

/// The account object the service sends, and the shape the app caches it in.
pub fn account(object: &JsonObject) -> Result<YmusicAccount, String> {
    Ok(YmusicAccount {
        id: long(object, "id")?,
        username: string(object, "username")?,
        nickname: string(object, "nickname")?,
        nickname_changeable_at: long(object, "nicknameChangeableAt").ok(),
        nickname_reset: object.get("nicknameReset").and_then(Value::as_bool).unwrap_or(false),
        email: string_or_none(object, "email"),
        pending_email: string_or_none(object, "pendingEmail"),
    })
}

fn challenge(object: &JsonObject) -> Result<CaptchaChallenge, String> {
    let decode = |key: &str| {
        base64::engine::general_purpose::STANDARD
            .decode(string(object, key)?)
            .map_err(|error| format!("{key}: {error}"))
    };
    Ok(CaptchaChallenge {
        id: string(object, "id")?,
        width: int(object, "width")?,
        height: int(object, "height")?,
        piece_size: int(object, "pieceSize")?,
        piece_y: int(object, "pieceY")?,
        image: decode("image")?,
        piece: decode("piece")?,
    })
}

// Numbers read a JSON number or a numeric string; strings must be JSON strings; a wrong-typed value
// reads as absent (projectcommon.json).

fn string_or_none(object: &JsonObject, key: &str) -> Option<String> {
    object.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn string(object: &JsonObject, key: &str) -> Result<String, String> {
    string_or_none(object, key).ok_or_else(|| format!("Missing string key {key}"))
}

fn long(object: &JsonObject, key: &str) -> Result<i64, String> {
    match object.get(key) {
        Some(Value::Number(number)) => number.as_i64(),
        Some(Value::String(text)) => text.parse().ok(),
        _ => None,
    }
    .ok_or_else(|| format!("Missing long key {key}"))
}

fn int(object: &JsonObject, key: &str) -> Result<i32, String> {
    long(object, key).ok().and_then(|value| i32::try_from(value).ok()).ok_or_else(|| format!("Missing int key {key}"))
}

fn object_or_none<'a>(object: &'a JsonObject, key: &str) -> Option<&'a JsonObject> {
    object.get(key).and_then(Value::as_object)
}
