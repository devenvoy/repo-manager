//! Reusable Carbon/Paper theme tokens, color math, motion curves, and CSS-like layout helpers.

pub mod accent;
pub mod color;
pub mod css;
pub mod motion;
pub mod theme;
pub mod tokens;

pub use accent::AccentPreset;
pub use color::{
    INK_DARK, INK_LIGHT, contrast_ratio, contrasting_ink, format_hex_color, hsl_to_rgb_hex,
    parse_hex_color, relative_luminance, wcag_luminance,
};
pub use css::CssExt;
pub use motion::{
    EXPAND_MS, HOVER_MS, NAV_MS, PRESS_MS, SHEET_MS, SIDEBAR_MS, SPRING_MS, animate_expand_enter,
    animate_page_enter, animate_sheet_enter, animate_sidebar_panel, ease_out_cubic, ease_out_quint,
    lerp, spring_settle,
};
pub use theme::{apply_theme, icon_ring_color, is_dark_theme, modal_scrim_color};
pub use tokens::{metrics, palette};
