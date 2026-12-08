//! The ymix donor badges (the JVM `YmixBadges.kt`, boards PB-chat and PB-account): a badge's chip
//! beside a name.

use std::ops::Range;

use gpui_kit::component::{ActiveTheme, Icon, h_flex};
use gpui_kit::*;
use ym_i18n::{Str, t};
use ym_ymix::YmixBadge;

const CHIP_HEIGHT: f32 = 18.;
const CHIP_ICON: f32 = 11.;
const LARGE_CHIP_HEIGHT: f32 = 22.;
const LARGE_CHIP_ICON: f32 = 12.;
/// Off the spacing scale: the chip's side padding, 6 small and 8 large.
const CHIP_PADDING: f32 = 6.;
const LARGE_CHIP_PADDING: f32 = 8.;

/// A badge's colours: ink on plate. The dark ones are the boards'; light keeps the hue, darker on
/// paler.
#[derive(Clone, Copy)]
pub(crate) struct BadgeColors {
    pub plate: Hsla,
    pub ink: Hsla,
}

pub(crate) fn badge_colors(badge: YmixBadge, cx: &App) -> BadgeColors {
    let (plate, ink) = if cx.theme().mode.is_dark() {
        match badge {
            YmixBadge::Silver => (0x2A2F38, 0xC9D1DC),
            YmixBadge::Gold => (0x3A2F12, 0xF5C451),
            YmixBadge::Platinum => (0x13302F, 0x8FE3DD),
            YmixBadge::Diamond => (0x132A3D, 0x7CC4FF),
            YmixBadge::Crown => (0x2E1F3D, 0xC9A2FF),
        }
    } else {
        match badge {
            YmixBadge::Silver => (0xE6EAF0, 0x4F5968),
            YmixBadge::Gold => (0xFBEFD0, 0x8A5F00),
            YmixBadge::Platinum => (0xDDF3F1, 0x136B66),
            YmixBadge::Diamond => (0xDDEDFB, 0x1C5E9E),
            YmixBadge::Crown => (0xEFE6FB, 0x7139B8),
        }
    };
    BadgeColors { plate: rgb(plate).into(), ink: rgb(ink).into() }
}

/// The badge's short name, "Gold": the chat chip (in capitals).
pub(crate) fn badge_name(badge: YmixBadge) -> &'static str {
    t(match badge {
        YmixBadge::Silver => Str::YmixTierSilver,
        YmixBadge::Gold => Str::YmixTierGold,
        YmixBadge::Platinum => Str::YmixTierPlatinum,
        YmixBadge::Diamond => Str::YmixTierDiamond,
        YmixBadge::Crown => Str::YmixTierCrown,
    })
}

/// The badge's full name, "Gold donor": the account page.
pub(crate) fn badge_donor_name(badge: YmixBadge) -> &'static str {
    t(match badge {
        YmixBadge::Silver => Str::YmixBadgeSilverDonor,
        YmixBadge::Gold => Str::YmixBadgeGoldDonor,
        YmixBadge::Platinum => Str::YmixBadgePlatinumDonor,
        YmixBadge::Diamond => Str::YmixBadgeDiamondDonor,
        YmixBadge::Crown => Str::YmixBadgeCrownDonor,
    })
}

/// The boards' badge marks (24-unit outline paths): shield, star, hexagon, gem, crown.
fn badge_path(badge: YmixBadge) -> &'static str {
    match badge {
        YmixBadge::Silver => "M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z",
        YmixBadge::Gold => "M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z",
        YmixBadge::Platinum => "M12 2l8.5 5v10L12 22l-8.5-5V7z",
        YmixBadge::Diamond => "M6 3h12l3 6-9 12L3 9zM3 9h18M9 3l3 6 3-6M12 9v12",
        YmixBadge::Crown => "M3 8l4.5 4L12 5l4.5 7L21 8l-2 11H5z",
    }
}

const BADGE_ASSET_PREFIX: &str = "badge/";
const BOLD_SUFFIX: &str = "-bold";

/// The asset a badge mark is drawn from: `badge/<wire>.svg`, or `badge/<wire>-bold.svg` for the chip.
fn badge_asset(badge: YmixBadge, bold: bool) -> SharedString {
    format!("{BADGE_ASSET_PREFIX}{}{}.svg", badge.wire(), if bold { BOLD_SUFFIX } else { "" }).into()
}

/// The SVG behind a [`badge_asset`] path: the mark as an outline, tinted by its text colour; `None` for
/// any other path.
pub(crate) fn badge_svg(path: &str) -> Option<String> {
    let name = path.strip_prefix(BADGE_ASSET_PREFIX)?.strip_suffix(".svg")?;
    let (wire, bold) = match name.strip_suffix(BOLD_SUFFIX) {
        Some(wire) => (wire, true),
        None => (name, false),
    };
    let badge = YmixBadge::ALL.into_iter().find(|badge| badge.wire() == wire)?;
    Some(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path fill="none" stroke="#000" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round" d="{}"/></svg>"##,
        if bold { 2.4 } else { 1.9 },
        badge_path(badge),
    ))
}

/// `badge`'s mark as an outline icon; `bold` for the small chip, where a thin line would vanish.
pub(crate) fn badge_icon(badge: YmixBadge, bold: bool) -> Icon {
    Icon::empty().path(badge_asset(badge, bold))
}

/// The badge beside a name: `badge`'s mark and its name on its plate. In the chat its short name in
/// capitals ("GOLD"), `large` on the account header its full name ("Gold donor"); either way read as the
/// full name.
pub(crate) fn badge_chip(id: impl Into<ElementId>, badge: YmixBadge, large: bool, cx: &App) -> Stateful<Div> {
    let colors = badge_colors(badge, cx);
    let full_name = badge_donor_name(badge);
    let shown = if large { full_name.to_owned() } else { badge_name(badge).to_uppercase() };
    h_flex()
        .id(id)
        .role(Role::Label)
        .aria_value(full_name)
        .flex_shrink_0()
        .h(px(if large { LARGE_CHIP_HEIGHT } else { CHIP_HEIGHT }))
        .rounded_full()
        .bg(colors.plate)
        .px(px(if large { LARGE_CHIP_PADDING } else { CHIP_PADDING }))
        .gap(px(if large { 4. } else { 3. }))
        .items_center()
        .child(badge_icon(badge, true).size(px(if large { LARGE_CHIP_ICON } else { CHIP_ICON })).text_color(colors.ink))
        .child(
            div()
                .whitespace_nowrap()
                .text_size(px(if large { 11. } else { 10. }))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(colors.ink)
                .child(shown),
        )
}

/// The byte range of the first `part` in `line`, for a highlight.
pub(crate) fn part_range(line: &str, part: &str) -> Option<Range<usize>> {
    line.find(part).map(|at| at..at + part.len())
}

/// `line` drawn and read as static text, its first `part` in `highlight`.
pub(crate) fn highlighted_label(
    id: impl Into<ElementId>,
    line: String,
    part: &str,
    highlight: HighlightStyle,
) -> Stateful<Div> {
    let highlights: Vec<_> = part_range(&line, part).map(|range| (range, highlight)).into_iter().collect();
    div().id(id).role(Role::Label).aria_value(line.clone()).child(StyledText::new(line).with_highlights(highlights))
}
