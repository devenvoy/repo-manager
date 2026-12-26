//! Pure image classification, Retina bucket sizing, and Lanczos3 square-cover downsampling.

use image::imageops::FilterType;
use std::io::Read as _;
use std::path::Path;

/// Maps logical display size to a thumbnail bucket tuned for mipmapless 2× Retina bilinear sampling.
pub(super) fn target_bucket(display_px: f32) -> u32 {
    if !display_px.is_finite() || display_px <= 28.0 {
        // 22px@2×=44 (1.45×), 26px@2×=52 (1.23×)
        64
    } else if display_px <= 40.0 {
        // 32px@2×=64 (1.50×), 38px@2×=76 (1.26×)
        96
    } else if display_px <= 64.0 {
        // 44px@2×=88 (1.45×), 56px@2×=112 (1.14×)
        128
    } else {
        256
    }
}

/// Detects SVG files by extension (case-insensitive) or XML/SVG header when extensionless.
pub(super) fn is_svg_source(source: &Path) -> bool {
    if let Some(ext) = source.extension().and_then(|e| e.to_str()) {
        if ext.eq_ignore_ascii_case("svg") {
            return true;
        }
        if matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "ico" | "gif" | "bmp" | "tif" | "tiff" | "avif"
        ) {
            return false;
        }
    }

    let Ok(mut file) = std::fs::File::open(source) else {
        return false;
    };
    let mut buf = [0u8; 160];
    let Ok(read) = file.read(&mut buf) else {
        return false;
    };
    let head = String::from_utf8_lossy(&buf[..read]);
    let trimmed = head.trim_start().trim_start_matches('\u{feff}');
    trimmed.starts_with("<svg") || (trimmed.starts_with("<?xml") && trimmed.contains("<svg"))
}

/// Center-crops to square and downsamples with Lanczos3 when `min(w, h) > bucket`.
///
/// Matches `ObjectFit::Cover` framing so wide/tall images never upscale on their short edge.
pub(super) fn downsample_for_cover(img: image::DynamicImage, bucket: u32) -> image::DynamicImage {
    let w = img.width();
    let h = img.height();
    let side = w.min(h);
    if side <= bucket {
        return img;
    }
    let cropped = if w != h {
        let x = (w - side) / 2;
        let y = (h - side) / 2;
        img.crop_imm(x, y, side, side)
    } else {
        img
    };
    cropped.resize_exact(bucket, bucket, FilterType::Lanczos3)
}
