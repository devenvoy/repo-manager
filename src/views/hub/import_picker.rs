//! Compact modal sheet letting the user pick which project folder to scan for local repos.

use super::HubProjectHealth;
use super::cards::project_icon_tile;
use super::model::{build_project_card, current_unix_secs};
use crate::components::icons::{chevron_right_icon, close_icon};
use crate::components::motion_button::Button;
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use crate::workspace::WorkspaceProject;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, black, div, px, white,
};
use std::collections::HashMap;

/// Renders a centered `420px` modal picker when `Import…` is clicked on the Hub with 2+ projects.
pub fn render_import_project_picker<
    T: 'static,
    FSelect: Fn(u128, &mut T, &mut gpui_kit::Window, &mut Context<T>) + Copy + 'static,
    FCancel: Fn(&mut T, &mut Context<T>) + Copy + 'static,
>(
    projects: &[WorkspaceProject],
    healths: &HashMap<u128, HubProjectHealth>,
    cx: &Context<T>,
    on_select: FSelect,
    on_cancel: FCancel,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider = if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.09)
    };
    let hover_bg = if is_dark {
        white().opacity(0.05)
    } else {
        black().opacity(0.045)
    };
    let pressed_bg = if is_dark {
        white().opacity(0.09)
    } else {
        black().opacity(0.08)
    };
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let now_unix = current_unix_secs();

    let mut list = div().flex().flex_col();
    let last_idx = projects.len().saturating_sub(1);
    for (idx, project) in projects.iter().enumerate() {
        let card = build_project_card(project, healths.get(&project.id), home.as_deref(), now_unix);
        let pid = card.id;
        let mut row = div()
            .id(format!("hub-import-pick-{pid}"))
            .cursor_pointer()
            .px_4()
            .py_2p5()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(pressed_bg))
            .on_click(cx.listener(move |this, _, window, cx| on_select(pid, this, window, cx)));

        if idx < last_idx {
            row = row.border_b_1().border_color(divider);
        }

        row = row
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .flex_1()
                    .min_w_0()
                    .child(project_icon_tile(&card, theme, is_dark))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .truncate()
                                    .child(card.name),
                            )
                            .child(
                                div()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_size(px(11.))
                                    .text_color(theme.muted_foreground)
                                    .truncate()
                                    .child(card.short_path),
                            ),
                    ),
            )
            .child(
                chevron_right_icon()
                    .w(px(13.))
                    .h(px(13.))
                    .text_color(theme.muted_foreground.opacity(0.75)),
            );

        list = list.child(row);
    }

    div()
        .id("hub-import-picker-scrim")
        .absolute()
        .inset_0()
        .occlude()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .bg(modal_scrim_color(is_dark))
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .on_click(cx.listener(move |this, _, _, cx| on_cancel(this, cx)))
        .child(
            div()
                .id("hub-import-picker-dialog")
                .w(px(420.))
                .max_w_full()
                .occlude()
                .on_click(|_, _, cx| cx.stop_propagation())
                .rounded(px(metrics::RADIUS_MODAL))
                .border_1()
                .border_color(theme.border)
                .bg(theme.secondary)
                .shadow_lg()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px_4()
                        .py_3()
                        .border_b_1()
                        .border_color(divider)
                        .bg(theme.muted.opacity(0.45))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child("Import Local Repositories"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme.muted_foreground)
                                        .child("Choose which project folder to scan."),
                                ),
                        )
                        .child(
                            Button::new("hub-import-picker-close")
                                .icon(close_icon())
                                .ghost()
                                .tooltip("Close")
                                .on_click(cx.listener(move |this, _, _, cx| on_cancel(this, cx))),
                        ),
                )
                .child(div().max_h(px(320.)).overflow_y_scrollbar().child(list))
                .child(
                    div()
                        .px_4()
                        .py_2p5()
                        .border_t_1()
                        .border_color(divider)
                        .bg(theme.muted.opacity(0.35))
                        .flex()
                        .justify_end()
                        .child(
                            Button::new("hub-import-picker-cancel")
                                .label("Cancel")
                                .outline()
                                .on_click(cx.listener(move |this, _, _, cx| on_cancel(this, cx))),
                        ),
                ),
        )
}
