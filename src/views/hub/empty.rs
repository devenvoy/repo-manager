//! Calm, helpful empty state shown when no projects have been created yet.

use crate::components::icons::{folder_icon, plus_icon};
use crate::components::motion_button::Button;
use crate::styles::theme::{icon_ring_color, is_dark_theme, metrics};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::{App, IntoElement, ParentElement as _, Styled as _, Window, div, px};

/// Renders a bounded, centered empty state guiding first-time users into project setup.
pub(super) fn render_empty_hub(
    on_new: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);

    div()
        .w_full()
        .max_w(px(560.))
        .p_7()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .flex()
        .flex_col()
        .items_center()
        .gap_4()
        .child(
            div()
                .relative()
                .w(px(44.))
                .h(px(44.))
                .rounded(px(10.))
                .bg(theme.background)
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme.foreground.opacity(0.85))
                .child(folder_icon().w(px(20.)).h(px(20.)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(icon_ring_color(is_dark)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1p5()
                .text_center()
                .child(
                    div()
                        .text_size(px(16.))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child("No projects yet"),
                )
                .child(
                    div()
                        .max_w(px(420.))
                        .text_size(px(12.5))
                        .text_color(theme.muted_foreground)
                        .child(
                            "A project binds a local folder to a Git host so you can track repositories, pull updates, and install published releases from one place.",
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .pt_1()
                .pb_1()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap_2()
                .child(step_chip("1", "Choose local folder", theme))
                .child(step_chip("2", "Connect Git host", theme))
                .child(step_chip("3", "Track repos & releases", theme)),
        )
        .child(
            Button::new("hub-empty-create-project")
                .icon(plus_icon())
                .label("Create Project…")
                .primary()
                .on_click(move |_, window, cx| on_new(window, cx)),
        )
}

fn step_chip(num: &str, label: &str, theme: &gpui_kit::component::Theme) -> impl IntoElement {
    div()
        .px_2p5()
        .py_1()
        .rounded_full()
        .border_1()
        .border_color(theme.border.opacity(0.85))
        .bg(theme.background)
        .flex()
        .items_center()
        .gap_1p5()
        .text_size(px(11.))
        .font_medium()
        .text_color(theme.muted_foreground)
        .child(
            div()
                .text_size(px(10.5))
                .font_semibold()
                .text_color(theme.foreground)
                .child(num.to_string()),
        )
        .child(label.to_string())
}
