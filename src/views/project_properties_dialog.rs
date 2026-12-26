//! Modal tabbed Project Properties dialog (`520px` fixed).
//!
//! Replaces `Project Settings` as a duplicate sidebar page so users can inspect
//! or edit project settings without losing their active repository or scroll position.
//! Reuses shared row, chip, cache feedback, and animated toggle switch primitives from
//! [`crate::views::project_workspace::settings`].

use crate::components::icons::close_icon;
use crate::components::motion_button::Button;
use crate::controllers::git_controller::ProjectCacheStatus;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use crate::views::project_workspace::settings::{
    render_general_rows, render_maintenance_rows, row_divider_color, settings_row,
};
use crate::workspace::WorkspaceProject;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, black, div, px, white,
};

/// Active tab inside the modal Project Properties dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProjectPropertiesTab {
    #[default]
    General,
    Maintenance,
    DangerZone,
}

impl ProjectPropertiesTab {
    pub const ALL: [Self; 3] = [Self::General, Self::Maintenance, Self::DangerZone];

    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Maintenance => "Maintenance",
            Self::DangerZone => "Danger Zone",
        }
    }
}

pub(crate) struct ProjectPropertiesProps<'a> {
    pub project: &'a WorkspaceProject,
    pub tab: ProjectPropertiesTab,
    pub auto_refresh_stale_index: bool,
    pub cache_status: Option<&'a ProjectCacheStatus>,
}

pub(crate) struct ProjectPropertiesActions<T: 'static> {
    pub on_tab: fn(&mut T, ProjectPropertiesTab, &mut Context<T>),
    pub on_close: fn(&mut T, &mut Context<T>),
    pub on_edit: fn(&mut T, u128, &mut Window, &mut Context<T>),
    pub on_import: fn(&mut T, u128, &mut Window, &mut Context<T>),
    pub on_clear_cache: fn(&mut T, u128, &mut Context<T>),
    pub on_recreate_icons: fn(&mut T, u128, &mut Context<T>),
    pub on_toggle_stale_refresh: fn(&mut T, u128, &mut Context<T>),
    pub on_request_delete: fn(&mut T, u128, &mut Window, &mut Context<T>),
}

fn render_general_tab<T: 'static>(
    project: &WorkspaceProject,
    is_dark: bool,
    divider: gpui_kit::Hsla,
    on_edit: fn(&mut T, u128, &mut Window, &mut Context<T>),
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let pid = project.id;

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .rounded(px(metrics::RADIUS_CARD))
                .border_1()
                .border_color(theme.border)
                .bg(theme.secondary)
                .overflow_hidden()
                .child(render_general_rows(
                    project,
                    "props-project-folder",
                    is_dark,
                    divider,
                    cx,
                )),
        )
        .child(
            div().flex().child(
                Button::new("props-edit-project")
                    .label("Edit Provider & Folder…")
                    .compact()
                    .on_click(
                        cx.listener(move |this, _, window, cx| on_edit(this, pid, window, cx)),
                    ),
            ),
        )
}

fn render_maintenance_tab<T: 'static>(
    props: &ProjectPropertiesProps<'_>,
    actions: &ProjectPropertiesActions<T>,
    divider: gpui_kit::Hsla,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let pid = props.project.id;
    let on_import = actions.on_import;
    let on_clear_cache = actions.on_clear_cache;
    let on_recreate_icons = actions.on_recreate_icons;
    let on_toggle_stale_refresh = actions.on_toggle_stale_refresh;

    div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .overflow_hidden()
        .child(render_maintenance_rows(
            pid,
            props.auto_refresh_stale_index,
            props.cache_status,
            divider,
            "props-import-repos",
            "props-clear-cache",
            "props-recreate-icons",
            "props-toggle-stale-refresh",
            move |this, window, cx| on_import(this, pid, window, cx),
            move |this, cx| on_clear_cache(this, pid, cx),
            move |this, cx| on_recreate_icons(this, pid, cx),
            move |this, cx| on_toggle_stale_refresh(this, pid, cx),
            cx,
        ))
}

