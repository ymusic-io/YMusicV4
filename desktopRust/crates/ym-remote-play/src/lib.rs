//! Remote play (YMusicV4's `:remote-play`): a phone controls a TV's or computer's player among the devices of one
//! ymusic account. The wire contract of record is YMusicV4's `remote-play/README.md`; this crate speaks it byte for
//! byte with the JVM app.

mod api;
mod byte_pipe;
mod controller_session;
mod devices;
mod error;
mod host;
mod identity;
mod json;
mod key_exchange;
mod lan;
mod live;
mod outbox;
mod player;
mod protocol;
mod relay;
mod secure_channel;

pub use api::{
    DevicePoll, DeviceRecord, HttpRemoteDevicesApi, LanEndpoint, PairRequest, RelayTicket, RemoteDevice,
    RemoteDevicesApi, RemoteDevicesError, RemoteDevicesResult,
};
pub use byte_pipe::{BytePipe, MAX_FRAME_BYTES};
pub use devices::{
    ControllerId, LAN_TIMEOUT, REJOIN_WINDOW, RELAY_PEER_WAIT, RemoteConnection, RemoteDevices, RemoteLostReason,
    SessionEnded, SessionToken,
};
pub use error::{PipeError, PipeResult, RemoteVersionGap};
pub use host::{
    HANDSHAKE_TIMEOUT, HostMore, HostPlayer, HostProgress, HostQueueRequest, HostState, HostStatus,
    POSITION_TOLERANCE_MS, PlayerJob, PlayerThread, RemoteHost,
};
pub use identity::{
    RemoteController, RemoteDeviceIdentity, RemoteTransport, default_remote_device_name, monotonic_ms,
    remote_device_name,
};
pub use live::{
    RemoteLiveFailure, RemoteLiveHost, RemoteLivePlay, RemoteLiveState, RemoteLiveTrack, RemotePlayerError,
};
pub use player::{
    RemoteConfig, RemotePlaybackState, RemotePlaybackStatus, RemotePlayer, RemoteProgress, RemoteQueue,
    RemoteQueueMore, RemoteRefusal,
};
pub use protocol::{
    QueueOrigin, REMOTE_ENTRY_URI_PREFIX, RemoteCapability, RemoteCommand, RemoteDeviceVolume, RemoteItem,
    RemoteLocalItem, RemoteLoopMode, RemoteQualityOption, RemoteRefusalReason, RemoteTone, RemoteVideoQuality,
    RemoteYouTubeItem,
};
pub use relay::RelayStream;
pub use secure_channel::{MIN_VERSION, VERSION, version_gap};
