//! Integrated compact 42px top toolbar with sidebar toggle, history arrows, breadcrumbs, and launchers.

use crate::components::icons::{chevron_left_icon, chevron_right_icon};
use crate::components::motion_button::Button;
use crate::menu::shortcuts;
use crate::styles::theme::{is_dark_theme, metrics};
use gpui_kit::assets::IconName;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, black, div, px, white,
};

/// Click target for an ancestor breadcrumb segment in the top toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreadcrumbTarget {
    ProjectHub,
    AppStore,
    ProjectOverview(u128),
}

/// One breadcrumb entry rendered in order from root to current location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Breadcrumb {
    pub label: SharedString,
    pub target: Option<BreadcrumbTarget>,
}

impl Breadcrumb {
    pub fn link(label: impl Into<SharedString>, target: BreadcrumbTarget) -> Self {
        Self {
            label: label.into(),
            target: Some(target),
        }
    }

    pub fn current(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            target: None,
        }
    }
}

/// Read-only state required to render the integrated 42px top toolbar.
pub struct HeaderProps<'a> {
    pub sidebar_open: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub breadcrumbs: &'a [Breadcrumb],
    pub active_jobs_count: usize,
    pub activity_open: bool,
    pub toolbar_actions: Option<AnyElement>,
}

/// Callbacks wired by the shell host for toolbar navigation and launcher actions.
pub struct HeaderActions<T: 'static> {
    pub on_toggle_sidebar: fn(&mut T, &mut Context<T>),
    pub on_back: fn(&mut T, &mut Context<T>),
    pub on_forward: fn(&mut T, &mut Context<T>),
    pub on_navigate: fn(&mut T, BreadcrumbTarget, &mut Context<T>),
    pub on_open_activity: fn(&mut T, &mut Context<T>),
    pub on_cmdk: fn(&mut T, &mut Window, &mut Context<T>),
}

fn activity_toolbar_tooltip(active_jobs_count: usize) -> SharedString {
    if active_jobs_count > 0 {
        format!(
            "Toggle Activity — {active_jobs_count} running ({})",
            shortcuts::ACTIVITY
        )
        .into()
    } else {
        format!("Toggle Activity ({})", shortcuts::ACTIVITY).into()
    }
}

fn render_breadcrumbs<T: 'static>(
    breadcrumbs: &[Breadcrumb],
    on_navigate: fn(&mut T, BreadcrumbTarget, &mut Context<T>),
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let hover_bg = if is_dark {
        white().opacity(0.06)
    } else {
        black().opacity(0.05)
    };
    let pressed_bg = if is_dark {
        white().opacity(0.10)
    } else {
        black().opacity(0.085)
    };

    let mut crumbs = div()
        .flex()
        .items_center()
        .gap_1()
        .flex_1()
        .min_w_0()
        .overflow_hidden();

    let last_index = breadcrumbs.len().saturating_sub(1);
    for (idx, crumb) in breadcrumbs.iter().enumerate() {
        let is_last = idx == last_index;
        if idx > 0 {
            crumbs = crumbs.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .text_color(theme.muted_foreground.opacity(0.55))
                    .child("/"),
            );
        }

        if let Some(target) = crumb.target
            && !is_last
        {
            // Keep short roots crisp while capping long project names so `Jump` never clips at 700px.
            let is_project = matches!(target, BreadcrumbTarget::ProjectOverview(_));
            let crumb_label = crumb.label.clone();
            let mut el = div()
                .id(format!("crumb-{idx}"))
                .cursor_pointer()
                .px(px(4.))
                .py(px(2.))
                .rounded(px(4.))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_size(px(12.))
                .text_color(theme.muted_foreground)
                .hover(move |s| s.bg(hover_bg).text_color(theme.foreground))
                .active(move |s| s.bg(pressed_bg))
                .on_click(cx.listener(move |this, _, _, cx| on_navigate(this, target, cx)))
                .child(crumb.label.clone());
            el = if is_project {
                el.min_w_0()
                    .max_w(px(124.))
                    .tooltip(move |window, cx| Tooltip::new(crumb_label.clone()).build(window, cx))
            } else {
                el.flex_shrink_0()
            };
            crumbs = crumbs.child(el);
        } else {
            let current_label = crumb.label.clone();
            crumbs = crumbs.child(
                div()
                    .id(format!("crumb-current-{idx}"))
                    .min_w_0()
                    .px(px(4.))
                    .py(px(2.))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_size(px(12.))
                    .font_semibold()
                    .text_color(theme.foreground)
                    .tooltip(move |window, cx| {
                        Tooltip::new(current_label.clone()).build(window, cx)
                    })
                    .child(crumb.label.clone()),
            );
        }
    }

    crumbs
}

