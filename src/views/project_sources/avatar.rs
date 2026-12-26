//! Circular source profile avatar with `ObjectFit::Cover`, Retina caching, and inset ring.

use crate::components::avatar::source_avatar;
use crate::components::icons::folder_icon;
use crate::components::provider_icon::provider_icon;
use crate::styles::theme::is_dark_theme;
use crate::workspace::ProviderChoice;
use crate::workspace_sources::WorkspaceSource;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{
    AnyElement, Context, Hsla, IntoElement, ParentElement as _, Styled as _, black, div, px, rgb,
};

const DARK_INK_PLATE_RGB: u32 = 0xE9E7E2;

pub(super) fn provider_choice(provider: &str) -> ProviderChoice {
    ProviderChoice::from_source_provider(provider)
}

/// Returns `true` when the bundled provider SVG uses dark ink that disappears on Carbon Dark.
pub(super) fn is_dark_ink_provider(choice: ProviderChoice) -> bool {
    matches!(
        choice,
        ProviderChoice::GitHub | ProviderChoice::AwsCodeCommit
    )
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

/// Renders a dark/light-calibrated provider glyph suitable for small chips and badges.
pub(super) fn provider_badge_glyph(
    provider: &str,
    choice: ProviderChoice,
    icon_size: f32,
    theme: &Theme,
) -> AnyElement {
    if provider.eq_ignore_ascii_case("local") {
        return folder_icon()
            .w(px(icon_size))
            .h(px(icon_size))
            .text_color(theme.foreground)
            .into_any_element();
    }
    provider_icon(choice)
        .w(px(icon_size))
        .h(px(icon_size))
        .into_any_element()
}

/// Renders a circular provider badge with a soft light plate in Carbon Dark for dark-ink SVGs.
pub(super) fn provider_plate_chip(
    provider: &str,
    choice: ProviderChoice,
    plate_size: f32,
    icon_size: f32,
    theme: &Theme,
) -> AnyElement {
    let is_dark = is_dark_theme(theme);
    let is_local = provider.eq_ignore_ascii_case("local");
    let use_light_plate = !is_local && is_dark && is_dark_ink_provider(choice);

    let bg: Hsla = if use_light_plate {
        rgb(DARK_INK_PLATE_RGB).into()
    } else {
        theme.secondary
    };
    let border: Hsla = if use_light_plate {
        black().opacity(0.18)
    } else {
        theme.border
    };

    div()
        .w(px(plate_size))
        .h(px(plate_size))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .child(provider_badge_glyph(provider, choice, icon_size, theme))
        .into_any_element()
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
    let choice = provider_choice(&source.provider);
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
        .child(
            div()
                .absolute()
                .bottom(px(-2.))
                .right(px(-2.))
                .child(provider_plate_chip(
                    &source.provider,
                    choice,
                    badge_size,
                    icon_size,
                    theme,
                )),
        )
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
    fn dark_ink_detection_matches_bundled_dark_svgs() {
        assert!(is_dark_ink_provider(ProviderChoice::GitHub));
        assert!(is_dark_ink_provider(ProviderChoice::AwsCodeCommit));
        assert!(!is_dark_ink_provider(ProviderChoice::GitLab));
        assert!(!is_dark_ink_provider(ProviderChoice::Bitbucket));
        assert!(!is_dark_ink_provider(ProviderChoice::Codeberg));
        assert!(!is_dark_ink_provider(ProviderChoice::Gitea));
        assert!(!is_dark_ink_provider(ProviderChoice::Forgejo));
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
