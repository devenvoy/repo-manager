//! Expandable Projects tree inside the navigation sidebar.

use super::{ProjectSidebarStatus, SidebarActions, SidebarPalette, SidebarProps};
use crate::components::icons::{chevron_down_icon, chevron_right_icon};
use crate::menu::shortcuts;
use crate::state::WorkspaceTab;
use crate::styles::animate_expand_enter;
use crate::styles::theme::metrics;
use crate::workspace::{ProjectSection, WorkspaceProject};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

pub(super) const SIDEBAR_PROJECT_SECTIONS: [ProjectSection; 4] = [
    ProjectSection::Overview,
    ProjectSection::Sources,
    ProjectSection::Repositories,
    ProjectSection::Releases,
];

pub(super) fn section_sidebar_label(section: ProjectSection) -> &'static str {
    section.label()
}

fn render_status_indicators(
    status: ProjectSidebarStatus,
    size_px: f32,
    palette: SidebarPalette,
) -> Option<impl IntoElement> {
    let (count_text, is_danger) = status.badge_count()?;
    let show_secondary_issue_dot = status.updates > 0 && status.issues > 0;
    let mut group = div().flex_shrink_0().flex().items_center().gap_1();
    if show_secondary_issue_dot {
        group = group.child(
            div()
                .w(px(5.))
                .h(px(5.))
                .rounded_full()
                .flex_shrink_0()
                .bg(palette.danger),
        );
    }
    Some(
        group.child(
            div()
                .flex_shrink_0()
                .text_size(px(size_px))
                .font_medium()
                .text_color(if is_danger {
                    palette.danger
                } else {
                    palette.warning
                })
                .child(count_text),
        ),
    )
}

fn project_row_tooltip(name: &str, status: ProjectSidebarStatus) -> SharedString {
    match status_tooltip(status) {
        Some(summary) => format!("{name} — {summary}").into(),
        None => name.to_string().into(),
    }
}

fn status_tooltip(status: ProjectSidebarStatus) -> Option<SharedString> {
    if status.updates > 0 && status.issues > 0 {
        Some(
            format!(
                "{} update(s), {} issue(s) need attention",
                status.updates, status.issues
            )
            .into(),
        )
    } else if status.updates > 0 {
        Some(format!("{} update(s) available", status.updates).into())
    } else if status.issues > 0 {
        Some(format!("{} issue(s) need attention", status.issues).into())
    } else {
        None
    }
}

fn render_project_row<T: 'static>(
    project: &WorkspaceProject,
    status: ProjectSidebarStatus,
    is_selected: bool,
    is_expanded: bool,
    on_toggle_project: fn(&mut T, u128, &mut Context<T>),
    palette: SidebarPalette,
    cx: &Context<T>,
) -> impl IntoElement {
    let pid = project.id;
    let dot_color = if status.issues > 0 {
        palette.danger
    } else if status.updates > 0 {
        palette.warning
    } else if is_selected {
        palette.foreground
    } else {
        palette.muted_foreground.opacity(0.65)
    };

    let mut row = div()
        .id(format!("sidebar-proj-{pid}"))
        .relative()
        .cursor_pointer()
        .h(px(27.))
        .px_1p5()
        .rounded(px(metrics::RADIUS_CONTROL))
        .flex()
        .items_center()
        .gap_1p5()
        .w_full()
        .hover(move |s| s.bg(palette.hover_bg))
        .active(move |s| s.bg(palette.pressed_bg))
        .on_click(cx.listener(move |this, _, _, cx| on_toggle_project(this, pid, cx)))
        .child(
            div()
                .w(px(12.))
                .h(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .text_color(palette.muted_foreground.opacity(0.75))
                .child(if is_expanded {
                    chevron_down_icon().w(px(11.)).h(px(11.))
                } else {
                    chevron_right_icon().w(px(11.)).h(px(11.))
                }),
        )
        .child(
            div()
                .w(px(6.))
                .h(px(6.))
                .rounded_full()
                .flex_shrink_0()
                .bg(dot_color),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_size(px(12.5))
                .text_color(if is_selected || is_expanded {
                    palette.foreground
                } else {
                    palette.foreground.opacity(0.82)
                })
                .child(project.name.clone()),
        );

    // Avoid noisy double-highlighting: when expanded, let the active child carry the selection pill.
    row = if is_selected && !is_expanded {
        row.bg(palette.selected_bg).font_semibold().child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(6.))
                .bottom(px(6.))
                .w(px(2.))
                .rounded_full()
                .bg(palette.primary),
        )
    } else if is_selected {
        row.font_semibold()
    } else {
        row.font_medium()
    };

    if let Some(indicators) = render_status_indicators(status, 11., palette) {
        row = row.child(indicators);
    }

    let tip = project_row_tooltip(&project.name, status);
    row.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
}

