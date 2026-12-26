//! Locked Carbon Dark / Soft Warm Stone Light palette constants and layout metrics.

/// Locked RGB palette constants for Carbon Dark and Soft Warm Stone Light.
pub mod palette {
    // Carbon Dark — neutral obsidian zinc (no navy/blue SaaS defaults).
    pub const DARK_BG: u32 = 0x111113;
    pub const DARK_SURFACE: u32 = 0x19191C;
    pub const DARK_MUTED: u32 = 0x222226;
    pub const DARK_FG: u32 = 0xECECEE;
    pub const DARK_MUTED_FG: u32 = 0x8A8A94;
    pub const DARK_SUCCESS: u32 = 0x4ADE80;
    pub const DARK_WARNING: u32 = 0xF59E0B;
    pub const DARK_DANGER: u32 = 0xF87171;

    // Soft Warm Stone / Alabaster Paper — low-glare, zero pure `#FFFFFF`.
    pub const LIGHT_BG: u32 = 0xE6E3DC;
    pub const LIGHT_SURFACE: u32 = 0xEFECE6;
    pub const LIGHT_MUTED: u32 = 0xDAD6CE;
    pub const LIGHT_FG: u32 = 0x232220;
    pub const LIGHT_MUTED_FG: u32 = 0x5E5A54;
    pub const LIGHT_SUCCESS: u32 = 0x186234;
    pub const LIGHT_WARNING: u32 = 0x824B08;
    pub const LIGHT_DANGER: u32 = 0xA82D2A;
}

/// Core layout metrics preventing stretched ultrawide desktop layouts.
pub mod metrics {
    pub const SIDEBAR_W: f32 = 222.;
    pub const TOOLBAR_H: f32 = 42.;
    pub const REPO_RAIL_W: f32 = 284.;

    pub const MAX_HUB_W: f32 = 980.;
    pub const MAX_SUMMARY_W: f32 = 920.;
    pub const MAX_SOURCES_W: f32 = 820.;
    pub const MAX_RELEASES_W: f32 = 940.;
    pub const MAX_STORE_W: f32 = 960.;
    pub const MAX_SETTINGS_W: f32 = 660.;
    pub const MAX_DETAIL_READING_W: f32 = 760.;

    pub const CARD_HUB_W: f32 = 296.;
    pub const RADIUS_CHIP: f32 = 5.;
    pub const RADIUS_CONTROL: f32 = 6.;
    pub const RADIUS_CARD: f32 = 9.;
    pub const RADIUS_MODAL: f32 = 12.;
}
