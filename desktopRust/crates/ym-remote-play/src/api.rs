use std::error::Error;
use std::fmt;
use std::sync::{Arc, OnceLock};

use futures::FutureExt;
use futures::future::BoxFuture;
use reqwest::Method;
use serde_json::{Map, Value};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{Connector, tungstenite};

use crate::error::{PipeError, PipeResult, RemoteVersionGap};
use crate::json::{self, JsonObject};
use crate::lan::{MAX_LAN_ADDRESSES, is_ipv4_literal};
use crate::relay::RelayStream;
use crate::secure_channel::{KEY_BYTES, MIN_VERSION, VERSION, version_gap};

type BoxError = Box<dyn Error + Send + Sync>;

/// Where a device listens on its local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanEndpoint {
    pub addresses: Vec<String>,
    pub port: u16,
}

/// Another device of the account that lets itself be controlled, as the service lists it. `online` while it
/// publishes itself (YMusic is open there); an offline one stays listed and cannot be connected to. `seen_at` is when
/// it last published itself (the service's clock), `None` when it never did. Its record's key stays inside this
/// crate.
#[derive(Clone, PartialEq, Eq)]
pub struct RemoteDevice {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub online: bool,
    /// The newest wire version it speaks, the `v` of its hello; `None` while offline.
    pub proto: Option<i32>,
    pub(crate) key: Option<Vec<u8>>,
    pub lan: Option<LanEndpoint>,
    pub seen_at: Option<i64>,
    /// The oldest wire version it still speaks; `None` when its record names none, which reads as the first.
    pub proto_min: Option<i32>,
}

impl RemoteDevice {
    /// Which of the two devices has to update before this one can be connected to; `None` when they share a
    /// version, or while it is offline.
    pub fn version_gap(&self) -> Option<RemoteVersionGap> {
        self.proto.and_then(|proto| version_gap(proto, self.proto_min.unwrap_or(1)))
    }
}

impl fmt::Debug for RemoteDevice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = if self.online { "online" } else { "offline" };
        write!(formatter, "RemoteDevice({}, {}, {}, {state})", self.id, self.kind, self.name)
    }
}

/// What a device publishes about itself; `key` is its record's shared secret, 32 random bytes.
#[derive(Clone)]
pub struct DeviceRecord {
    pub name: String,
    pub kind: String,
    pub key: Vec<u8>,
    pub lan: Option<LanEndpoint>,
}

/// A phone asking to reach this device through the relay, listed while this device is not on `pair`. `name` is the
/// asking session's own name, which an ordinary log-in has none of; `platform` is what it runs on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairRequest {
    pub pair: String,
    pub from: Option<i64>,
    pub name: Option<String>,
    pub platform: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevicePoll {
    pub want: Vec<PairRequest>,
    pub poll_ms: i64,
}

/// A relay pair made for this device and the one asked for; `relay` is the socket's path or url.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayTicket {
    pub pair: String,
    pub relay: String,
}

pub const REFUSAL_PREFIX: &str = "remote:";
pub const UNAUTHORIZED: &str = "unauthorized";
pub const NOT_FOUND: &str = "not_found";
/// 16 live records per account, 4 live pairs per asking session, 8 per device.
pub const TOO_MANY: &str = "too_many";
pub const KNOWN_REASONS: [&str; 3] = [UNAUTHORIZED, NOT_FOUND, TOO_MANY];
const UNKNOWN_REFUSAL_CODE: &str = "R34003";
const SHAPE_CODE: &str = "R34005";
const NETWORK_CODE: &str = "network";
const DEFAULT_POLL_MS: i64 = 30_000;