fn render_collapsed_activity_button<T: 'static>(
    active_jobs_count: usize,
    activity_open: bool,
    on_open_activity: fn(&mut T, &mut Context<T>),
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let is_busy = active_jobs_count > 0;
    let tip = activity_toolbar_tooltip(active_jobs_count);
    let hover_bg = if is_dark {
        white().opacity(0.06)
    } else {
        black().opacity(0.05)
    };
    let pressed_bg = if is_dark {
        white().opacity(0.11)
    } else {
        black().opacity(0.09)
    };

    let mut btn = div()
        .id("toolbar-activity-btn")
        .cursor_pointer()
        .flex_shrink_0()
        .h(px(26.))
        .px_2()
        .rounded(px(metrics::RADIUS_CONTROL))
        .border_1()
        .border_color(if activity_open {
            theme.foreground.opacity(0.24)
        } else if is_busy {
            theme.border
        } else {
            gpui_kit::transparent_black()
        })
        .bg(if activity_open {
            hover_bg
        } else if is_busy {
            theme.background
        } else {
            gpui_kit::transparent_black()
        })
        .hover(move |s| s.bg(hover_bg).border_color(theme.foreground.opacity(0.20)))
        .active(move |s| s.bg(pressed_bg))
        .flex()
        .items_center()
        .gap_1p5()
        .text_size(px(11.5))
        .font_medium()
        .text_color(if is_busy || activity_open {
            theme.foreground
        } else {
            theme.muted_foreground
        })
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .on_click(cx.listener(move |this, _, _, cx| on_open_activity(this, cx)))
        .child(
            div()
                .w(px(6.))
                .h(px(6.))
                .rounded_full()
                .flex_shrink_0()
                .bg(if is_busy {
                    theme.warning
                } else {
                    theme.muted_foreground.opacity(0.5)
                }),
        );

    if is_busy {
        btn = btn.child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .child(active_jobs_count.to_string()),
        );
    }

    btn
}

