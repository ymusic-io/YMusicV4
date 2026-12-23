use std::io;

/// Which of two devices has to update before they can speak: they share no wire version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemoteVersionGap {
    /// The other device's newest version is older than the oldest this build still speaks.
    PeerTooOld,
    /// This build's newest version is older than the oldest the other device still speaks.
    ThisTooOld,
}

/// How a pipe, a handshake or a session ended badly (the JVM app's `IOException` family of remote play).
#[derive(Debug, thiserror::Error)]
pub enum PipeError {
    /// The pipe broke, or was closed under the call.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The peer broke the frame layer: no hello, the wrong role, a bad public key, a frame that does not open. The
    /// pipe is closed.
    #[error("{0}")]
    Protocol(String),
    /// The two hellos name no wire version both ends speak. Both ends see it, and both close the pipe.
    #[error("{detail}")]
    Version { gap: RemoteVersionGap, detail: String },
    /// The relay closed this socket with a reason: `code` is its close code (4401 the session ended, 4404 no such
    /// pair, 4408 the pair went a minute without both sides, 4409 a newer socket of this session took the pair, 4429
    /// too many frames or bytes, 1009 a frame over the limit, 1001 the service restarted) or the HTTP status that
    /// refused the upgrade.
    #[error("relay closed: {code} {detail}")]
    RelayClosed { code: u16, detail: String },
    /// The host turned this device away: another one, `controller` by its own name, controls it, or the host plays
    /// on another device itself, `playing_on` (the JVM `RemoteDeviceTakenException`).
    #[error("{}", if playing_on.is_some() { "the host plays on another device" } else { "another device controls the host" })]
    Taken { controller: Option<String>, playing_on: Option<String> },
}

impl PipeError {
    pub(crate) fn protocol(message: impl Into<String>) -> Self {
        PipeError::Protocol(message.into())
    }

    pub(crate) fn closed(message: &str) -> Self {
        PipeError::Io(io::Error::new(io::ErrorKind::UnexpectedEof, message.to_owned()))
    }

    /// A protocol failure (the JVM `RemotePlayProtocolException`), version gaps included.
    pub fn is_protocol(&self) -> bool {
        matches!(self, PipeError::Protocol(_) | PipeError::Version { .. })
    }

    pub fn version_gap(&self) -> Option<RemoteVersionGap> {
        match self {
            PipeError::Version { gap, .. } => Some(*gap),
            _ => None,
        }
    }

    fn relay_code(&self) -> Option<u16> {
        match self {
            PipeError::RelayClosed { code, .. } => Some(*code),
            _ => None,
        }
    }

    pub fn relay_closed(&self) -> bool {
        self.relay_code().is_some()
    }

    pub fn unauthorized(&self) -> bool {
        matches!(self.relay_code(), Some(4401 | 401))
    }

    /// The pair no longer exists: coming back needs a new one.
    pub fn pair_gone(&self) -> bool {
        matches!(self.relay_code(), Some(4404 | 4408 | 1001 | 404))
    }

    pub fn rate_limited(&self) -> bool {
        self.relay_code() == Some(4429)
    }

    /// The service restarted: it holds no record and no pair any more.
    pub fn restarted(&self) -> bool {
        self.relay_code() == Some(1001)
    }
}

pub type PipeResult<T> = Result<T, PipeError>;
