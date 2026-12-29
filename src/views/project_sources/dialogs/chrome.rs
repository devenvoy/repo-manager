//! Shared modal chrome, surface helpers, and loading dialog for Project Sources.

use super::super::avatar::profile_image_sized;
use crate::components::icons::{close_icon, shield_icon};
use crate::components::motion_button::Button;
use crate::styles::motion::{StyledExtMarker, animate_sheet_enter};
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use crate::workspace_sources::WorkspaceSource;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Theme};
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Styled as _, Window, black, div, px, white,
};

pub(super) const SHEET_W: f32 = 680.;
pub(super) const ROW_ICON_SIZE: f32 = 22.;

pub(super) fn subtle_divider(theme: &Theme) -> Hsla {
    if is_dark_theme(theme) {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    }
}

pub(super) fn row_hover_bg(theme: &Theme) -> Hsla {
    if is_dark_theme(theme) {
        white().opacity(0.04)
    } else {
        black().opacity(0.03)
    }
}

pub(super) fn row_selected_bg(theme: &Theme) -> Hsla {
    if is_dark_theme(theme) {
        white().opacity(0.035)
    } else {
        black().opacity(0.035)
    }
}

/// Base modal container enforcing rounded chrome, shadow, propagation guard, and flex column layout.
pub(super) fn dialog_sheet_shell(width: f32, border_color: Hsla, theme: &Theme) -> Div {
    div()
        .occlude()
        .relative()
        .w(px(width))
        .max_w_full()
        .rounded(px(metrics::RADIUS_MODAL))
        .border_1()
        .border_color(border_color)
        .bg(theme.secondary)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

pub(super) fn modal_scrim<E: IntoElement + StyledExtMarker>(
    is_dark: bool,
    anim_id: &'static str,
    content: E,
) -> AnyElement {
    div()
        .occlude()
        .absolute()
        .inset_0()
        .bg(modal_scrim_color(is_dark))
        .flex()
        .items_center()
        .justify_center()
        .p_5()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(animate_sheet_enter(anim_id, content))
        .into_any_element()
}

pub(super) fn dialog_titlebar(
    title: impl Into<String>,
    theme: &Theme,
    close_id: impl Into<ElementId>,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .h(px(38.))
        .px_3p5()
        .flex_shrink_0()
        .border_b_1()
        .border_color(subtle_divider(theme))
        .bg(theme.muted)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.5))
                .font_semibold()
                .text_color(theme.foreground)
                .truncate()
                .child(title.into()),
        )
        .child(
            Button::new(close_id.into())
                .icon(close_icon().w(px(14.)).h(px(14.)))
                .compact()
                .ghost()
                .tooltip("Close (Esc)")
                .on_click(move |_, window, cx| on_close(window, cx)),
        )
}

pub(super) fn dialog_footer_bar(theme: &Theme) -> Div {
    div()
        .px_4()
        .py_2p5()
        .flex_shrink_0()
        .border_t_1()
        .border_color(subtle_divider(theme))
        .bg(theme.muted)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
}

pub(super) fn safety_banner(text: String, theme: &Theme) -> impl IntoElement {
    let bg = if is_dark_theme(theme) {
        white().opacity(0.03)
    } else {
        black().opacity(0.028)
    };
    div()
        .px_3()
        .py_2()
        .rounded(px(metrics::RADIUS_CONTROL))
        .border_1()
        .border_color(subtle_divider(theme))
        .bg(bg)
        .flex()
        .items_center()
        .gap_2()
        .flex_shrink_0()
        .child(
            shield_icon()
                .w(px(13.))
                .h(px(13.))
                .text_color(theme.success),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(11.5))
                .text_color(theme.muted_foreground)
                .child(text),
        )
}

pub(super) fn render_loading_dialog<T: 'static>(
    source: Option<&WorkspaceSource>,
    title: impl Into<String>,
    detail: impl Into<String>,
    cancel_id: &'static str,
    anim_id: &'static str,
    cx: &Context<T>,
    on_cancel: impl Fn(&mut T, &mut Context<T>) + 'static,
) -> AnyElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);

    let mut top = div().flex().items_center().gap_3();
    if let Some(source) = source {
        top = top.child(profile_image_sized(source, 34., cx));
    }
    top = top.child(
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall().color(theme.foreground))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .font_semibold()
                            .text_color(theme.foreground)
                            .truncate()
                            .child(title.into()),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(theme.muted_foreground)
                    .child(detail.into()),
            ),
    );

    let sheet = dialog_sheet_shell(400., theme.border, theme)
        .child(div().p_5().child(top))
        .child(
            dialog_footer_bar(theme).justify_end().child(
                Button::new(cancel_id)
                    .label("Cancel")
                    .compact()
                    .outline()
                    .on_click(cx.listener(move |this, _, _, cx| on_cancel(this, cx))),
            ),
        );

    modal_scrim(is_dark, anim_id, sheet)
}
