//! GPUI theme adapter mapping Release Desk's palette tokens and accents onto `Theme`.

pub use super::accent::AccentPreset;
pub use super::color::{
    INK_DARK, INK_LIGHT, contrast_ratio, contrasting_ink, format_hex_color, hsl_to_rgb_hex,
    parse_hex_color, relative_luminance, wcag_luminance,
};
pub use super::tokens::{metrics, palette};

use crate::colors::rgb;
use gpui_kit::component::Theme;
use gpui_kit::{Hsla, black, white};

/// Returns the subtle 1px inset hairline ring color for app icons and org avatars.
pub fn icon_ring_color(is_dark: bool) -> Hsla {
    if is_dark {
        white().opacity(0.12)
    } else {
        black().opacity(0.12)
    }
}

/// Returns the theme-calibrated modal backdrop scrim (`0.48` dark, `0.22` light).
pub fn modal_scrim_color(is_dark: bool) -> Hsla {
    if is_dark {
        black().opacity(0.48)
    } else {
        black().opacity(0.22)
    }
}

/// Returns `true` if the active GPUI theme is dark.
pub fn is_dark_theme(theme: &Theme) -> bool {
    theme.background.l < 0.5
}

/// Applies the locked Carbon Dark / Soft Warm Stone Light palette and accent preset to GPUI's `Theme`.
pub fn apply_theme(theme: &mut Theme, is_dark: bool, accent: AccentPreset) {
    if is_dark {
        theme.background = rgb(palette::DARK_BG).into();
        theme.secondary = rgb(palette::DARK_SURFACE).into();
        theme.muted = rgb(palette::DARK_MUTED).into();
        theme.border = white().opacity(0.10);
        theme.foreground = rgb(palette::DARK_FG).into();
        theme.muted_foreground = rgb(palette::DARK_MUTED_FG).into();
        theme.success = rgb(palette::DARK_SUCCESS).into();
        theme.warning = rgb(palette::DARK_WARNING).into();
        theme.danger = rgb(palette::DARK_DANGER).into();
    } else {
        theme.background = rgb(palette::LIGHT_BG).into();
        theme.secondary = rgb(palette::LIGHT_SURFACE).into();
        theme.muted = rgb(palette::LIGHT_MUTED).into();
        theme.border = black().opacity(0.105);
        theme.foreground = rgb(palette::LIGHT_FG).into();
        theme.muted_foreground = rgb(palette::LIGHT_MUTED_FG).into();
        theme.success = rgb(palette::LIGHT_SUCCESS).into();
        theme.warning = rgb(palette::LIGHT_WARNING).into();
        theme.danger = rgb(palette::LIGHT_DANGER).into();
    }

    let (primary, primary_fg, hover, active) = accent.state_colors(is_dark);
    theme.primary = rgb(primary).into();
    theme.primary_foreground = rgb(primary_fg).into();
    theme.button_primary_hover = rgb(hover).into();
    theme.button_primary_active = rgb(active).into();

    theme.info = theme.foreground;
    theme.tokens.popover = theme.secondary.into();
    theme.button = theme.secondary;
    theme.button_foreground = theme.foreground;
    theme.button_primary = theme.primary;
    theme.button_primary_foreground = theme.primary_foreground;
    theme.tokens.button_primary = theme.button_primary.into();
    theme.tokens.button_primary_hover = theme.button_primary_hover.into();
    theme.tokens.button_primary_active = theme.button_primary_active.into();
    theme.scrollbar_mode = gpui_kit::component::scroll::ScrollbarMode::Always;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::color::mix_rgb;

    #[test]
    fn light_and_dark_palettes_meet_wcag_aa_and_elevation_rules() {
        assert_ne!(palette::LIGHT_BG, 0xFFFFFF);
        assert_ne!(palette::LIGHT_SURFACE, 0xFFFFFF);
        assert_ne!(palette::LIGHT_MUTED, 0xFFFFFF);

        for surface in [
            palette::LIGHT_BG,
            palette::LIGHT_SURFACE,
            palette::LIGHT_MUTED,
        ] {
            assert!(contrast_ratio(palette::LIGHT_FG, surface) >= 4.5);
            assert!(contrast_ratio(palette::LIGHT_MUTED_FG, surface) >= 4.5);
        }
        for (tone, alpha) in [
            (palette::LIGHT_SUCCESS, 0.10),
            (palette::LIGHT_WARNING, 0.11),
            (palette::LIGHT_DANGER, 0.10),
        ] {
            for surface in [palette::LIGHT_BG, palette::LIGHT_SURFACE] {
                let pill_bg = mix_rgb(surface, tone, alpha);
                assert!(
                    contrast_ratio(tone, pill_bg) >= 4.5,
                    "light pill #{tone:06X} on #{pill_bg:06X} below 4.5:1"
                );
            }
        }

        assert!(wcag_luminance(palette::DARK_BG) < wcag_luminance(palette::DARK_SURFACE));
        assert!(wcag_luminance(palette::DARK_SURFACE) < wcag_luminance(palette::DARK_MUTED));
        for surface in [palette::DARK_BG, palette::DARK_SURFACE] {
            assert!(contrast_ratio(palette::DARK_FG, surface) >= 4.5);
            assert!(contrast_ratio(palette::DARK_MUTED_FG, surface) >= 4.5);
        }
        for (tone, alpha) in [
            (palette::DARK_SUCCESS, 0.10),
            (palette::DARK_WARNING, 0.11),
            (palette::DARK_DANGER, 0.10),
        ] {
            let pill_bg = mix_rgb(palette::DARK_SURFACE, tone, alpha);
            assert!(contrast_ratio(tone, pill_bg) >= 4.5);
        }
    }
}
