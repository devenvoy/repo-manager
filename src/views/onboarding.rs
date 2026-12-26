//! Standalone first-run welcome sheet (`440px` fixed).
//!
//! Exports cohesive `pub(crate)` framing primitives (`welcome_window_shell`,
//! `welcome_brand_header`, `trust_badge_strip`) so [`crate::views::welcome`]
//! shares identical proportions, radii, and Carbon/Paper contrast.

use crate::components::badge::{PillVariant, status_pill, tabular_nums};
use crate::components::icons::{brand_logo, lock_icon};
use crate::components::motion_button::Button;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{icon_ring_color, is_dark_theme, metrics};
use crate::views::project_workspace::settings::row_divider_color;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{
    Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use std::path::Path;

pub(crate) const WELCOME_WINDOW_W: f32 = 440.;
const BRAND_MARK_SIZE: f32 = 56.;
const BRAND_MARK_RADIUS: f32 = 13.;
const BRAND_LOGO_SIZE: f32 = 26.;
const MAX_TAGLINE_W: f32 = 320.;
const PATH_DISPLAY_BUDGET: usize = 54;

/// Renders the compact standalone first-run welcome window (`440px` fixed).
pub fn render_onboarding<T: 'static>(
    library_path: &str,
    applications_path: &str,
    cx: &Context<T>,
    on_agree: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider = row_divider_color(is_dark);
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let home_ref = home.as_deref();

    let body = div()
        .flex()
        .flex_col()
        .gap_4()
        .child(welcome_brand_header(
            "Release Desk",
            "Local-first desktop manager for Git repositories and macOS app releases.",
            theme,
        ))
        .child(trust_badge_strip(theme))
        .child(
            div()
                .rounded(px(metrics::RADIUS_CARD))
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .overflow_hidden()
                .child(path_row(
                    "onboarding-path-library",
                    "Library Folder",
                    library_path,
                    home_ref,
                    Some(divider),
                    theme,
                ))
                .child(path_row(
                    "onboarding-path-applications",
                    "Applications Folder",
                    applications_path,
                    home_ref,
                    None,
                    theme,
                )),
        );

    let footer = div().flex().items_center().justify_end().child(
        Button::new("agree-continue-btn")
            .label("Get Started")
            .primary()
            .on_click(cx.listener(move |this, _, _, cx| on_agree(this, cx))),
    );

    welcome_window_shell("onboarding-window-sheet", body, footer, theme)
}

/// Renders the centered `440px` standalone window container with body and grounded footer bar.
pub(crate) fn welcome_window_shell(
    sheet_id: impl Into<ElementId>,
    body: impl IntoElement,
    footer: impl IntoElement,
    theme: &Theme,
) -> impl IntoElement {
    let is_dark = is_dark_theme(theme);
    let divider = row_divider_color(is_dark);
    let footer_bg = if is_dark {
        theme.muted
    } else {
        theme.muted.opacity(0.65)
    };

    let sheet = div()
        .w(px(WELCOME_WINDOW_W))
        .max_w_full()
        .rounded(px(metrics::RADIUS_MODAL))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(div().px_6().pt_6().pb_5().child(body))
        .child(
            div()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(divider)
                .bg(footer_bg)
                .child(footer),
        );

    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .p_6()
        .w_full()
        .h_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .child(animate_sheet_enter(sheet_id, sheet))
}

/// Renders the centered `56px` brand mark, title, and constrained 2-line tagline.
pub(crate) fn welcome_brand_header(title: &str, subtitle: &str, theme: &Theme) -> impl IntoElement {
    let is_dark = is_dark_theme(theme);

    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .text_center()
        .child(
            div()
                .w(px(BRAND_MARK_SIZE))
                .h(px(BRAND_MARK_SIZE))
                .rounded(px(BRAND_MARK_RADIUS))
                .bg(theme.primary)
                .border_1()
                .border_color(icon_ring_color(is_dark))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(
                    brand_logo()
                        .w(px(BRAND_LOGO_SIZE))
                        .h(px(BRAND_LOGO_SIZE))
                        .text_color(theme.primary_foreground),
                ),
        )
        .child(
            div()
                .mt_0p5()
                .text_size(px(19.))
                .font_semibold()
                .text_color(theme.foreground)
                .child(title.to_string()),
        )
        .child(
            div()
                .max_w(px(MAX_TAGLINE_W))
                .text_size(px(12.5))
                .line_height(px(17.5))
                .text_color(theme.muted_foreground)
                .child(subtitle.to_string()),
        )
}

/// Renders the compact 3-item horizontal trust strip.
pub(crate) fn trust_badge_strip(theme: &Theme) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_wrap()
        .gap_1p5()
        .child(status_pill(
            "Local-first",
            PillVariant::Success,
            true,
            theme,
        ))
        .child(neutral_trust_pill(
            keychain_label(),
            Some(
                lock_icon()
                    .w(px(10.))
                    .h(px(10.))
                    .text_color(theme.muted_foreground),
            ),
            theme,
        ))
        .child(neutral_trust_pill("Offline JSON", None, theme))
}

