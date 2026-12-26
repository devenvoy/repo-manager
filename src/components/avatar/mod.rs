//! Modular avatar and app icon components with strict image-first framing.
//!
//! Splits pure monogram extraction (`initials.rs`) from GPUI image/ring framing (`frame.rs`).

mod frame;
mod initials;
#[cfg(test)]
mod tests;

pub use initials::{name_initials, source_initials};

use frame::{FramedIcon, InitialsBadge, render_framed_image, render_initials_surface};
use gpui_kit::component::Theme;
use gpui_kit::{IntoElement, SharedString};
use std::path::Path;

/// Square rounded-corner fallback badge used ONLY when no real icon artwork exists or fails to load.
pub fn repo_initials_badge(name: &str, size_px: f32) -> impl IntoElement + 'static {
    InitialsBadge {
        initials: name_initials(name).into(),
        size_px,
        circular: false,
    }
}

/// Circular fallback badge used ONLY for circular avatars (never nests a square box inside a circle).
pub fn source_initials_circle(handle: &str, size_px: f32) -> impl IntoElement + 'static {
    InitialsBadge {
        initials: source_initials(handle).into(),
        size_px,
        circular: true,
    }
}

/// Backward compatibility placeholder: renders a neutral theme-aware initials badge.
pub fn app_badge(name: &str, size_px: f32) -> impl IntoElement + 'static {
    repo_initials_badge(name, size_px)
}

/// Renders a circular user or organization avatar using `ObjectFit::Cover`, inset ring, and circular fallback.
pub fn source_avatar(
    handle: &str,
    avatar_file: Option<&Path>,
    size: f32,
    theme: &Theme,
) -> impl IntoElement {
    let initials: SharedString = source_initials(handle).into();
    if let Some(path) = avatar_file {
        return render_framed_image(path, initials, size, true, theme).into_any_element();
    }
    render_initials_surface(initials, size, true, theme).into_any_element()
}

/// Renders a square repository/app icon with real image priority, `ObjectFit::Cover`, and theme-aware inset ring.
///
/// `_provider` is retained for caller compatibility while artwork comes directly from `icon_path`.
pub fn repo_icon_with_provider(
    name: &str,
    size_px: f32,
    icon_path: Option<&Path>,
    _provider: Option<&str>,
) -> impl IntoElement + 'static {
    let initials: SharedString = name_initials(name).into();
    if let Some(path) = icon_path {
        return FramedIcon {
            fallback_initials: initials,
            size_px,
            image_path: path.to_path_buf(),
            circular: false,
        }
        .into_any_element();
    }
    InitialsBadge {
        initials,
        size_px,
        circular: false,
    }
    .into_any_element()
}

pub fn repo_icon(name: &str, size_px: f32, icon_path: Option<&Path>) -> impl IntoElement + 'static {
    repo_icon_with_provider(name, size_px, icon_path, None)
}

pub fn repo_avatar(name: &str, size: f32, icon_path: Option<&Path>) -> impl IntoElement {
    repo_icon(name, size, icon_path)
}

pub fn repo_avatar_default(name: &str, size: f32) -> impl IntoElement {
    repo_initials_badge(name, size)
}