/// Renders the compact 42px top toolbar with sidebar toggle, history arrows, breadcrumbs, and Jump launcher.
pub fn render_header<T: 'static>(
    props: HeaderProps<'_>,
    actions: HeaderActions<T>,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let pressed_bg = if is_dark {
        white().opacity(0.09)
    } else {
        black().opacity(0.08)
    };
    let sidebar_icon = if props.sidebar_open {
        Icon::new(IconName::PanelLeftClose)
    } else {
        Icon::new(IconName::PanelLeftOpen)
    };
    let sidebar_tip: SharedString = if props.sidebar_open {
        format!("Hide Sidebar ({})", shortcuts::TOGGLE_SIDEBAR).into()
    } else {
        format!("Show Sidebar ({})", shortcuts::TOGGLE_SIDEBAR).into()
    };
    let back_tip: SharedString = format!("Back ({})", shortcuts::BACK).into();
    let fwd_tip: SharedString = format!("Forward ({})", shortcuts::FORWARD).into();
    let cmdk_tip: SharedString =
        format!("Open Command Palette ({})", shortcuts::COMMAND_PALETTE).into();

    let on_toggle_sidebar = actions.on_toggle_sidebar;
    let sidebar_btn = Button::new("nav-toggle-sidebar")
        .icon(sidebar_icon.w(px(14.)).h(px(14.)).flex_shrink_0())
        .ghost()
        .debounce_ms(80)
        .tooltip(sidebar_tip)
        .on_click(cx.listener(move |this, _, _, cx| on_toggle_sidebar(this, cx)));

    let on_back = actions.on_back;
    let mut back_btn = Button::new("nav-back")
        .icon(chevron_left_icon())
        .ghost()
        .debounce_ms(80)
        .tooltip(back_tip);
    if props.can_go_back {
        back_btn = back_btn.on_click(cx.listener(move |this, _, _, cx| on_back(this, cx)));
    } else {
        back_btn = back_btn.disabled(true);
    }

    let on_forward = actions.on_forward;
    let mut fwd_btn = Button::new("nav-fwd")
        .icon(chevron_right_icon())
        .ghost()
        .debounce_ms(80)
        .tooltip(fwd_tip);
    if props.can_go_forward {
        fwd_btn = fwd_btn.on_click(cx.listener(move |this, _, _, cx| on_forward(this, cx)));
    } else {
        fwd_btn = fwd_btn.disabled(true);
    }

    let on_cmdk = actions.on_cmdk;
    let jump_btn = div()
        .id("toolbar-cmdk-btn")
        .cursor_pointer()
        .flex_shrink_0()
        .h(px(26.))
        .px_2()
        .rounded(px(metrics::RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .hover(|s| {
            s.bg(theme.muted)
                .border_color(theme.foreground.opacity(0.24))
        })
        .active(move |s| {
            s.bg(pressed_bg)
                .border_color(theme.foreground.opacity(0.28))
        })
        .flex()
        .items_center()
        .gap_1p5()
        .text_size(px(11.5))
        .text_color(theme.muted_foreground)
        .tooltip(move |window, cx| Tooltip::new(cmdk_tip.clone()).build(window, cx))
        .on_click(cx.listener(move |this, _, window, cx| on_cmdk(this, window, cx)))
        .child(
            Icon::new(IconName::Search)
                .w(px(12.))
                .h(px(12.))
                .flex_shrink_0(),
        )
        .child(div().whitespace_nowrap().child("Jump"))
        .child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .px(px(4.))
                .rounded(px(4.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.secondary)
                .text_size(px(10.))
                .child(shortcuts::COMMAND_PALETTE),
        );

    let mut right = div().flex().items_center().gap_1p5().flex_shrink_0();
    // Surface Activity in the toolbar only when the sidebar is collapsed to avoid duplicate chrome.
    if !props.sidebar_open {
        right = right.child(render_collapsed_activity_button(
            props.active_jobs_count,
            props.activity_open,
            actions.on_open_activity,
            cx,
        ));
    }
    if let Some(toolbar_actions) = props.toolbar_actions {
        right = right.child(toolbar_actions);
    }
    right = right.child(jump_btn);

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_2p5()
        .h(px(metrics::TOOLBAR_H))
        .flex_shrink_0()
        .bg(theme.secondary)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_0p5()
                        .flex_shrink_0()
                        .child(
                            div()
                                .debug_selector(|| "nav-toggle-sidebar-wrap".into())
                                .child(sidebar_btn),
                        )
                        .child(
                            div()
                                .debug_selector(|| "nav-back-wrap".into())
                                .child(back_btn),
                        )
                        .child(
                            div()
                                .debug_selector(|| "nav-fwd-wrap".into())
                                .child(fwd_btn),
                        ),
                )
                .child(
                    div()
                        .w(px(1.))
                        .h(px(14.))
                        .mx_0p5()
                        .flex_shrink_0()
                        .bg(theme.border),
                )
                .child(render_breadcrumbs(
                    props.breadcrumbs,
                    actions.on_navigate,
                    cx,
                )),
        )
        .child(right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breadcrumb_constructors_set_target_only_for_links() {
        let link = Breadcrumb::link("App Store", BreadcrumbTarget::AppStore);
        assert_eq!(link.label.as_ref(), "App Store");
        assert_eq!(link.target, Some(BreadcrumbTarget::AppStore));

        let current = Breadcrumb::current("Lightcraft");
        assert_eq!(current.label.as_ref(), "Lightcraft");
        assert_eq!(current.target, None);
    }

    #[test]
    fn activity_toolbar_tooltip_reports_running_count_and_shortcut() {
        let idle = activity_toolbar_tooltip(0);
        assert!(idle.contains(shortcuts::ACTIVITY));
        assert!(!idle.contains("running"));

        let busy = activity_toolbar_tooltip(2);
        assert!(busy.contains("2 running"));
        assert!(busy.contains(shortcuts::ACTIVITY));
    }
}