fn neutral_trust_pill(
    label: &str,
    icon: Option<crate::components::icons::UiIcon>,
    theme: &Theme,
) -> impl IntoElement {
    let mut pill = div()
        .h(px(19.))
        .px_2()
        .rounded_full()
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .flex()
        .items_center()
        .gap_1()
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_size(px(10.5))
        .font_medium()
        .font_features(tabular_nums())
        .text_color(theme.muted_foreground);

    if let Some(el) = icon {
        pill = pill.child(el);
    }

    pill.child(label.to_string())
}

fn path_row(
    id: impl Into<ElementId>,
    label: &str,
    raw_path: &str,
    home: Option<&Path>,
    bottom_border: Option<gpui_kit::Hsla>,
    theme: &Theme,
) -> impl IntoElement {
    let trimmed = raw_path.trim();
    let display = if trimmed.is_empty() {
        "Not set".to_string()
    } else {
        format_display_path(trimmed, home, PATH_DISPLAY_BUDGET)
    };
    let tooltip_text = if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    };

    let mut row = div()
        .id(id)
        .px_3p5()
        .py_2p5()
        .flex()
        .flex_col()
        .gap_0p5()
        .min_w_0();

    if let Some(border_color) = bottom_border {
        row = row.border_b_1().border_color(border_color);
    }

    row = row
        .child(
            div()
                .text_size(px(12.))
                .font_medium()
                .text_color(theme.foreground)
                .child(label.to_string()),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .child(display),
        );

    if let Some(full) = tooltip_text {
        row = row.tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx));
    }

    row
}

const fn keychain_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS Keychain"
    } else if cfg!(target_os = "windows") {
        "Credential Manager"
    } else {
        "OS Keychain"
    }
}

/// Shortens a leading `home` prefix to `~` and applies UTF-8-safe middle truncation
/// only when the resulting path exceeds `max_chars`.
pub(crate) fn format_display_path(raw: &str, home: Option<&Path>, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let path = Path::new(trimmed);
    let shortened = match home {
        Some(home_dir) if !home_dir.as_os_str().is_empty() => match path.strip_prefix(home_dir) {
            Ok(rest) => {
                let rest_str = rest.display().to_string();
                if rest_str.is_empty() {
                    "~".to_string()
                } else {
                    format!("~/{rest_str}")
                }
            }
            Err(_) => trimmed.to_string(),
        },
        _ => trimmed.to_string(),
    };

    middle_truncate_path(&shortened, max_chars)
}

fn middle_truncate_path(path: &str, max_chars: usize) -> String {
    let total = path.chars().count();
    if total <= max_chars || max_chars < 5 {
        return path.to_string();
    }

    let tail_keep = (max_chars - 1) * 3 / 5;
    let head_keep = (max_chars - 1) - tail_keep;
    let head: String = path.chars().take(head_keep).collect();
    let tail: String = path.chars().skip(total - tail_keep).collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_display_path_shortens_home_and_keeps_standard_paths_intact() {
        let home = Path::new("/Users/dev");
        assert_eq!(
            format_display_path(
                "/Users/dev/Library/Application Support/Release Desk",
                Some(home),
                PATH_DISPLAY_BUDGET,
            ),
            "~/Library/Application Support/Release Desk"
        );
        assert_eq!(
            format_display_path("/Users/dev/Applications", Some(home), PATH_DISPLAY_BUDGET),
            "~/Applications"
        );
        assert_eq!(
            format_display_path("/Users/dev", Some(home), PATH_DISPLAY_BUDGET),
            "~"
        );
        assert_eq!(
            format_display_path("/Users/dev2/Applications", Some(home), PATH_DISPLAY_BUDGET),
            "/Users/dev2/Applications"
        );
    }

    #[test]
    fn format_display_path_middle_truncates_long_paths_preserving_folder_name() {
        let long = "/Volumes/ExternalArchive/Developer/Workspaces/ReleaseDeskData/Library/Application Support/Release Desk";
        let out = format_display_path(long, None, 40);
        assert!(out.contains('…'));
        assert!(out.ends_with("Release Desk"));
        assert!(out.starts_with("/Volumes/"));
        assert_eq!(out.chars().count(), 40);
    }

    #[test]
    fn format_display_path_handles_empty_and_utf8_safely() {
        assert_eq!(format_display_path("   ", None, 20), "");
        let utf8 = "/Users/héllo/📁Projects/日本語のフォルダ/Release Desk";
        let out = format_display_path(utf8, None, 26);
        assert!(out.contains('…'));
        assert!(out.ends_with("Release Desk"));
        assert_eq!(out.chars().count(), 26);
    }

    #[test]
    fn keychain_label_is_non_empty() {
        assert!(!keychain_label().is_empty());
    }
}
