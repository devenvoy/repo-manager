//! Compact flat card and grouped property row primitives.

use crate::components::badge::tabular_nums;
use crate::styles::CssExt as _;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::Theme;
use gpui_kit::{AnyElement, IntoElement, ParentElement as _, Styled as _, div, px};

pub fn summary_stat_card(label: &str, count: usize, theme: &Theme) -> impl IntoElement {
    div()
        .css_card(theme)
        .flex_1()
        .min_w(px(140.))
        .p_3()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_size(px(18.))
                .font_semibold()
                .font_features(tabular_nums())
                .text_color(theme.foreground)
                .child(count.to_string()),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(theme.muted_foreground)
                .child(label.to_string()),
        )
}

pub fn property_row(label: &str, value: &str, theme: &Theme) -> impl IntoElement {
    div()
        .css_prop_row(theme)
        .gap_4()
        .child(
            div()
                .text_size(px(12.5))
                .font_medium()
                .text_color(theme.muted_foreground)
                .flex_shrink_0()
                .child(label.to_string()),
        )
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_size(px(12.))
                .font_medium()
                .text_color(theme.foreground)
                .child(value.to_string()),
        )
}

pub fn section_header(
    eyebrow: &str,
    heading: &str,
    subtitle: &str,
    actions: Option<AnyElement>,
    theme: &Theme,
) -> impl IntoElement {
    let mut text_col = div().flex().flex_col().flex_1().min_w_0().gap_0p5();
    if !eyebrow.is_empty() {
        text_col = text_col.child(div().css_section_eyebrow(theme).child(eyebrow.to_string()));
    }
    text_col = text_col.child(
        div()
            .css_heading_title()
            .text_color(theme.foreground)
            .child(heading.to_string()),
    );
    if !subtitle.is_empty() {
        text_col = text_col.child(div().css_body_muted(theme).child(subtitle.to_string()));
    }

    let mut header = div()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_3()
        .child(text_col);

    if let Some(act) = actions {
        header = header.child(act);
    }

    header
}
