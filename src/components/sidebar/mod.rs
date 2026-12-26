//! Compact native desktop sidebar with expandable Projects tree and footer dock.

mod footer;
mod project_tree;

use crate::components::icons::{brand_logo, grid_icon, plus_icon, store_icon};
use crate::menu::shortcuts;
use crate::state::WorkspaceTab;
use crate::styles::theme::{is_dark_theme, metrics};
use crate::workspace::{ProjectSection, WorkspaceProject};
use footer::render_sidebar_footer;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnyElement, Context, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, black, div, px, white,
};
use project_tree::render_project_tree;
use std::collections::HashMap;

/// Compact health summary rendered beside a project row in the sidebar tree.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProjectSidebarStatus {
    pub updates: usize,
    pub issues: usize,
}

impl ProjectSidebarStatus {
    /// Returns the indicator label for the project row, prioritizing updates while surfacing issues.
    pub(crate) fn badge_count(self) -> Option<(String, bool)> {
        if self.updates > 0 {
            Some((self.updates.to_string(), false))
        } else if self.issues > 0 {
            Some((self.issues.to_string(), true))
        } else {
            None
        }
    }
}

/// Read-only state required to render the navigation sidebar.
pub struct SidebarProps<'a> {
    pub current_tab: WorkspaceTab,
    pub projects: &'a [WorkspaceProject],
    pub project_statuses: &'a HashMap<u128, ProjectSidebarStatus>,
    pub selected_project_id: Option<u128>,
    pub expanded_project_id: Option<u128>,
    pub active_section: ProjectSection,
    pub properties_project_id: Option<u128>,
    pub store_updates_count: usize,
    pub active_jobs_count: usize,
    pub activity_open: bool,
    pub settings_open: bool,
}

/// Callbacks wired by the shell host for sidebar navigation and actions.
pub struct SidebarActions<T: 'static> {
    pub on_select_tab: fn(&mut T, WorkspaceTab, &mut Context<T>),
    pub on_toggle_project: fn(&mut T, u128, &mut Context<T>),
    pub on_select_project_section: fn(&mut T, u128, ProjectSection, &mut Context<T>),
    pub on_open_project_properties: fn(&mut T, u128, &mut Context<T>),
    pub on_new_project: fn(&mut T, &mut Window, &mut Context<T>),
    pub on_open_activity: fn(&mut T, &mut Context<T>),
}

#[derive(Clone, Copy)]
pub(crate) struct SidebarPalette {
    pub selected_bg: Hsla,
    pub hover_bg: Hsla,
    pub pressed_bg: Hsla,
    pub foreground: Hsla,
    pub muted_foreground: Hsla,
    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
    pub border: Hsla,
    pub background: Hsla,
    pub secondary: Hsla,
}

impl SidebarPalette {
    fn from_context<T: 'static>(cx: &Context<T>) -> Self {
        let theme = cx.theme();
        let is_dark = is_dark_theme(theme);
        Self {
            selected_bg: if is_dark {
                white().opacity(0.085)
            } else {
                black().opacity(0.075)
            },
            hover_bg: if is_dark {
                white().opacity(0.05)
            } else {
                black().opacity(0.045)
            },
            pressed_bg: if is_dark {
                white().opacity(0.11)
            } else {
                black().opacity(0.095)
            },
            foreground: theme.foreground,
            muted_foreground: theme.muted_foreground,
            primary: theme.primary,
            primary_foreground: theme.primary_foreground,
            warning: theme.warning,
            danger: theme.danger,
            border: theme.border,
            background: theme.background,
            secondary: theme.secondary,
        }
    }
}

fn render_brand_header(palette: SidebarPalette) -> impl IntoElement {
    div()
        .h(px(metrics::TOOLBAR_H))
        .px_3()
        .border_b_1()
        .border_color(palette.border)
        .flex()
        .items_center()
        .gap_2()
        .flex_shrink_0()
        .child(
            div()
                .w(px(20.))
                .h(px(20.))
                .rounded(px(5.))
                .flex_shrink_0()
                .bg(palette.primary)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    brand_logo()
                        .w(px(12.))
                        .h(px(12.))
                        .text_color(palette.primary_foreground),
                ),
        )
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_semibold()
                .text_size(px(12.5))
                .text_color(palette.foreground)
                .child("Release Desk"),
        )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_nav_row<T: 'static>(
    id: &'static str,
    icon: AnyElement,
    label: &'static str,
    trailing: Option<AnyElement>,
    tooltip_text: Option<SharedString>,
    active: bool,
    palette: SidebarPalette,
    cx: &Context<T>,
    on_click: impl Fn(&mut T, &mut Context<T>) + 'static,
) -> impl IntoElement {
    let mut el = div()
        .id(id)
        .relative()
        .cursor_pointer()
        .h(px(27.))
        .px_2()
        .rounded(px(metrics::RADIUS_CONTROL))
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .text_size(px(12.5))
        .text_color(if active {
            palette.foreground
        } else {
            palette.foreground.opacity(0.78)
        })
        .active(move |s| s.bg(palette.pressed_bg))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)));

    if let Some(tip) = tooltip_text {
        el = el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx));
    }

    el = if active {
        el.bg(palette.selected_bg).font_semibold().child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(6.))
                .bottom(px(6.))
                .w(px(2.))
                .rounded_full()
                .bg(palette.primary),
        )
    } else {
        el.font_medium()
            .hover(move |s| s.bg(palette.hover_bg).text_color(palette.foreground))
    };

    let mut el = el.child(icon).child(
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .child(label),
    );
    if let Some(node) = trailing {
        el = el.child(div().flex_shrink_0().child(node));
    }
    el
}