/// Every way a device service call fails.
#[derive(Debug)]
pub enum RemoteDevicesError {
    /// The service turned the call down: its code is `remote:<reason>` for the reasons this build words, a site code
    /// for one it doesn't know.
    Refusal { reason: String, status: u16 },
    /// The service was never reached, or the connection broke: the network category.
    Network(reqwest::Error),
    /// A gateway or proxy answered `status` (502–504) for the service, without the service's own reason: the service
    /// is away (a deploy, a restart). The network category.
    Gateway { status: u16 },
    /// An answer that is not what the contract says.
    Technical { code: &'static str, message: String, cause: Option<BoxError> },
    /// The service's base url does not parse.
    InvalidUrl(String),
}

impl RemoteDevicesError {
    fn technical(code: &'static str, message: String, cause: Option<BoxError>) -> Self {
        RemoteDevicesError::Technical { code, message, cause }
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            RemoteDevicesError::Refusal { reason, .. } => Some(reason),
            _ => None,
        }
    }

    pub fn unauthorized(&self) -> bool {
        self.reason() == Some(UNAUTHORIZED)
    }

    /// The code the user is shown: a refusal's category or site code, `network`, or the site code of an answer off
    /// the contract; `None` when the failure carries none.
    pub fn code(&self) -> Option<String> {
        match self {
            RemoteDevicesError::Refusal { reason, .. } if KNOWN_REASONS.contains(&reason.as_str()) => {
                Some(format!("{REFUSAL_PREFIX}{reason}"))
            }
            RemoteDevicesError::Refusal { .. } => Some(UNKNOWN_REFUSAL_CODE.to_owned()),
            RemoteDevicesError::Network(_) | RemoteDevicesError::Gateway { .. } => Some(NETWORK_CODE.to_owned()),
            RemoteDevicesError::Technical { code, .. } => Some((*code).to_owned()),
            RemoteDevicesError::InvalidUrl(_) => None,
        }
    }

    /// A failure of the user's environment (the network), worth a warning rather than a crash record.
    pub fn is_environmental(&self) -> bool {
        matches!(self, RemoteDevicesError::Network(_) | RemoteDevicesError::Gateway { .. })
    }
}

impl fmt::Display for RemoteDevicesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RemoteDevicesError::Refusal { reason, status } if KNOWN_REASONS.contains(&reason.as_str()) => {
                write!(formatter, "device service refused: {status} {reason}")
            }
            RemoteDevicesError::Refusal { reason, status } => {
                write!(formatter, "{UNKNOWN_REFUSAL_CODE} device service refused: {status} {reason}")
            }
            RemoteDevicesError::Network(error) => write!(formatter, "network: device service: {error}"),
            RemoteDevicesError::Gateway { status } => {
                write!(formatter, "network: device service: a gateway answered {status}")
            }
            RemoteDevicesError::Technical { code, message, .. } => write!(formatter, "{code} {message}"),
            RemoteDevicesError::InvalidUrl(url) => write!(formatter, "not a url: {url}"),
        }
    }
}

impl Error for RemoteDevicesError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            RemoteDevicesError::Network(error) => Some(error),
            RemoteDevicesError::Technical { cause: Some(cause), .. } => Some(cause.as_ref()),
            _ => None,
        }
    }
}

pub type RemoteDevicesResult<T> = Result<T, RemoteDevicesError>;

/// The device records and the relay of the ymusic account service, as YMusicV4's `remote-play/README.md` § Service
/// lists them. Every call rides the account's session token.
pub trait RemoteDevicesApi: Send + Sync {
    /// Publishes or refreshes this device's record; the answer names the phones waiting on the relay.
    fn publish(&self, token: String, record: DeviceRecord) -> BoxFuture<'_, RemoteDevicesResult<DevicePoll>>;

    fn unpublish(&self, token: String) -> BoxFuture<'_, RemoteDevicesResult<()>>;

    /// The account's other devices that let themselves be controlled, online or not: online first, then by name.
    fn devices(&self, token: String) -> BoxFuture<'_, RemoteDevicesResult<Vec<RemoteDevice>>>;

