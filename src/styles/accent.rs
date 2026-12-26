//! Accent preset domain model with WCAG-aware foreground ink selection.

use super::color::{contrasting_ink, mix_rgb};
use serde::{Deserialize, Serialize};

/// Selectable accent preset (including user-picked custom RGB color).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AccentPreset {
    #[default]
    Mono,
    Copper,
    Emerald,
    Slate,
    Amber,
    Rose,
    Custom(u32),
}

impl AccentPreset {
    /// Ordered list of built-in accent presets shown in Appearance settings.
    pub const BUILTINS: [Self; 6] = [
        Self::Mono,
        Self::Copper,
        Self::Emerald,
        Self::Slate,
        Self::Amber,
        Self::Rose,
    ];

    /// Human-readable label for UI swatches, tooltips, and status toasts.
    pub fn label(self) -> &'static str {
        match self {
            Self::Mono => "Mono",
            Self::Copper => "Copper",
            Self::Emerald => "Emerald",
            Self::Slate => "Slate",
            Self::Amber => "Amber",
            Self::Rose => "Rose",
            Self::Custom(_) => "Custom",
        }
    }

    /// Returns `true` when this preset holds a user-selected custom RGB hex.
    pub fn is_custom(self) -> bool {
        matches!(self, Self::Custom(_))
    }

    /// Returns the display swatch RGB hex for the given theme brightness.
    pub fn swatch_hex(self, is_dark: bool) -> u32 {
        match (self, is_dark) {
            (Self::Mono, true) => 0xE8E8EC,
            (Self::Mono, false) => 0x262522,
            (Self::Copper, true) => 0xD97745,
            (Self::Copper, false) => 0xA84E21,
            (Self::Emerald, true) => 0x22C55E,
            (Self::Emerald, false) => 0x1B7A43,
            (Self::Slate, true) => 0x6B8CAE,
            (Self::Slate, false) => 0x3D5F82,
            (Self::Amber, true) => 0xE5A538,
            (Self::Amber, false) => 0xB07412,
            (Self::Rose, true) => 0xE06C75,
            (Self::Rose, false) => 0xB33E4A,
            (Self::Custom(hex), _) => hex & 0x00FF_FFFF,
        }
    }

    /// Returns `(primary, foreground, hover, active)` RGB tuples with WCAG-aware ink contrast.
    pub(crate) fn state_colors(self, is_dark: bool) -> (u32, u32, u32, u32) {
        let primary = self.swatch_hex(is_dark);
        let fg = contrasting_ink(primary);
        let hover = if is_dark {
            mix_rgb(primary, 0xFFFFFF, 0.12)
        } else {
            mix_rgb(primary, 0x000000, 0.12)
        };
        let active = if is_dark {
            mix_rgb(primary, 0x000000, 0.12)
        } else {
            mix_rgb(primary, 0x000000, 0.22)
        };
        (primary, fg, hover, active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::color::{INK_DARK, INK_LIGHT, contrast_ratio};

    #[test]
    fn presets_meet_wcag_aa_and_mask_custom_values() {
        assert_eq!(AccentPreset::BUILTINS.len(), 6);
        assert_eq!(AccentPreset::default(), AccentPreset::Mono);
        assert!(AccentPreset::Custom(0x123456).is_custom());
        assert!(!AccentPreset::Mono.is_custom());
        assert_eq!(AccentPreset::Custom(0xFF12_3456).swatch_hex(true), 0x123456);
        assert_eq!(AccentPreset::Custom(0x123456).label(), "Custom");

        for is_dark in [true, false] {
            for preset in AccentPreset::BUILTINS {
                let (primary, fg, hover, active) = preset.state_colors(is_dark);
                assert!(fg == INK_DARK || fg == INK_LIGHT);
                let other = if fg == INK_DARK { INK_LIGHT } else { INK_DARK };
                assert!(contrast_ratio(primary, fg) >= contrast_ratio(primary, other));
                assert!(
                    contrast_ratio(primary, fg) >= 4.5,
                    "{preset:?} (dark={is_dark}) ink contrast below 4.5:1"
                );
                assert_ne!(hover, active);
            }
        }

        // Pure black custom accent still produces a visible hover state on dark theme.
        let (primary, fg, hover, _active) = AccentPreset::Custom(0x000000).state_colors(true);
        assert_eq!(primary, 0x000000);
        assert_eq!(fg, INK_LIGHT);
        assert_ne!(hover, primary);
    }
}
