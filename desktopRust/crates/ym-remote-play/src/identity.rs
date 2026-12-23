use std::sync::OnceLock;
use std::time::Instant;

/// What this device is to the others of its account: `name` as they list it ([`remote_device_name`] makes one the
/// service accepts), `kind` one of the `KIND_` values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDeviceIdentity {
    pub name: String,
    pub kind: String,
}

impl RemoteDeviceIdentity {
    pub const KIND_TV: &str = "tv";
    pub const KIND_DESKTOP: &str = "desktop";
    pub const MAX_NAME_CODE_POINTS: usize = 40;
}

/// `raw` as a device name the service accepts: one line without control characters, trimmed, at most
/// [`RemoteDeviceIdentity::MAX_NAME_CODE_POINTS`] code points; `fallback` when nothing is left.
pub fn remote_device_name(raw: &str, fallback: &str) -> String {
    let mut name = String::new();
    let mut code_points = 0;
    let mut space_pending = false;
    for char in raw.chars() {
        if code_points >= RemoteDeviceIdentity::MAX_NAME_CODE_POINTS {
            break;
        }
        // U+FEFF: the service trims it as white space.
        if char.is_whitespace() || char.is_control() || char == '\u{FEFF}' {
            space_pending = !name.is_empty();
            continue;
        }
        if space_pending && code_points + 1 < RemoteDeviceIdentity::MAX_NAME_CODE_POINTS {
            name.push(' ');
            code_points += 1;
        }
        space_pending = false;
        name.push(char);
        code_points += 1;
    }
    if name.is_empty() { fallback.to_owned() } else { name }
}

/// How this device reached a controller, or a controller this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemoteTransport {
    Lan,
    Relay,
}

impl RemoteTransport {
    pub fn name(self) -> &'static str {
        match self {
            RemoteTransport::Lan => "lan",
            RemoteTransport::Relay => "relay",
        }
    }
}

/// A device controlling a [`crate::RemoteHost`]; `name` is what it calls itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteController {
    pub name: Option<String>,
    pub transport: RemoteTransport,
}

/// Milliseconds on this process's monotonic clock: the clock a host stamps play-head facts with.
pub fn monotonic_ms() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64
}

/// What this device calls itself to the others of its account until the user names it (the JVM app's
/// `defaultRemoteDeviceName`): `COMPUTERNAME`, else the host name as it resolves, before its first dot. Blocking:
/// a host name is looked up.
pub fn default_remote_device_name() -> String {
    let host = std::env::var("COMPUTERNAME").ok().or_else(resolved_host_name);
    host.map(|host| host.split('.').next().unwrap_or_default().to_owned())
        .filter(|host| !host.trim().is_empty() && host != "localhost")
        .unwrap_or_else(|| "Desktop".to_owned())
}

fn resolved_host_name() -> Option<String> {
    use std::net::ToSocketAddrs;
    let host = host_name()?;
    // A machine whose own name does not resolve still has a usable default.
    (host.as_str(), 0).to_socket_addrs().ok()?.next()?;
    Some(host)
}

#[cfg(unix)]
fn host_name() -> Option<String> {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is writable for its whole length, which is what gethostname is told.
    let result = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    if result != 0 {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0).unwrap_or(buffer.len());
    Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
}

#[cfg(windows)]
fn host_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}
