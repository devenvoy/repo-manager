//! Pure color math, hex input validation, and WCAG contrast classification.
//!
//! Kept free of GPUI types so every state transition and edge case is unit-testable.

use crate::styles::theme::{contrast_ratio, format_hex_color, hsl_to_rgb_hex, parse_hex_color};

/// Twelve evenly distributed hues used in the quick-pick hue bar.
pub const HUE_STOPS: [f32; 12] = [
    0.0, 22.0, 40.0, 56.0, 108.0, 145.0, 174.0, 198.0, 222.0, 256.0, 290.0, 330.0,
];

/// Default fallback custom accent used before the user enters a custom color.
pub const DEFAULT_CUSTOM_HEX: u32 = 0x7C5CFF;

/// Type-driven validation state for the custom hex text field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HexValidation {
    /// Input is empty or whitespace-only.
    Empty,
    /// Input starts cleanly with optional `#` and 1–2, 4, or 5 valid hex digits.
    Incomplete,
    /// Valid 3-digit shorthand (`#RGB` / `RGB`), expanded to 24-bit RGB.
    ValidShort(u32),
    /// Valid full 6-digit hex (`#RRGGBB` / `RRGGBB`).
    ValidFull(u32),
    /// Contains non-hex characters, repeated `#`, or exceeds 6 hex digits.
    Invalid(&'static str),
}

impl HexValidation {
    /// Returns the parsed 24-bit RGB color when the input is complete and valid.
    pub fn parsed_hex(self) -> Option<u32> {
        match self {
            Self::ValidShort(hex) | Self::ValidFull(hex) => Some(hex),
            Self::Empty | Self::Incomplete | Self::Invalid(_) => None,
        }
    }

    /// User-facing status/error copy displayed beneath the hex input.
    ///
    /// When `show_submit_error` is `true` (after pressing Enter or clicking Apply),
    /// `Empty` and `Incomplete` escalate into explicit error guidance.
    pub fn feedback_message(self, show_submit_error: bool) -> (bool, String) {
        match self {
            Self::Invalid(msg) => (true, msg.to_string()),
            Self::Empty if show_submit_error => (
                true,
                "Enter a hex color such as #D97745 or #3B8.".to_string(),
            ),
            Self::Incomplete if show_submit_error => (
                true,
                "Incomplete hex — enter 3 or 6 hex digits (#RGB or #RRGGBB).".to_string(),
            ),
            Self::Empty => (
                false,
                "Supports #RGB or #RRGGBB · Enter to apply".to_string(),
            ),
            Self::Incomplete => (
                false,
                "Keep typing — use 3 or 6 hex digits (0–9, A–F)".to_string(),
            ),
            Self::ValidShort(hex) => (
                false,
                format!("Expands to {} · Enter or Apply", format_hex_color(hex)),
            ),
            Self::ValidFull(hex) => (false, format!("Applied {}", format_hex_color(hex))),
        }
    }
}

/// Validates user-entered hex text into an explicit, exhaustive state.
pub fn validate_hex_input(raw: &str) -> HexValidation {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return HexValidation::Empty;
    }
    let clean = match trimmed.strip_prefix('#') {
        Some(rest) => rest,
        None => trimmed,
    };
    if clean.is_empty() {
        return HexValidation::Incomplete;
    }
    if clean.starts_with('#') {
        return HexValidation::Invalid("Use at most one leading # (#RGB or #RRGGBB).");
    }
    if !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return HexValidation::Invalid("Only hex digits 0–9 and A–F are allowed.");
    }
    if clean.len() > 6 {
        return HexValidation::Invalid("Too many digits — use #RGB or #RRGGBB.");
    }
    match clean.len() {
        6 => parse_hex_color(trimmed).map_or(
            HexValidation::Invalid("Enter a valid #RRGGBB color."),
            HexValidation::ValidFull,
        ),
        3 => parse_hex_color(trimmed).map_or(
            HexValidation::Invalid("Enter a valid #RGB color."),
            HexValidation::ValidShort,
        ),
        _ => HexValidation::Incomplete,
    }
}

/// Converts a 24-bit RGB integer into `(hue_deg [0..360), saturation [0..1], lightness [0..1])`.
pub fn rgb_to_hsl(hex: u32) -> (f32, f32, f32) {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let l = (max + min) * 0.5;

    if delta <= f32::EPSILON {
        return (0.0, 0.0, l);
    }

    let s = delta / (1.0 - (2.0 * l - 1.0).abs());
    let h = if (max - r).abs() <= f32::EPSILON {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max - g).abs() <= f32::EPSILON {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };

    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

/// Returns six curated tone variants (muted → balanced → vivid, light → deep) for `hue_deg`.
pub fn tone_stops_for_hue(hue_deg: f32, is_dark: bool) -> [u32; 6] {
    let stops = if is_dark {
        [
            (0.45, 0.74),
            (0.62, 0.68),
            (0.76, 0.62),
            (0.68, 0.52),
            (0.62, 0.42),
            (0.36, 0.56),
        ]
    } else {
        [
            (0.34, 0.58),
            (0.56, 0.50),
            (0.72, 0.46),
            (0.68, 0.38),
            (0.62, 0.30),
            (0.28, 0.40),
        ]
    };
    stops.map(|(sat, light)| hsl_to_rgb_hex(hue_deg, sat, light))
}

/// WCAG contrast quality tier for accent button text legibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContrastRating {
    /// Contrast >= 7.0:1 (WCAG AAA).
    Enhanced,
    /// Contrast >= 4.5:1 (WCAG AA).
    Good,
    /// Contrast < 4.5:1 (below WCAG AA normal text).
    Low,
}

