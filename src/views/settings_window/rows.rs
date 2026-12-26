//! Shared grouped settings card and row primitives for Settings utility tabs and legacy view.

use crate::styles::theme::{is_dark_theme, metrics};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    Context, Div, Hsla, IntoElement, ParentElement as _, Styled as _, black, div, px, white,
};

/// Subtle horizontal hairline separating rows inside a grouped settings card.
pub(crate) fn divider_color(is_dark: bool) -> Hsla {
    if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.09)
    }
}

/// Rounded bordered surface wrapping a group of setting rows.
pub(crate) fn settings_card<T: 'static>(cx: &Context<T>) -> Div {
    div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .overflow_hidden()
}

/// Optional muted section header placed at the top of a [`settings_card`].
pub(crate) fn settings_card_header<T: 'static>(
    title: &'static str,
    cx: &Context<T>,
) -> impl IntoElement {
    let divider = divider_color(is_dark_theme(cx.theme()));
    div()
        .px_3p5()
        .py_2()
        .border_b_1()
        .border_color(divider)
        .bg(cx.theme().muted.opacity(0.55))
        .text_size(px(11.))
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(title)
}

/// Two-column interactive setting row (label + description left, control right).
pub(crate) fn setting_row<T: 'static>(
    title: &'static str,
    subtitle: &'static str,
    divider: Option<Hsla>,
    control: impl IntoElement,
    cx: &Context<T>,
) -> Div {
    let mut row = div()
        .px_3p5()
        .py_3()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().text_size(px(12.5)).font_semibold().child(title))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(cx.theme().muted_foreground)
                        .child(subtitle),
                ),
        )
        .child(div().flex_shrink_0().child(control));

    if let Some(border) = divider {
        row = row.border_b_1().border_color(border);
    }
    row
}

/// Read-only key/value metadata row with truncating right-hand path or badge.
pub(crate) fn setting_info_row<T: 'static>(
    title: &'static str,
    subtitle: Option<&'static str>,
    divider: Option<Hsla>,
    value: impl IntoElement,
    cx: &Context<T>,
) -> Div {
    let mut left = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap_0p5()
        .child(div().text_size(px(12.5)).font_semibold().child(title));
    if let Some(sub) = subtitle {
        left = left.child(
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().muted_foreground)
                .child(sub),
        );
    }

    let mut row = div()
        .px_3p5()
        .py_3()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(left)
        .child(div().min_w_0().flex().justify_end().child(value));

    if let Some(border) = divider {
        row = row.border_b_1().border_color(border);
    }
    row
}