fn render_project_children<T: 'static>(
    pid: u128,
    status: ProjectSidebarStatus,
    is_selected: bool,
    props: &SidebarProps<'_>,
    actions: &SidebarActions<T>,
    palette: SidebarPalette,
    cx: &Context<T>,
) -> impl IntoElement {
    let active_section = props.active_section;
    let properties_open = props.properties_project_id == Some(pid);
    let on_select_section = actions.on_select_project_section;
    let on_open_properties = actions.on_open_project_properties;
    let mut children = div()
        .ml_3p5()
        .pl_2()
        .border_l_1()
        .border_color(palette.border.opacity(0.65))
        .flex()
        .flex_col()
        .gap_0p5()
        .mb_1();

    for sec in SIDEBAR_PROJECT_SECTIONS {
        let sec_active = is_selected && active_section == sec;
        let mut child = div()
            .id(format!("sidebar-proj-{pid}-{sec:?}"))
            .relative()
            .cursor_pointer()
            .h(px(24.))
            .px_2()
            .rounded(px(5.))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .text_size(px(12.))
            .active(move |s| s.bg(palette.pressed_bg))
            .on_click(cx.listener(move |this, _, _, cx| on_select_section(this, pid, sec, cx)));

        child = if sec_active {
            child
                .bg(palette.primary.opacity(0.10))
                .font_semibold()
                .text_color(palette.foreground)
                .child(
                    div()
                        .absolute()
                        .left(px(-9.))
                        .top(px(5.))
                        .bottom(px(5.))
                        .w(px(2.))
                        .rounded_full()
                        .bg(palette.primary),
                )
        } else {
            child
                .font_medium()
                .text_color(palette.muted_foreground)
                .hover(move |s| s.bg(palette.hover_bg).text_color(palette.foreground))
        };

        child = child.child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(section_sidebar_label(sec)),
        );

        if sec == ProjectSection::Repositories {
            if let Some(indicators) = render_status_indicators(status, 10.5, palette) {
                child = child.child(indicators);
            }
            if let Some(tip) = status_tooltip(status) {
                child =
                    child.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx));
            }
        }

        children = children.child(child);
    }

    // Open project properties as a modal dialog instead of a duplicate sidebar page.
    children = children
        .child(
            div()
                .h(px(1.))
                .my_0p5()
                .mx_1()
                .bg(palette.border.opacity(0.55)),
        )
        .child(
            div()
                .id(format!("sidebar-proj-{pid}-properties"))
                .cursor_pointer()
                .h(px(24.))
                .px_2()
                .rounded(px(5.))
                .flex()
                .items_center()
                .w_full()
                .text_size(px(12.))
                .font_medium()
                .text_color(if properties_open {
                    palette.foreground
                } else {
                    palette.muted_foreground
                })
                .bg(if properties_open {
                    palette.hover_bg
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(move |s| s.bg(palette.hover_bg).text_color(palette.foreground))
                .active(move |s| s.bg(palette.pressed_bg))
                .on_click(cx.listener(move |this, _, _, cx| on_open_properties(this, pid, cx)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child("Properties…"),
                ),
        );

    animate_expand_enter(format!("sidebar-expand-{pid}"), children.relative())
}

pub(super) fn render_project_tree<T: 'static>(
    props: &SidebarProps<'_>,
    actions: &SidebarActions<T>,
    palette: SidebarPalette,
    cx: &Context<T>,
) -> impl IntoElement {
    let mut tree = div().flex().flex_col().gap_0p5();

    if props.projects.is_empty() {
        let on_new_project = actions.on_new_project;
        let empty_tip: SharedString = format!("New Project ({})", shortcuts::NEW_PROJECT).into();
        return tree.child(
            div()
                .id("sidebar-empty-projects")
                .cursor_pointer()
                .h(px(28.))
                .px_2()
                .rounded(px(metrics::RADIUS_CONTROL))
                .flex()
                .items_center()
                .text_size(px(11.5))
                .text_color(palette.muted_foreground)
                .hover(move |s| s.bg(palette.hover_bg).text_color(palette.foreground))
                .active(move |s| s.bg(palette.pressed_bg))
                .tooltip(move |window, cx| Tooltip::new(empty_tip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| on_new_project(this, window, cx)))
                .child("Add your first project…"),
        );
    }

    for project in props.projects {
        let pid = project.id;
        let is_selected =
            props.current_tab == WorkspaceTab::ProjectHub && props.selected_project_id == Some(pid);
        let is_expanded = props.expanded_project_id == Some(pid);
        let status = props
            .project_statuses
            .get(&pid)
            .copied()
            .unwrap_or_default();

        tree = tree.child(render_project_row(
            project,
            status,
            is_selected,
            is_expanded,
            actions.on_toggle_project,
            palette,
            cx,
        ));

        if is_expanded {
            tree = tree.child(render_project_children(
                pid,
                status,
                is_selected,
                props,
                actions,
                palette,
                cx,
            ));
        }
    }

    tree
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_project_tree_excludes_settings_page_and_uses_summary_label() {
        assert!(!SIDEBAR_PROJECT_SECTIONS.contains(&ProjectSection::Settings));
        assert_eq!(section_sidebar_label(ProjectSection::Overview), "Summary");
        assert_eq!(
            section_sidebar_label(ProjectSection::Repositories),
            "Repositories"
        );
    }

    #[test]
    fn status_tooltip_reports_issues_and_combined_counts() {
        assert_eq!(status_tooltip(ProjectSidebarStatus::default()), None);
        assert_eq!(
            status_tooltip(ProjectSidebarStatus {
                updates: 2,
                issues: 0,
            })
            .as_deref(),
            Some("2 update(s) available")
        );
        assert_eq!(
            status_tooltip(ProjectSidebarStatus {
                updates: 0,
                issues: 1,
            })
            .as_deref(),
            Some("1 issue(s) need attention")
        );
        assert_eq!(
            status_tooltip(ProjectSidebarStatus {
                updates: 3,
                issues: 1,
            })
            .as_deref(),
            Some("3 update(s), 1 issue(s) need attention")
        );
    }

    #[test]
    fn project_row_tooltip_always_exposes_full_name() {
        assert_eq!(
            project_row_tooltip("Very Long Project Name", ProjectSidebarStatus::default()).as_ref(),
            "Very Long Project Name"
        );
        assert_eq!(
            project_row_tooltip(
                "ArtCraft",
                ProjectSidebarStatus {
                    updates: 4,
                    issues: 1,
                }
            )
            .as_ref(),
            "ArtCraft — 4 update(s), 1 issue(s) need attention"
        );
    }
}
