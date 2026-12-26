//! Crisp Lanczos3 Retina thumbnail cache for high-resolution raster app icons & avatars.
//!
//! GPUI's Metal polychrome sprite sampler uses linear filtering without mipmaps, so shrinking
//! a 1024×1024 PNG directly to 26×26px produces severe aliasing/pixelation. This module
//! orchestrates `image_ops` (bucket sizing, SVG detection, square-cover Lanczos3 downsampling)
//! and `cache` (size/mtime-validated memory cache + atomic disk cache).

mod cache;
mod image_ops;
#[cfg(test)]
mod tests;

use cache::{CachedThumb, cache_key_filename, lock_mem_cache, thumb_cache_dir, unique_tmp_path};
use image_ops::{downsample_for_cover, is_svg_source, target_bucket};
use std::path::{Path, PathBuf};

/// Returns a crisp, anti-aliased path ready for `img(...)` at `display_px`.
///
/// - `.svg` files (and extensionless SVGs) pass through unchanged so `resvg` renders native vectors.
/// - Small or missing raster files pass through unchanged without polluting the cache.
/// - High-res raster images (`min(w, h) > bucket`) are center-cropped and Lanczos3-downsampled
///   to `bucket × bucket` PNGs cached in memory (validated by size + mtime) and on disk.
pub fn resolve_crisp_icon_path(source: &Path, display_px: f32) -> PathBuf {
    resolve_crisp_icon_path_inner(source, display_px, None)
}

#[cfg(test)]
pub(crate) fn resolve_crisp_icon_path_in(
    source: &Path,
    display_px: f32,
    cache_dir: &Path,
) -> PathBuf {
    resolve_crisp_icon_path_inner(source, display_px, Some(cache_dir))
}

fn resolve_crisp_icon_path_inner(
    source: &Path,
    display_px: f32,
    explicit_cache_dir: Option<&Path>,
) -> PathBuf {
    if is_svg_source(source) {
        return source.to_path_buf();
    }

    // Single metadata stat validates existence, size, and mtime for both memory and disk caches.
    let Ok(meta) = std::fs::metadata(source) else {
        return source.to_path_buf();
    };
    if !meta.is_file() {
        return source.to_path_buf();
    }
    let len = meta.len();
    let modified = meta.modified().ok();

    let bucket = target_bucket(display_px);
    let key = (source.to_path_buf(), bucket);
    {
        let guard = lock_mem_cache();
        if let Some(cached) = guard.get(&key)
            && cached.matches_file(len, modified)
        {
            return cached.path().to_path_buf();
        }
    }

    let Some(dir) = resolve_cache_dir(explicit_cache_dir) else {
        return source.to_path_buf();
    };

    let thumb_path = dir.join(cache_key_filename(source, len, modified, bucket));
    if thumb_path.is_file() {
        lock_mem_cache().insert(key, CachedThumb::new(len, modified, thumb_path.clone()));
        return thumb_path;
    }

    let needs_resize = image::image_dimensions(source)
        .map(|(w, h)| w.min(h) > bucket)
        .unwrap_or(false);

    let result = if needs_resize {
        generate_thumbnail(source, &thumb_path, bucket)
    } else {
        source.to_path_buf()
    };

    lock_mem_cache().insert(key, CachedThumb::new(len, modified, result.clone()));
    result
}

fn resolve_cache_dir(explicit_cache_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(explicit) = explicit_cache_dir {
        std::fs::create_dir_all(explicit).ok()?;
        return Some(explicit.to_path_buf());
    }
    thumb_cache_dir()
}

fn generate_thumbnail(source: &Path, thumb_path: &Path, bucket: u32) -> PathBuf {
    let Ok(img) = image::open(source) else {
        return source.to_path_buf();
    };
    let resized = downsample_for_cover(img, bucket);
    let tmp_path = unique_tmp_path(thumb_path);
    if resized
        .save_with_format(&tmp_path, image::ImageFormat::Png)
        .is_ok()
        && std::fs::rename(&tmp_path, thumb_path).is_ok()
    {
        thumb_path.to_path_buf()
    } else {
        let _ = std::fs::remove_file(&tmp_path);
        source.to_path_buf()
    }
}
