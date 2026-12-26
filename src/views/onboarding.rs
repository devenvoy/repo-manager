//! Compact standalone first-run welcome sheet.

use crate::components::icons::brand_logo;
use crate::components::motion_button::Button;
use crate::styles::theme::metrics;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div, px};

pub fn render_onboarding<T: 'static>(
    library_path: &str,
    applications_path: &str,
    cx: &Context<T>,
    on_agree: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .p_6()
        .w_full()
        .h_full()
        .child(
            div()
                .w(px(440.))
                .max_w_full()
                .p_6()
                .rounded(px(metrics::RADIUS_MODAL))
                .bg(theme.secondary)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .text_center()
                        .child(
                            div()
                                .w(px(44.))
                                .h(px(44.))
                                .rounded(px(10.))
                                .bg(theme.primary)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    brand_logo()
                                        .w(px(22.))
                                        .h(px(22.))
                                        .text_color(theme.primary_foreground),
                                ),
                        )
                        .child(div().text_size(px(20.)).font_semibold().child("Release Desk"))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(theme.muted_foreground)
                                .child("Manage Git repositories and local macOS app releases without leaving your machine."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_wrap()
                        .gap_2()
                        .child(trust_pill("Local-first", theme))
                        .child(trust_pill("macOS Keychain", theme))
                        .child(trust_pill("Offline JSON", theme)),
                )
                .child(
                    div()
                        .rounded(px(metrics::RADIUS_CARD))
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.background)
                        .overflow_hidden()
                        .child(path_row("Library", library_path, theme))
                        .child(path_row("Applications", applications_path, theme)),
                )
                .child(
                    div().flex().justify_end().child(
                        Button::new("agree-continue-btn")
                            .label("Get Started")
                            .primary()
                            .on_click(cx.listener(move |this, _, _, cx| on_agree(this, cx))),
                    ),
                ),
        )
}

fn trust_pill(label: &str, theme: &gpui_kit::component::Theme) -> impl IntoElement {
    div()
        .px_2()
        .py_0p5()
        .rounded_full()
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .text_size(px(10.5))
        .font_medium()
        .text_color(theme.muted_foreground)
        .child(label.to_string())
}

fn path_row(label: &str, path: &str, theme: &gpui_kit::component::Theme) -> impl IntoElement {
    div()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(theme.border.opacity(0.65))
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_size(px(11.5))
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
                .text_size(px(11.))
                .text_color(theme.foreground)
                .child(path.to_string()),
        )
}
