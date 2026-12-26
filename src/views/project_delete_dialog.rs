//! Native `NSAlert`-style confirmation dialog for removing a project.
//!
//! Prevents accidental double-clicks by requiring explicit modal confirmation
//! and typing the exact project name before enabling removal.

use crate::components::icons::alert_circle_icon;
use crate::components::motion_button::Button;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, modal_scrim_color};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

pub(crate) fn render_project_delete_dialog<T: 'static>(
    project_name: &str,
    input: &Entity<InputState>,
    cx: &Context<T>,
    on_cancel: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_confirm: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let typed = input.read(cx).value();
    let matches = typed.trim() == project_name.trim();

    let sheet = div()
        .occlude()
        .relative()
        .w(px(400.))
        .max_w_full()
        .rounded(px(12.))
        .border_1()
        .border_color(cx.theme().danger.opacity(0.42))
        .bg(cx.theme().secondary)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_3()
                        .child(
                            div()
                                .w(px(34.))
                                .h(px(34.))
                                .rounded_full()
                                .bg(cx.theme().danger.opacity(0.12))
                                .border_1()
                                .border_color(cx.theme().danger.opacity(0.30))
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .child(
                                    alert_circle_icon()
                                        .w(px(18.))
                                        .h(px(18.))
                                        .text_color(cx.theme().danger),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .child(format!("Remove \"{project_name}\"?")),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .line_height(px(17.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(
                                            "This removes the project from Release Desk. Your local folder and cloned repositories stay completely untouched.",
                                        ),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Type \"{project_name}\" to confirm:")),
                        )
                        .child(Input::new(input)),
                ),
        )
        .child(
            div()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().muted)
                .flex()
                .items_center()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("cancel-project-delete")
                        .label("Cancel")
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| on_cancel(this, cx))),
                )
                .child(
                    Button::new("confirm-project-delete")
                        .label("Remove Project")
                        .danger()
                        .disabled(!matches)
                        .on_click(cx.listener(move |this, _, _, cx| on_confirm(this, cx))),
                ),
        );

    div()
        .occlude()
        .id("project-delete-backdrop")
        .absolute()
        .inset_0()
        .bg(modal_scrim_color(is_dark))
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| on_cancel(this, cx)))
        .child(animate_sheet_enter("project-delete-sheet", sheet))
}
