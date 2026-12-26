//! Compact status pills, metadata chips, and native checkbox primitives.

use crate::colors::rgb;
use crate::components::icons::{branch_icon, check_icon, globe_icon, lock_icon};
use crate::icon_catalog::{Language, LanguageColor, language_icon_for_name};
use crate::styles::CssExt as _;
use crate::styles::theme::is_dark_theme;
use gpui_kit::component::Theme;
use gpui_kit::{FontFeatures, IntoElement, ParentElement as _, Styled as _, black, div, px};
use std::sync::Arc;

/// Returns OpenType tabular-numerals (`tnum`) so versions and counts never jitter horizontally.
pub(crate) fn tabular_nums() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_string(), 1)]))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PillVariant {
    Primary,
    Success,
    Warning,
    Danger,
    Neutral,
}

pub fn status_pill(
    text: &str,
    variant: PillVariant,
    show_check: bool,
    theme: &Theme,
) -> impl IntoElement {
    let mut pill = match variant {
        PillVariant::Primary => div().css_pill_primary(theme),
        PillVariant::Success => div().css_pill_success(theme),
        PillVariant::Warning => div().css_pill_warning(theme),
        PillVariant::Danger => div().css_pill_danger(theme),
        PillVariant::Neutral => div().css_pill_neutral(theme),
    }
    .h(px(19.))
    .flex()
    .items_center()
    .flex_shrink_0()
    .whitespace_nowrap()
    .font_features(tabular_nums())
    .gap_1();

    if show_check {
        pill = pill.child(check_icon().w(px(11.)).h(px(11.)).flex_shrink_0());
    }

    pill.child(text.to_string())
}

pub fn version_pill(version: &str, theme: &Theme) -> impl IntoElement {
    div()
        .css_pill_neutral(theme)
        .h(px(19.))
        .flex()
        .items_center()
        .flex_shrink_0()
        .whitespace_nowrap()
        .font_features(tabular_nums())
        .child(version.to_string())
}

pub fn branch_chip(branch: &str, theme: &Theme) -> impl IntoElement {
    div()
        .css_chip(theme)
        .flex()
        .items_center()
        .whitespace_nowrap()
        .gap_1p5()
        .child(
            branch_icon()
                .w(px(11.))
                .h(px(11.))
                .text_color(theme.muted_foreground),
        )
        .child(if branch.is_empty() { "main" } else { branch }.to_string())
}

pub fn visibility_chip(is_private: bool, theme: &Theme) -> impl IntoElement {
    let icon = if is_private {
        lock_icon().w(px(11.)).h(px(11.))
    } else {
        globe_icon().w(px(11.)).h(px(11.))
    };

    div()
        .css_chip(theme)
        .flex()
        .items_center()
        .whitespace_nowrap()
        .gap_1p5()
        .child(icon.text_color(theme.muted_foreground))
        .child(if is_private { "Private" } else { "Public" }.to_string())
}

pub fn language_chip(language: &str, theme: &Theme) -> impl IntoElement {
    let language_color = rgb(Language::from_name(language)
        .map_or(LanguageColor::Unknown, Language::color)
        .rgb());

    div()
        .css_chip(theme)
        .flex()
        .items_center()
        .whitespace_nowrap()
        .gap_1p5()
        .child(
            div()
                .w(px(6.))
                .h(px(6.))
                .rounded_full()
                .bg(language_color)
                .flex_shrink_0(),
        )
        .child(
            language_icon_for_name(language)
                .w(px(12.))
                .h(px(12.))
                .flex_shrink_0(),
        )
        .child(language.to_string())
}

pub fn checkbox(checked: bool, theme: &Theme) -> impl IntoElement {
    let is_dark = is_dark_theme(theme);
    let (bg, border) = if checked {
        (theme.primary, theme.primary)
    } else if is_dark {
        (black().opacity(0.28), theme.foreground.opacity(0.30))
    } else {
        (theme.secondary, theme.foreground.opacity(0.32))
    };

    let mut box_el = div()
        .w(px(15.))
        .h(px(15.))
        .rounded(px(4.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0();

    if checked {
        box_el = box_el.child(
            check_icon()
                .w(px(10.))
                .h(px(10.))
                .text_color(theme.primary_foreground),
        );
    }

    box_el
}

#[cfg(test)]
mod tests {
    use super::tabular_nums;

    #[test]
    fn tabular_nums_enables_tnum_feature() {
        let features = tabular_nums();
        assert_eq!(features.tag_value_list(), &[("tnum".to_string(), 1)]);
    }
}
