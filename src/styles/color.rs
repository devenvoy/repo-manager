//! Pure RGB hex parsing, HSL conversion, and WCAG 2.x luminance/contrast helpers.
//!
//! Kept independent from GPUI so color invariants can be tested and reused directly.

/// High-contrast dark ink paired with bright accent surfaces.
pub const INK_DARK: u32 = 0x141312;
/// High-contrast light ink paired with dark accent surfaces.
pub const INK_LIGHT: u32 = 0xF6F5F2;

/// Parses a `#RRGGBB`, `RRGGBB`, `#RGB`, or `RGB` hex color string into a 24-bit RGB integer.
///
/// Rejects malformed strings, alpha suffixes, and repeated leading `#` characters.
pub fn parse_hex_color(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    let clean = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if clean.len() == 6 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        u32::from_str_radix(clean, 16).ok()
    } else if clean.len() == 3 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        let bytes = clean.as_bytes();
        let expand = |b: u8| -> Option<u32> {
            let d = (b as char).to_digit(16)?;
            Some(d * 17)
        };
        Some((expand(bytes[0])? << 16) | (expand(bytes[1])? << 8) | expand(bytes[2])?)
    } else {
        None
    }
}

/// Formats a 24-bit RGB integer as uppercase `#RRGGBB`.
pub fn format_hex_color(hex: u32) -> String {
    format!("#{:06X}", hex & 0x00FF_FFFF)
}

/// Converts a hue `[0..360)`, saturation `[0..1]`, and lightness `[0..1]` to 24-bit RGB.
///
/// Non-finite inputs fall back to neutral bounds (`hue = 0`, `s = 0`, `l = 0`).
pub fn hsl_to_rgb_hex(hue_deg: f32, saturation: f32, lightness: f32) -> u32 {
    let hue = if hue_deg.is_finite() { hue_deg } else { 0.0 };
    let sat = if saturation.is_finite() {
        saturation.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let light = if lightness.is_finite() {
        lightness.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let h = hue.rem_euclid(360.0) / 60.0;
    let c = (1.0 - (2.0 * light - 1.0).abs()) * sat;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = light - c / 2.0;
    let to_byte = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u32;
    (to_byte(r1) << 16) | (to_byte(g1) << 8) | to_byte(b1)
}

/// Computes normalized perceptual sRGB luma (`0.0` black to `1.0` white).
///
/// Kept for callers thresholding around `0.42`. Use [`wcag_luminance`] or
/// [`contrasting_ink`] when strict WCAG 2.x linearized luminance is needed.
pub fn relative_luminance(hex: u32) -> f32 {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Computes linearized WCAG 2.x relative luminance (`0.0` black to `1.0` white).
pub fn wcag_luminance(hex: u32) -> f32 {
    let linearize = |shift: u32| -> f32 {
        let c = ((hex >> shift) & 0xFF) as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linearize(16) + 0.7152 * linearize(8) + 0.0722 * linearize(0)
}

/// Computes the WCAG 2.x contrast ratio (`1.0..=21.0`) between two RGB hex colors.
pub fn contrast_ratio(a: u32, b: u32) -> f32 {
    let la = wcag_luminance(a);
    let lb = wcag_luminance(b);
    let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Chooses whichever of [`INK_DARK`] (`#141312`) or [`INK_LIGHT`] (`#F6F5F2`)
/// achieves the higher WCAG 2.x contrast ratio against `bg_hex`.
pub fn contrasting_ink(bg_hex: u32) -> u32 {
    if contrast_ratio(bg_hex, INK_DARK) >= contrast_ratio(bg_hex, INK_LIGHT) {
        INK_DARK
    } else {
        INK_LIGHT
    }
}

/// Linearly blends `base` toward `target` by `amount` clamped to `[0.0, 1.0]`.
pub(crate) fn mix_rgb(base: u32, target: u32, amount: f32) -> u32 {
    let t = amount.clamp(0.0, 1.0);
    let blend = |shift: u32| -> u32 {
        let b = ((base >> shift) & 0xFF) as f32;
        let g = ((target >> shift) & 0xFF) as f32;
        (b + (g - b) * t).round().clamp(0.0, 255.0) as u32
    };
    (blend(16) << 16) | (blend(8) << 8) | blend(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing_and_formatting_cover_edge_cases() {
        assert_eq!(parse_hex_color("#d97745"), Some(0xD97745));
        assert_eq!(parse_hex_color("  D97745  "), Some(0xD97745));
        assert_eq!(parse_hex_color("0f0"), Some(0x00FF00));
        assert_eq!(parse_hex_color("#a1B"), Some(0xAA11BB));
        assert_eq!(parse_hex_color("##d97745"), None);
        assert_eq!(parse_hex_color("#1234"), None);
        assert_eq!(parse_hex_color("#12345678"), None);
        assert_eq!(parse_hex_color(""), None);
        assert_eq!(parse_hex_color("invalid"), None);
        assert_eq!(format_hex_color(0x3D5F82), "#3D5F82");
        assert_eq!(format_hex_color(0xFF12_3456), "#123456");
    }

    #[test]
    fn luminance_contrast_and_hsl_math_hold() {
        assert!(relative_luminance(0xFFFFFF) > 0.9);
        assert!(relative_luminance(0x111113) < 0.1);
        assert!((wcag_luminance(0xFFFFFF) - 1.0).abs() < 1e-4);
        assert!((wcag_luminance(0x000000) - 0.0).abs() < 1e-4);
        assert!((contrast_ratio(0x000000, 0xFFFFFF) - 21.0).abs() < 1e-3);
        assert_eq!(contrasting_ink(0xFFFFFF), INK_DARK);
        assert_eq!(contrasting_ink(0x000000), INK_LIGHT);

        assert_eq!(hsl_to_rgb_hex(0.0, 1.0, 0.5), 0xFF0000);
        assert_eq!(hsl_to_rgb_hex(360.0, 1.0, 0.5), 0xFF0000);
        assert_eq!(hsl_to_rgb_hex(-120.0, 1.0, 0.5), 0x0000FF);
        assert_eq!(hsl_to_rgb_hex(120.0, 0.0, 0.5), 0x808080);
        assert_eq!(hsl_to_rgb_hex(f32::NAN, f32::NAN, f32::NAN), 0x000000);
    }
}