    /// Asks `device_id` to come to the relay; `None` when it is offline. Asking again answers the same live pair.
    fn connect(&self, token: String, device_id: i64) -> BoxFuture<'_, RemoteDevicesResult<Option<RelayTicket>>>;

    /// Takes back this session's [`Self::connect`] to `device_id`, so the device stops waiting on the relay.
    fn withdraw(&self, token: String, device_id: i64) -> BoxFuture<'_, RemoteDevicesResult<()>>;

    /// The relay socket of `pair`, opened when awaited.
    fn relay(&self, token: String, relay: String, pair: String) -> BoxFuture<'static, PipeResult<RelayStream>>;
}

/// [`RemoteDevicesApi`] over reqwest, against the ymix service at `base_url`; `os` as that service's other calls
/// send it.
#[derive(Clone)]
pub struct HttpRemoteDevicesApi {
    client: reqwest::Client,
    base_url: String,
    os: String,
}

impl HttpRemoteDevicesApi {
    pub fn new(client: reqwest::Client, base_url: String, os: String) -> Self {
        Self { client, base_url, os }
    }

    fn base(&self) -> RemoteDevicesResult<url::Url> {
        url::Url::parse(&self.base_url).map_err(|_| RemoteDevicesError::InvalidUrl(self.base_url.clone()))
    }

    fn url(&self, path: &str) -> RemoteDevicesResult<url::Url> {
        let mut url = self.base()?;
        url.path_segments_mut()
            .map_err(|()| RemoteDevicesError::InvalidUrl(self.base_url.clone()))?
            .pop_if_empty()
            .push("v1")
            .extend(path.split('/'));
        Ok(url)
    }

    /// One request; the success body as an object (`None` for 204).
    async fn call(
        &self,
        method: Method,
        path: &str,
        token: &str,
        body: Option<Value>,
    ) -> RemoteDevicesResult<Option<JsonObject>> {
        let url = self.url(path)?;
        let mut request = self
            .client
            .request(method, url)
            .header("x-os", &self.os)
            .header("authorization", format!("Bearer {token}"));
        if let Some(body) = body {
            request = request.header("content-type", "application/json").body(body.to_string());
        }
        let response = request.send().await.map_err(|error| RemoteDevicesError::Network(error.without_url()))?;
        answer(response).await
    }

    fn relay_url(&self, relay: &str, pair: &str) -> Result<url::Url, String> {
        let absolute = relay
            .contains("://")
            .then(|| if let Some(rest) = relay.strip_prefix("ws") { format!("http{rest}") } else { relay.to_owned() });
        let absolute = absolute.and_then(|absolute| url::Url::parse(&absolute).ok());
        let mut url = match absolute.filter(|url| matches!(url.scheme(), "http" | "https")) {
            Some(url) => url,
            None => {
                let mut url = url::Url::parse(&self.base_url).map_err(|_| format!("not a url: {}", self.base_url))?;
                url.path_segments_mut()
                    .map_err(|()| format!("not a url: {}", self.base_url))?
                    .pop_if_empty()
                    .extend(relay.trim_matches('/').split('/'));
                url
            }
        };
        url.query_pairs_mut().append_pair("pair", pair);
        let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
        url.set_scheme(scheme).map_err(|()| format!("no web socket for {url}"))?;
        Ok(url)
    }
}

