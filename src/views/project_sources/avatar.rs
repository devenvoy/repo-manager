//! Circular source profile avatar with `ObjectFit::Cover`, Retina caching, and inset ring.

use crate::components::avatar::source_avatar;
use crate::components::provider_icon;
use crate::workspace::ProviderChoice;
use crate::workspace_sources::WorkspaceSource;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div, px};

pub(super) fn provider_choice(provider: &str) -> ProviderChoice {
    ProviderChoice::from_source_provider(provider)
}

/// Returns the best non-empty label for avatar monogram fallback.
pub(super) fn avatar_fallback_label(source: &WorkspaceSource) -> &str {
    source
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&source.handle)
}

/// Renders a circular provider badge backed by the shared `components::provider_icon` plate helper.
pub(super) fn provider_plate_chip(
    provider: &str,
    _choice: ProviderChoice,
    plate_size: f32,
    icon_size: f32,
    theme: &Theme,
) -> AnyElement {
    provider_icon::provider_plate_chip(provider, plate_size, icon_size, theme)
}

pub(crate) fn profile_image_sized<T: 'static>(
    source: &WorkspaceSource,
    size: f32,
    cx: &Context<T>,
) -> AnyElement {
    profile_image_with_theme(source, size, cx.theme())
}

/// Theme-parameterized avatar renderer shared by List rows, Grid cards, and dialogs.
///
/// Delegates image framing to `components::avatar::source_avatar` so every profile gets:
/// - Lanczos3 Retina thumbnail resolution,
/// - `ObjectFit::Cover` without stretching,
/// - a true 1px `absolute().inset_0()` hairline ring on Light and Dark themes, and
/// - a circular monogram fallback only when artwork is missing or fails to load.
pub(super) fn profile_image_with_theme(
    source: &WorkspaceSource,
    size: f32,
    theme: &Theme,
) -> AnyElement {
    let badge_size = (size * 0.41).clamp(13., 18.).round();
    let icon_size = (badge_size * 0.62).round().max(8.);
    let avatar_path = source.avatar_cache_request().map(|(_, path)| path);
    let fallback_name = avatar_fallback_label(source);

    div()
        .relative()
        .flex_shrink_0()
        .w(px(size))
        .h(px(size))
        .child(source_avatar(
            fallback_name,
            avatar_path.as_deref(),
            size,
            theme,
        ))
        .child(div().absolute().bottom(px(-2.)).right(px(-2.)).child(
            provider_icon::provider_plate_chip(&source.provider, badge_size, icon_size, theme),
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace_sources::WorkspaceSource;

    fn sample_source(display_name: Option<&str>, handle: &str, provider: &str) -> WorkspaceSource {
        WorkspaceSource {
            handle: handle.into(),
            display_name: display_name.map(Into::into),
            avatar_url: None,
            bio: None,
            provider: provider.into(),
            repositories: vec![],
        }
    }

    #[test]
    fn fallback_label_skips_blank_display_name() {
        assert_eq!(
            avatar_fallback_label(&sample_source(Some("  ArtCraft  "), "storytold", "github")),
            "ArtCraft"
        );
        assert_eq!(
            avatar_fallback_label(&sample_source(Some("   "), "storytold", "github")),
            "storytold"
        );
        assert_eq!(
            avatar_fallback_label(&sample_source(None, "tangency-labs", "gitlab")),
            "tangency-labs"
        );
    }
}
