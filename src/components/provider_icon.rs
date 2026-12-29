//! Bundled provider logos and theme-calibrated circular plates, rendered with zero network dependency.

use crate::components::icons::folder_icon;
use crate::styles::theme::is_dark_theme;
use crate::workspace::ProviderChoice;
use gpui_kit::component::{Icon, Theme};
use gpui_kit::{
    AnyElement, Hsla, IntoElement, ParentElement as _, Styled as _, black, div, px, rgb,
};

/// Soft light plate backing dark-ink provider SVGs on Carbon Dark backgrounds.
pub const DARK_INK_PLATE_RGB: u32 = 0xE9E7E2;

pub fn provider_icon(provider: ProviderChoice) -> Icon {
    let data: &[u8] = match provider {
        ProviderChoice::GitHub => include_bytes!("../../resources/provider-icons/github.svg"),
        ProviderChoice::GitLab => include_bytes!("../../resources/provider-icons/gitlab.svg"),
        ProviderChoice::Bitbucket => include_bytes!("../../resources/provider-icons/bitbucket.svg"),
        ProviderChoice::AzureDevOps => {
            include_bytes!("../../resources/provider-icons/azuredevops.svg")
        }
        ProviderChoice::Gitea => include_bytes!("../../resources/provider-icons/gitea.svg"),
        ProviderChoice::Forgejo => include_bytes!("../../resources/provider-icons/forgejo.svg"),
        ProviderChoice::Codeberg => include_bytes!("../../resources/provider-icons/codeberg.svg"),
        ProviderChoice::AwsCodeCommit => {
            include_bytes!("../../resources/provider-icons/amazonaws.svg")
        }
        ProviderChoice::Custom => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="#354ee8" d="M4 5h16v14H4z"/><path fill="white" d="m9 8-4 4 4 4 1.4-1.4L7.8 12l2.6-2.6zm6 0-1.4 1.4 2.6 2.6-2.6 2.6L15 16l4-4z"/></svg>"##,
    };
    Icon::default().data(data).w(px(25.)).h(px(25.))
}

/// Returns `true` when the bundled provider SVG uses dark ink that disappears on Carbon Dark.
pub fn is_dark_ink_provider(choice: ProviderChoice) -> bool {
    matches!(
        choice,
        ProviderChoice::GitHub | ProviderChoice::AwsCodeCommit
    )
}

/// Renders a dark/light-calibrated provider glyph suitable for small chips and badges.
pub fn provider_badge_glyph(provider: &str, icon_size: f32, theme: &Theme) -> AnyElement {
    if provider.eq_ignore_ascii_case("local") {
        return folder_icon()
            .w(px(icon_size))
            .h(px(icon_size))
            .text_color(theme.foreground)
            .into_any_element();
    }
    provider_icon(ProviderChoice::from_source_provider(provider))
        .w(px(icon_size))
        .h(px(icon_size))
        .into_any_element()
}

/// Renders a circular provider badge with a soft light plate on Carbon Dark for dark-ink SVGs.
pub fn provider_plate_chip(
    provider: &str,
    plate_size: f32,
    icon_size: f32,
    theme: &Theme,
) -> AnyElement {
    let is_dark = is_dark_theme(theme);
    let is_local = provider.eq_ignore_ascii_case("local");
    let choice = ProviderChoice::from_source_provider(provider);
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
        .child(provider_badge_glyph(provider, icon_size, theme))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
