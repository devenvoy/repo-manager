//! Modal tabbed Project Properties dialog (`520px` fixed).
//!
//! Replaces `Project Settings` as a duplicate sidebar page so users can inspect
//! or edit project settings without losing their active repository or scroll position.

use crate::components::card::property_row;
use crate::components::icons::close_icon;
use crate::components::motion_button::Button;
use crate::controllers::git_controller::ProjectCacheStatus;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use crate::workspace::WorkspaceProject;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, black, div, px, white,
};
use release_desk_core::project::DiskLayout;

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

fn layout_label(layout: DiskLayout) -> &'static str {
    match layout {
        DiskLayout::Flat => "Flat",
        DiskLayout::Grouped => "Grouped",
    }
}

fn render_general_tab<T: 'static>(
    project: &WorkspaceProject,
    on_edit: fn(&mut T, u128, &mut Window, &mut Context<T>),
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let pid = project.id;
    let account = if project.account.trim().is_empty() {
        "—"
    } else {
        project.account.as_str()
    };

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .rounded(px(metrics::RADIUS_CARD))
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .px_3p5()
                .py_1()
                .child(property_row(
                    "Folder",
                    &project.directory.display().to_string(),
                    theme,
                ))
                .child(property_row("Provider", project.provider.label(), theme))
                .child(property_row("Account", account, theme))
                .child(property_row(
                    "Disk Layout",
                    layout_label(project.disk_layout),
                    theme,
                )),
        )
        .child(
            div().flex().child(
                Button::new("props-edit-project")
                    .label("Edit Provider & Folder…")
                    .outline()
                    .on_click(
                        cx.listener(move |this, _, window, cx| on_edit(this, pid, window, cx)),
                    ),
            ),
        )
}

fn render_maintenance_tab<T: 'static>(
    props: &ProjectPropertiesProps<'_>,
    actions: &ProjectPropertiesActions<T>,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let pid = props.project.id;
    let cache_status = props.cache_status.filter(|status| status.project_id == pid);
    let cache_running = cache_status.is_some_and(|status| status.running);
    let on_import = actions.on_import;
    let on_clear_cache = actions.on_clear_cache;
    let on_recreate_icons = actions.on_recreate_icons;
    let on_toggle_stale_refresh = actions.on_toggle_stale_refresh;
    let stale_label = if props.auto_refresh_stale_index {
        "On"
    } else {
        "Off"
    };

    div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .overflow_hidden()
        .child(
            div()
                .p_3p5()
                .border_b_1()
                .border_color(theme.border.opacity(0.65))
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_medium()
                                .child("Import existing repos"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.muted_foreground)
                                .child("Scan folder for local Git checkouts."),
                        ),
                )
                .child(
                    Button::new("props-import-repos")
                        .label("Scan…")
                        .outline()
                        .on_click(
                            cx.listener(move |this, _, window, cx| {
                                on_import(this, pid, window, cx)
                            }),
                        ),
                ),
        )
        .child(
            div()
                .p_3p5()
                .border_b_1()
                .border_color(theme.border.opacity(0.65))
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_medium()
                                        .child("Cache & icons"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme.muted_foreground)
                                        .child("Clear cached artwork or regenerate repo icons."),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_shrink_0()
                                .child(
                                    Button::new("props-clear-cache")
                                        .label(
                                            if cache_running
                                                && cache_status.is_some_and(|s| !s.recreate)
                                            {
                                                "Clearing…"
                                            } else {
                                                "Clear"
                                            },
                                        )
                                        .outline()
                                        .disabled(cache_running)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            on_clear_cache(this, pid, cx)
                                        })),
                                )
                                .child(
                                    Button::new("props-recreate-icons")
                                        .label(
                                            if cache_running
                                                && cache_status.is_some_and(|s| s.recreate)
                                            {
                                                "Recreating…"
                                            } else {
                                                "Recreate"
                                            },
                                        )
                                        .outline()
                                        .disabled(cache_running)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            on_recreate_icons(this, pid, cx)
                                        })),
                                ),
                        ),
                )
                .when_some(cache_status, |panel, status| {
                    let color = if status.running {
                        theme.warning
                    } else if status.failed {
                        theme.danger
                    } else {
                        theme.success
                    };
                    panel.child(
                        div()
                            .p_2p5()
                            .rounded(px(metrics::RADIUS_CONTROL))
                            .border_1()
                            .border_color(color.opacity(0.32))
                            .bg(color.opacity(0.08))
                            .text_size(px(11.5))
                            .text_color(color)
                            .child(status.detail.clone()),
                    )
                }),
        )
        .child(
            div()
                .p_3p5()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_medium()
                                .child("Auto-refresh stale indexes"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.muted_foreground)
                                .child("Low-priority 'git update-index --refresh' every 6h."),
                        ),
                )
                .child(
                    Button::new("props-toggle-stale-refresh")
                        .label(stale_label)
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_toggle_stale_refresh(this, pid, cx)
                        })),
                ),
        )
}

fn render_danger_tab<T: 'static>(
    project_id: u128,
    on_request_delete: fn(&mut T, u128, &mut Window, &mut Context<T>),
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.danger.opacity(0.32))
        .bg(theme.background)
        .overflow_hidden()
        .child(
            div()
                .p_3p5()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_medium()
                                .child("Delete project"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.muted_foreground)
                                .child("Removes from Release Desk. Files on disk stay untouched."),
                        ),
                )
                .child(
                    Button::new("props-delete-project")
                        .label("Delete…")
                        .danger()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_request_delete(this, project_id, window, cx)
                        })),
                ),
        )
}

pub(crate) fn render_project_properties_dialog<T: 'static>(
    props: ProjectPropertiesProps<'_>,
    actions: ProjectPropertiesActions<T>,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider = if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.09)
    };
    let on_tab = actions.on_tab;
    let on_close = actions.on_close;

    let mut tabs_row = div()
        .flex()
        .items_center()
        .gap_1()
        .px_4()
        .bg(theme.muted)
        .border_b_1()
        .border_color(divider)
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
            render_general_tab(props.project, actions.on_edit, cx).into_any_element()
        }
        ProjectPropertiesTab::Maintenance => {
            render_maintenance_tab(&props, &actions, cx).into_any_element()
        }
        ProjectPropertiesTab::DangerZone => {
            render_danger_tab(props.project.id, actions.on_request_delete, cx).into_any_element()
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
        .bg(theme.secondary)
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
                .border_color(divider)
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
                .border_color(divider)
                .bg(theme.muted)
                .flex()
                .items_center()
                .justify_end()
                .flex_shrink_0()
                .child(
                    Button::new("done-project-properties")
                        .label("Done")
                        .primary()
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

    #[test]
    fn properties_tabs_cover_general_maintenance_and_danger_zone() {
        let labels: Vec<&str> = ProjectPropertiesTab::ALL
            .into_iter()
            .map(ProjectPropertiesTab::label)
            .collect();
        assert_eq!(labels, vec!["General", "Maintenance", "Danger Zone"]);
        assert_eq!(layout_label(DiskLayout::Flat), "Flat");
        assert_eq!(layout_label(DiskLayout::Grouped), "Grouped");
    }
}