fn render_danger_tab<T: 'static>(
    project_id: u128,
    is_dark: bool,
    on_request_delete: fn(&mut T, u128, &mut Window, &mut Context<T>),
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let border = theme.danger.opacity(if is_dark { 0.34 } else { 0.30 });

    div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(border)
        .bg(theme.secondary)
        .overflow_hidden()
        .child(settings_row(
            "Delete project",
            "Removes from Release Desk. Files stay on disk.",
            border,
            true,
            Button::new("props-delete-project")
                .label("Delete…")
                .danger()
                .outline()
                .compact()
                .tooltip("Opens confirmation dialog before removing this project")
                .on_click(cx.listener(move |this, _, window, cx| {
                    on_request_delete(this, project_id, window, cx)
                })),
            cx,
        ))
}

pub(crate) fn render_project_properties_dialog<T: 'static>(
    props: ProjectPropertiesProps<'_>,
    actions: ProjectPropertiesActions<T>,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let chrome_divider = if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.09)
    };
    let divider = row_divider_color(is_dark);
    let on_tab = actions.on_tab;
    let on_close = actions.on_close;

    let mut tabs_row = div()
        .flex()
        .items_center()
        .gap_1()
        .px_4()
        .bg(theme.muted)
        .border_b_1()
        .border_color(chrome_divider)
        .flex_shrink_0();

    for tab in ProjectPropertiesTab::ALL {
        let active = props.tab == tab;
        tabs_row = tabs_row.child(
            div()
                .id(format!("props-tab-{tab:?}"))
                .cursor_pointer()
                .px_3()
                .py_2()
                .text_size(px(12.))
                .font_medium()
                .text_color(if active {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .border_b_2()
                .border_color(if active {
                    theme.primary
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(|s| s.text_color(theme.foreground))
                .on_click(cx.listener(move |this, _, _, cx| on_tab(this, tab, cx)))
                .child(tab.label()),
        );
    }

    let body = match props.tab {
        ProjectPropertiesTab::General => {
            render_general_tab(props.project, is_dark, divider, actions.on_edit, cx)
                .into_any_element()
        }
        ProjectPropertiesTab::Maintenance => {
            render_maintenance_tab(&props, &actions, divider, cx).into_any_element()
        }
        ProjectPropertiesTab::DangerZone => {
            render_danger_tab(props.project.id, is_dark, actions.on_request_delete, cx)
                .into_any_element()
        }
    };

    let sheet = div()
        .occlude()
        .relative()
        .w(px(520.))
        .max_w_full()
        .max_h(px(560.))
        .rounded(px(metrics::RADIUS_MODAL))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .h(px(38.))
                .px_3p5()
                .bg(theme.muted)
                .border_b_1()
                .border_color(chrome_divider)
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .flex_shrink_0()
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_size(px(12.5))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child(format!("{} — Properties", props.project.name)),
                )
                .child(
                    Button::new("close-project-properties")
                        .icon(close_icon().w(px(12.)).h(px(12.)))
                        .ghost()
                        .compact()
                        .tooltip("Close Properties (Esc)")
                        .on_click(cx.listener(move |this, _, _, cx| on_close(this, cx))),
                ),
        )
        .child(tabs_row)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .p_4()
                .child(body),
        )
        .child(
            div()
                .px_4()
                .py_2p5()
                .border_t_1()
                .border_color(chrome_divider)
                .bg(theme.muted)
                .flex()
                .items_center()
                .justify_end()
                .flex_shrink_0()
                .child(
                    Button::new("done-project-properties")
                        .label("Done")
                        .primary()
                        .compact()
                        .on_click(cx.listener(move |this, _, _, cx| on_close(this, cx))),
                ),
        );

    div()
        .occlude()
        .id("project-properties-backdrop")
        .absolute()
        .inset_0()
        .bg(modal_scrim_color(is_dark))
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| on_close(this, cx)))
        .child(animate_sheet_enter("project-properties-sheet", sheet))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::project_workspace::settings::disk_layout_label;
    use release_desk_core::project::DiskLayout;

    #[test]
    fn properties_tabs_cover_general_maintenance_and_danger_zone() {
        let labels: Vec<&str> = ProjectPropertiesTab::ALL
            .into_iter()
            .map(ProjectPropertiesTab::label)
            .collect();
        assert_eq!(labels, vec!["General", "Maintenance", "Danger Zone"]);
        assert_eq!(disk_layout_label(DiskLayout::Flat), "Flat");
        assert_eq!(disk_layout_label(DiskLayout::Grouped), "Grouped");
    }
}