impl RemoteDevicesApi for HttpRemoteDevicesApi {
    fn publish(&self, token: String, record: DeviceRecord) -> BoxFuture<'_, RemoteDevicesResult<DevicePoll>> {
        async move {
            let mut body = Map::new();
            body.insert("name".into(), Value::from(record.name));
            body.insert("kind".into(), Value::from(record.kind));
            body.insert("proto".into(), Value::from(VERSION));
            // Sent once a build no longer speaks the first version: a record without it speaks every version up to
            // proto.
            if MIN_VERSION > 1 {
                body.insert("protoMin".into(), Value::from(MIN_VERSION));
            }
            body.insert("key".into(), Value::from(json::encode_base64_url(&record.key)));
            let lan = match record.lan.filter(|lan| !lan.addresses.is_empty()) {
                Some(lan) => {
                    let addresses: Vec<Value> =
                        lan.addresses.into_iter().take(MAX_LAN_ADDRESSES).map(Value::from).collect();
                    serde_json::json!({"addrs": addresses, "port": lan.port})
                }
                None => Value::Null,
            };
            body.insert("lan".into(), lan);
            let answer = self.call(Method::PUT, "account/device", &token, Some(Value::Object(body))).await?;
            parse(answer, |body| {
                let want = json::objects(body, "want")
                    .filter_map(|want| {
                        Some(PairRequest {
                            pair: json::string(want, "pair")?,
                            from: json::long(want, "from"),
                            name: json::string(want, "name"),
                            platform: json::string(want, "platform"),
                        })
                    })
                    .collect();
                Ok(DevicePoll { want, poll_ms: json::long(body, "pollMs").unwrap_or(DEFAULT_POLL_MS) })
            })
        }
        .boxed()
    }

    fn unpublish(&self, token: String) -> BoxFuture<'_, RemoteDevicesResult<()>> {
        async move {
            self.call(Method::DELETE, "account/device", &token, None).await?;
            Ok(())
        }
        .boxed()
    }

    fn devices(&self, token: String) -> BoxFuture<'_, RemoteDevicesResult<Vec<RemoteDevice>>> {
        async move {
            let answer = self.call(Method::GET, "account/devices", &token, None).await?;
            parse(answer, |body| Ok(json::objects(body, "devices").filter_map(device_or_none).collect()))
        }
        .boxed()
    }

    fn connect(&self, token: String, device_id: i64) -> BoxFuture<'_, RemoteDevicesResult<Option<RelayTicket>>> {
        async move {
            let answer =
                match self.call(Method::POST, &format!("account/devices/{device_id}/connect"), &token, None).await {
                    Ok(answer) => answer,
                    Err(refusal) if refusal.reason() == Some(NOT_FOUND) => return Ok(None),
                    Err(error) => return Err(error),
                };
            parse(answer, |body| {
                Ok(Some(RelayTicket {
                    pair: json::string(body, "pair").ok_or("Missing string key pair")?,
                    relay: json::string(body, "relay").ok_or("Missing string key relay")?,
                }))
            })
        }
        .boxed()
    }

    fn withdraw(&self, token: String, device_id: i64) -> BoxFuture<'_, RemoteDevicesResult<()>> {
        async move {
            self.call(Method::DELETE, &format!("account/devices/{device_id}/connect"), &token, None).await?;
            Ok(())
        }
        .boxed()
    }

    // The upgrade goes to an http(s) url's ws(s) one.
    fn relay(&self, token: String, relay: String, pair: String) -> BoxFuture<'static, PipeResult<RelayStream>> {
        let url = self.relay_url(&relay, &pair);
        let os = self.os.clone();
        async move {
            let failed = |message: String| PipeError::Io(std::io::Error::other(message));
            let url = url.map_err(failed)?;
            let mut request = url.as_str().into_client_request().map_err(|error| failed(error.to_string()))?;
            let header = |value: &str| HeaderValue::from_str(value).map_err(|error| failed(error.to_string()));
            request.headers_mut().insert("x-os", header(&os)?);
            request.headers_mut().insert("authorization", header(&format!("Bearer {token}"))?);
            let connector = Connector::Rustls(tls_config().map_err(|error| failed(error.to_string()))?);
            match tokio_tungstenite::connect_async_tls_with_config(request, None, false, Some(connector)).await {
                Ok((socket, _)) => Ok(socket),
                Err(tungstenite::Error::Http(response)) => Err(PipeError::RelayClosed {
                    code: response.status().as_u16(),
                    detail: "upgrade refused".to_owned(),
                }),
                Err(error) => Err(PipeError::Io(std::io::Error::other(error))),
            }
        }
        .boxed()
    }
}