impl ContrastRating {
    /// Short pill label matching the rating tier.
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Enhanced => "AAA",
            Self::Good => "AA",
            Self::Low => "Low",
        }
    }
}

/// Computes the WCAG contrast ratio and rating tier between an accent fill and its ink.
pub fn contrast_assessment(bg_hex: u32, fg_hex: u32) -> (f32, ContrastRating) {
    let ratio = contrast_ratio(bg_hex, fg_hex);
    let rating = if ratio >= 7.0 {
        ContrastRating::Enhanced
    } else if ratio >= 4.5 {
        ContrastRating::Good
    } else {
        ContrastRating::Low
    };
    (ratio, rating)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_validation_classifies_every_user_state() {
        assert_eq!(validate_hex_input(""), HexValidation::Empty);
        assert_eq!(validate_hex_input("   "), HexValidation::Empty);
        assert_eq!(validate_hex_input("#"), HexValidation::Incomplete);
        assert_eq!(validate_hex_input("#d9"), HexValidation::Incomplete);
        assert_eq!(validate_hex_input("#d977"), HexValidation::Incomplete);
        assert_eq!(validate_hex_input("d9774"), HexValidation::Incomplete);
        assert_eq!(
            validate_hex_input("#3B8"),
            HexValidation::ValidShort(0x33BB88)
        );
        assert_eq!(
            validate_hex_input("f0a"),
            HexValidation::ValidShort(0xFF00AA)
        );
        assert_eq!(
            validate_hex_input("#D97745"),
            HexValidation::ValidFull(0xD97745)
        );
        assert_eq!(
            validate_hex_input("  3d5f82 "),
            HexValidation::ValidFull(0x3D5F82)
        );
        assert!(matches!(
            validate_hex_input("##d97745"),
            HexValidation::Invalid(_)
        ));
        assert!(matches!(
            validate_hex_input("#zzzzzz"),
            HexValidation::Invalid(_)
        ));
        assert!(matches!(
            validate_hex_input("copper"),
            HexValidation::Invalid(_)
        ));
        assert!(matches!(
            validate_hex_input("#1234567"),
            HexValidation::Invalid(_)
        ));
    }

    #[test]
    fn feedback_message_escalates_only_on_submit_for_incomplete_text() {
        let (is_err, msg) = HexValidation::Incomplete.feedback_message(false);
        assert!(!is_err);
        assert!(msg.contains("hex"));

        let (is_err, msg) = HexValidation::Incomplete.feedback_message(true);
        assert!(is_err);
        assert!(msg.contains("Incomplete"));

        let (is_err, _) = HexValidation::Empty.feedback_message(true);
        assert!(is_err);

        let (is_err, msg) = HexValidation::ValidShort(0x33BB88).feedback_message(false);
        assert!(!is_err);
        assert!(msg.contains("#33BB88"));
    }

    #[test]
    fn rgb_to_hsl_and_tone_stops_round_trip_sensibly() {
        let (h, s, l) = rgb_to_hsl(0xFF0000);
        assert!(h.abs() < 0.5);
        assert!((s - 1.0).abs() < 0.01);
        assert!((l - 0.5).abs() < 0.01);

        let (h, s, _l) = rgb_to_hsl(0x808080);
        assert_eq!(h, 0.0);
        assert_eq!(s, 0.0);

        let tones_dark = tone_stops_for_hue(22.0, true);
        let tones_light = tone_stops_for_hue(22.0, false);
        assert_eq!(tones_dark.len(), 6);
        assert_eq!(tones_light.len(), 6);
        assert_ne!(tones_dark[0], tones_dark[4]);
        assert_ne!(tones_light[0], tones_light[4]);
    }

    #[test]
    fn contrast_assessment_assigns_wcag_tiers() {
        let (ratio, rating) = contrast_assessment(0xFFFFFF, 0x000000);
        assert!(ratio >= 20.9);
        assert_eq!(rating, ContrastRating::Enhanced);

        let (ratio, rating) = contrast_assessment(0x22C55E, 0x141312);
        assert!(ratio >= 7.0);
        assert_eq!(rating, ContrastRating::Enhanced);

        let (_ratio, rating) = contrast_assessment(0x777777, 0x555555);
        assert_eq!(rating, ContrastRating::Low);
    }
}
