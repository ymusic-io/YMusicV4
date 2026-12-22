//! The ymix client (YMusicV4's `:ymix`), stations and live rooms: every REST call, the live web socket
//! and [`YmixRoom`], the one watched station's or room's state, clock and votes. Wire contracts of
//! record: `docs/ymix/station-protocol.md` and `room-protocol.md` (YMusicV4's private docs).

mod api;
pub mod filter;
mod models;
mod room;
mod sorted_index_map;
mod station_models;
mod stations;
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
pub use room::{ENABLED_KEY, STATIONS_KEY, YmixConnection, YmixRoom, YmixRoomState, YmixViewer};
pub use sorted_index_map::SortedIndexMap;
pub use station_models::YmixStationSongs;
pub use station_models::{
    YmixMyStation, YmixMyStations, YmixPlaylist, YmixStation, YmixStationCountries, YmixStationCountry,
    YmixStationCreator, YmixStationDetail, YmixStationEdit, YmixStationLike, YmixStationLive, YmixStationOffReason,
    YmixStationPlaylist, YmixStationSearch, YmixStationSort, YmixStationVideo, YmixStationVideoState,
    YmixStationVideos, YmixTrack, YmixVideoClaim,
};
pub use stations::YmixStations;
pub use store::YmixStore;
