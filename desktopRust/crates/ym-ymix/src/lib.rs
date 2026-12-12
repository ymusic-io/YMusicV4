//! The ymix live-room client (YMusicV4's `:ymix`): every REST call, the live web socket and
//! [`YmixRoom`], the one watched room's state, clock and votes. Wire contract of record:
//! `docs/ymix/room-protocol.md` (YMusicV4's private docs).

mod api;
pub mod filter;
mod models;
mod room;
mod sorted_index_map;
mod store;

pub use api::{
    HttpYmixApi, KNOWN_REASONS, LiveSocket, REFUSAL_PREFIX, VIDEO_REASONS, YmixApi, YmixError, YmixRefusal, YmixResult,
};
pub use filter::YmixVideoMeta;
pub use models::{
    GLOBAL_ROOM, YmixBadge, YmixCandidate, YmixChatMessage, YmixLiveTicket, YmixMe, YmixMyVotes, YmixPage, YmixPlay,
    YmixProduct, YmixProductGroup, YmixProductKind, YmixPurchaseEntry, YmixPurchaseResult, YmixPurchaseState,
    YmixRoomInfo, YmixRoomList, YmixRules, YmixSongTickets, YmixTicketEntry, YmixTicketKind, YmixWatched, chart_order,
};
pub use room::{ENABLED_KEY, YmixConnection, YmixRoom, YmixRoomState, YmixViewer};
pub use sorted_index_map::SortedIndexMap;
pub use store::YmixStore;
