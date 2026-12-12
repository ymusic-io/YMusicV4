//! The service's candidate filter (room-protocol.md § Vote metadata claims), run on the claim before
//! a vote goes out, with the reasons the service answers. The service still has the last word.

use crate::models::YmixRules;

pub const MUSIC_CATEGORY: &str = "Music";

/// What the app read about a song from YouTube; a vote sends it as an unverified claim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YmixVideoMeta {
    pub title: String,
    pub channel: String,
    pub channel_id: String,
    pub duration_ms: i64,
    /// YouTube's category name, e.g. `Music`.
    pub category: String,
    pub family_safe: bool,
    pub live: bool,
    /// ISO country codes the video plays in; `None` = everywhere.
    pub countries: Option<Vec<String>>,
    /// YouTube asks a sign-in to confirm age. Checked here, not part of the claim.
    pub age_gated: bool,
    /// YouTube has no such video (removed, private, unknown); no other field holds. Checked here,
    /// not part of the claim.
    pub not_found: bool,
}

/// Why a room with `rules` refuses `meta` (`not_found`, `live`, `not_music`, `age`, `too_short`,
/// `too_long`, `region`), or `None`.
pub fn reason(meta: &YmixVideoMeta, rules: &YmixRules) -> Option<&'static str> {
    if meta.not_found {
        Some("not_found")
    } else if meta.live {
        Some("live")
    } else if meta.category != MUSIC_CATEGORY {
        Some("not_music")
    } else if meta.age_gated || !meta.family_safe {
        Some("age")
    } else if meta.duration_ms < rules.min_duration_ms {
        Some("too_short")
    } else if meta.duration_ms > rules.max_duration_ms {
        Some("too_long")
    } else if meta
        .countries
        .as_ref()
        .is_some_and(|countries| !rules.regions.iter().all(|region| countries.contains(region)))
    {
        Some("region")
    } else {
        None
    }
}