fn render_top_nav<T: 'static>(
    props: &SidebarProps<'_>,
    on_select_tab: fn(&mut T, WorkspaceTab, &mut Context<T>),
    palette: SidebarPalette,
    cx: &Context<T>,
) -> impl IntoElement {
    let hub_count = div()
        .text_size(px(11.))
        .text_color(palette.muted_foreground)
        .child(props.projects.len().to_string())
        .into_any_element();

    let store_trailing = (props.store_updates_count > 0).then(|| {
        div()
            .text_size(px(11.))
            .font_medium()
            .text_color(palette.warning)
            .child(props.store_updates_count.to_string())
            .into_any_element()
    });

    let projects_tip: SharedString = format!("Projects ({})", shortcuts::NAV_PROJECT_HUB).into();
    let store_tip: SharedString = format!("App Store ({})", shortcuts::NAV_APP_STORE).into();

    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(render_nav_row(
            "nav-projects",
            grid_icon().w(px(14.)).h(px(14.)).into_any_element(),
            "Projects",
            Some(hub_count),
            Some(projects_tip),
            props.current_tab == WorkspaceTab::ProjectHub && props.selected_project_id.is_none(),
            palette,
            cx,
            move |this, cx| on_select_tab(this, WorkspaceTab::ProjectHub, cx),
        ))
        .child(render_nav_row(
            "nav-store",
            store_icon().w(px(14.)).h(px(14.)).into_any_element(),
            "App Store",
            store_trailing,
            Some(store_tip),
            props.current_tab == WorkspaceTab::AppStore,
            palette,
            cx,
            move |this, cx| on_select_tab(this, WorkspaceTab::AppStore, cx),
        ))
}

fn render_projects_header<T: 'static>(
    on_new_project: fn(&mut T, &mut Window, &mut Context<T>),
    palette: SidebarPalette,
    cx: &Context<T>,
) -> impl IntoElement {
    let new_project_tip: SharedString = format!("New Project ({})", shortcuts::NEW_PROJECT).into();
    div()
        .flex()
        .items_center()
        .justify_between()
        .px_2()
        .child(
            div()
                .text_size(px(10.))
                .font_semibold()
                .text_color(palette.muted_foreground)
                .child("PROJECTS"),
        )
        .child(
            div()
                .id("sidebar-new-project")
                .cursor_pointer()
                .w(px(22.))
                .h(px(22.))
                .rounded(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .text_color(palette.muted_foreground)
                .hover(move |s| s.bg(palette.hover_bg).text_color(palette.foreground))
                .active(move |s| s.bg(palette.pressed_bg))
                .tooltip(move |window, cx| Tooltip::new(new_project_tip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| on_new_project(this, window, cx)))
                .child(plus_icon().w(px(13.)).h(px(13.))),
        )
}

/// Renders the native left navigation sidebar with top destinations, Projects tree, and utility dock.
pub fn render_sidebar<T: 'static>(
    props: SidebarProps<'_>,
    actions: SidebarActions<T>,
    cx: &Context<T>,
) -> impl IntoElement {
    let palette = SidebarPalette::from_context(cx);

    let scroll_body = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap_4()
        .px_2()
        .py_2p5()
        .overflow_y_scrollbar()
        .child(render_top_nav(&props, actions.on_select_tab, palette, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(render_projects_header(actions.on_new_project, palette, cx))
                .child(render_project_tree(&props, &actions, palette, cx)),
        );

    div()
        .flex()
        .flex_col()
        .w(px(metrics::SIDEBAR_W))
        .flex_shrink_0()
        .h_full()
        .bg(palette.secondary)
        .border_r_1()
        .border_color(palette.border)
        .child(render_brand_header(palette))
        .child(scroll_body)
        .child(render_sidebar_footer(&props, &actions, palette, cx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_sidebar_status_prioritizes_updates_then_issues() {
        assert_eq!(ProjectSidebarStatus::default().badge_count(), None);
        assert_eq!(
            ProjectSidebarStatus {
                updates: 4,
                issues: 0,
            }
            .badge_count(),
            Some(("4".to_string(), false))
        );
        assert_eq!(
            ProjectSidebarStatus {
                updates: 0,
                issues: 2,
            }
            .badge_count(),
            Some(("2".to_string(), true))
        );
        assert_eq!(
            ProjectSidebarStatus {
                updates: 3,
                issues: 1,
            }
            .badge_count(),
            Some(("3".to_string(), false))
        );
    }
}
