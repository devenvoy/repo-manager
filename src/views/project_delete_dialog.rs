//! Native `NSAlert` / `TaskDialog`-style confirmation dialog for removing a project.
//!
//! Prevents accidental clicks and double-clicks by presenting a separate modal
//! alert, keeping `Cancel` as the safe default, clearly stating that local
//! files remain untouched on disk, and requiring the exact project name before
//! enabling removal.

use crate::components::icons::{alert_circle_icon, check_icon, folder_icon};
use crate::components::motion_button::Button;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

/// Click debounce matching other destructive confirmation dialogs.
const DELETE_PROJECT_DEBOUNCE_MS: u64 = 350;

/// Returns `true` only when `typed` matches a non-empty `project_name` exactly
/// after trimming surrounding whitespace.
pub(crate) fn delete_name_matches(typed: &str, project_name: &str) -> bool {
    let expected = project_name.trim();
    !expected.is_empty() && typed.trim() == expected
}

/// Borrowed state rendered by [`render_project_delete_dialog`].
pub(crate) struct ProjectDeleteDialogProps<'a> {
    pub project_name: &'a str,
    pub directory: &'a str,
    pub input: &'a Entity<InputState>,
    pub save_error: Option<&'a str>,
}

pub(crate) fn render_project_delete_dialog<T: 'static>(
    props: ProjectDeleteDialogProps<'_>,
    cx: &Context<T>,
    on_cancel: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    on_confirm: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let typed = props.input.read(cx).value();
    let matches = delete_name_matches(&typed, props.project_name);
    let border_tint = theme.danger.opacity(if is_dark { 0.30 } else { 0.28 });

    let mut body = div()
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
                        .bg(theme.danger.opacity(0.10))
                        .border_1()
                        .border_color(theme.danger.opacity(0.24))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(
                            alert_circle_icon()
                                .w(px(18.))
                                .h(px(18.))
                                .text_color(theme.danger),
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
                                .min_w_0()
                                .text_size(px(14.))
                                .font_semibold()
                                .text_color(theme.foreground)
                                .child(format!("Remove \"{}\"?", props.project_name)),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(17.))
                                .text_color(theme.muted_foreground)
                                .child(
                                    "Removes this project from Release Desk and clears its cached status. Your local folder and cloned repositories stay untouched.",
                                ),
                        ),
                ),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .rounded(px(metrics::RADIUS_CONTROL))
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .flex()
                .items_center()
                .gap_2p5()
                .child(
                    folder_icon()
                        .w(px(14.))
                        .h(px(14.))
                        .flex_shrink_0()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_semibold()
                                .text_color(theme.muted_foreground)
                                .child("Kept on disk"),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .text_size(px(11.5))
                                .text_color(theme.foreground)
                                .child(props.directory.to_string()),
                        ),
                ),
        );

    let mut prompt_row = div().flex().items_center().justify_between().gap_2().child(
        div()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .text_size(px(11.5))
            .text_color(theme.muted_foreground)
            .child(format!("Type \"{}\" to confirm:", props.project_name)),
    );
    if matches {
        prompt_row = prompt_row.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .text_size(px(11.))
                .font_medium()
                .text_color(theme.muted_foreground)
                .child(check_icon().w(px(12.)).h(px(12.)).text_color(theme.success))
                .child("Matches"),
        );
    }

    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(prompt_row)
            .child(Input::new(props.input)),
    );

    if let Some(error) = props.save_error {
        body = body.child(
            div()
                .px_3()
                .py_2()
                .rounded(px(metrics::RADIUS_CONTROL))
                .border_1()
                .border_color(theme.danger.opacity(0.24))
                .bg(theme.danger.opacity(0.08))
                .flex()
                .items_start()
                .gap_2()
                .child(
                    alert_circle_icon()
                        .w(px(14.))
                        .h(px(14.))
                        .flex_shrink_0()
                        .mt(px(1.))
                        .text_color(theme.danger),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(11.5))
                        .line_height(px(16.))
                        .text_color(theme.danger)
                        .child(format!("Could not remove project: {error}")),
                ),
        );
    }

    let sheet = div()
        .occlude()
        .id("project-delete-dialog-card")
        .relative()
        .w(px(408.))
        .max_w_full()
        .rounded(px(metrics::RADIUS_MODAL))
        .border_1()
        .border_color(border_tint)
        .bg(theme.secondary)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(body)
        .child(
            div()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(theme.border)
                .bg(theme.muted)
                .flex()
                .items_center()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("cancel-project-delete")
                        .label("Cancel")
                        .compact()
                        .tooltip("Cancel and keep this project (Esc)")
                        .on_click(
                            cx.listener(move |this, _, window, cx| on_cancel(this, window, cx)),
                        ),
                )
                .child(
                    Button::new("confirm-project-delete")
                        .label("Remove Project")
                        .compact()
                        .danger()
                        .disabled(!matches)
                        .debounce_ms(DELETE_PROJECT_DEBOUNCE_MS)
                        .tooltip(if matches {
                            "Remove this project from Release Desk (local files stay untouched)"
                        } else {
                            "Type the exact project name above to enable removal"
                        })
                        .on_click(
                            cx.listener(move |this, _, window, cx| on_confirm(this, window, cx)),
                        ),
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
        .on_click(cx.listener(move |this, _, window, cx| on_cancel(this, window, cx)))
        .child(animate_sheet_enter("project-delete-sheet", sheet))
}

#[cfg(test)]
mod tests {
    use super::delete_name_matches;

    #[test]
    fn matches_exact_trimmed_project_name_only() {
        assert!(delete_name_matches("Release Desk", "Release Desk"));
        assert!(delete_name_matches("  Release Desk  ", "Release Desk"));
        assert!(delete_name_matches("Release Desk", "  Release Desk "));

        assert!(!delete_name_matches("release desk", "Release Desk"));
        assert!(!delete_name_matches("Release", "Release Desk"));
        assert!(!delete_name_matches("Release Desk 2", "Release Desk"));
        assert!(!delete_name_matches("", "Release Desk"));
        assert!(!delete_name_matches("   ", "Release Desk"));
    }

    #[test]
    fn empty_or_whitespace_project_name_never_matches() {
        assert!(!delete_name_matches("", ""));
        assert!(!delete_name_matches("   ", ""));
        assert!(!delete_name_matches("", "   "));
        assert!(!delete_name_matches("   ", "   "));
    }
}