/// A listed device; one whose record this build cannot connect to (no 32-byte key, no protocol version) reads as
/// offline.
fn device_or_none(json: &JsonObject) -> Option<RemoteDevice> {
    let id = json::long(json, "id")?;
    let key = json::string(json, "key").and_then(|key| json::decode_base64(&key)).filter(|key| key.len() == KEY_BYTES);
    let proto = json::int(json, "proto");
    let lan = json::object(json, "lan").and_then(|lan| {
        let addresses: Vec<String> = json::array(lan, "addrs")
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|address| is_ipv4_literal(address))
            .map(str::to_owned)
            .collect();
        let port = json::int(lan, "port").filter(|port| (1..=65535).contains(port))?;
        if addresses.is_empty() {
            return None;
        }
        Some(LanEndpoint { addresses: addresses.into_iter().take(MAX_LAN_ADDRESSES).collect(), port: port as u16 })
    });
    let online = json::boolean(json, "online").unwrap_or(true) && key.is_some() && proto.is_some();
    Some(RemoteDevice {
        id,
        name: json::string(json, "name").unwrap_or_default(),
        kind: json::string(json, "kind").unwrap_or_default(),
        online,
        proto: proto.filter(|_| online),
        key: key.filter(|_| online),
        lan: lan.filter(|_| online),
        seen_at: json::long(json, "seenAt"),
        proto_min: json::int(json, "protoMin").filter(|_| online),
    })
}

/// The trust reqwest's `rustls` feature uses: aws-lc-rs and the OS's verifier.
fn tls_config() -> Result<Arc<rustls::ClientConfig>, rustls::Error> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    if let Some(config) = CONFIG.get() {
        return Ok(config.clone());
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = rustls_platform_verifier::Verifier::new(provider.clone())?;
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    Ok(CONFIG.get_or_init(|| Arc::new(config)).clone())
}

async fn read_object(response: reqwest::Response) -> Result<JsonObject, BoxError> {
    let bytes = response.bytes().await?;
    Ok(serde_json::from_slice(&bytes)?)
}

async fn answer(response: reqwest::Response) -> RemoteDevicesResult<Option<JsonObject>> {
    let status = response.status();
    if status.is_success() {
        if status.as_u16() == 204 {
            return Ok(None);
        }
        return read_object(response).await.map(Some).map_err(|cause| {
            RemoteDevicesError::technical(
                "R34004",
                format!("device service: {} body is not JSON", status.as_u16()),
                Some(cause),
            )
        });
    }
    let gateway = matches!(status.as_u16(), 502..=504);
    let failure = match read_object(response).await {
        Ok(failure) => failure,
        Err(_) if gateway => return Err(RemoteDevicesError::Gateway { status: status.as_u16() }),
        Err(cause) => {
            return Err(RemoteDevicesError::technical(
                "R34001",
                format!("device service answered {} without a JSON reason", status.as_u16()),
                Some(cause),
            ));
        }
    };
    match json::string(&failure, "error") {
        Some(reason) => Err(RemoteDevicesError::Refusal { reason, status: status.as_u16() }),
        None if gateway => Err(RemoteDevicesError::Gateway { status: status.as_u16() }),
        None => Err(RemoteDevicesError::technical(
            "R34002",
            format!("device service answered {} without a reason", status.as_u16()),
            None,
        )),
    }
}

/// A success body that lacks what the contract promises is a service bug, worth its own code.
fn parse<T>(
    body: Option<JsonObject>,
    read: impl FnOnce(&JsonObject) -> Result<T, &'static str>,
) -> RemoteDevicesResult<T> {
    body.ok_or("empty body").and_then(|body| read(&body)).map_err(|shape| {
        RemoteDevicesError::technical(
            SHAPE_CODE,
            "device service: unexpected answer shape".to_owned(),
            Some(shape.into()),
        )
    })
}
