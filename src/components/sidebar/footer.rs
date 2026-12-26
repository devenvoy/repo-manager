//! Sidebar footer dock: quiet-when-idle Activity toggle and Settings window launcher.

use super::{SidebarActions, SidebarPalette, SidebarProps, render_nav_row};
use crate::components::icons::settings_icon;
use crate::menu::shortcuts;
use crate::state::WorkspaceTab;
use crate::styles::theme::metrics;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

fn activity_tooltip(active_jobs_count: usize) -> SharedString {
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

fn render_shortcut_hint(label: &'static str, palette: SidebarPalette) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .whitespace_nowrap()
        .px(px(4.))
        .rounded(px(4.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.background)
        .text_size(px(10.))
        .text_color(palette.muted_foreground)
        .child(label)
}

fn render_activity_button<T: 'static>(
    active_jobs_count: usize,
    activity_open: bool,
    on_open_activity: fn(&mut T, &mut Context<T>),
    palette: SidebarPalette,
    cx: &Context<T>,
) -> impl IntoElement {
    let is_busy = active_jobs_count > 0;
    let tip = activity_tooltip(active_jobs_count);

    let mut row = div()
        .id("sidebar-activity-btn")
        .relative()
        .cursor_pointer()
        .h(px(28.))
        .px_2()
        .rounded(px(metrics::RADIUS_CONTROL))
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .text_size(px(12.))
        .active(move |s| s.bg(palette.pressed_bg))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .on_click(cx.listener(move |this, _, _, cx| on_open_activity(this, cx)));

    // Keep Activity visually calm when idle; surface a crisp container only while busy or open.
    row = if is_busy || activity_open {
        row.border_1()
            .border_color(if activity_open {
                palette.foreground.opacity(0.24)
            } else {
                palette.border
            })
            .bg(if activity_open {
                palette.selected_bg
            } else {
                palette.background
            })
            .font_medium()
            .text_color(palette.foreground)
            .hover(move |s| {
                s.bg(palette.hover_bg)
                    .border_color(palette.foreground.opacity(0.24))
            })
    } else {
        row.border_1()
            .border_color(gpui_kit::transparent_black())
            .font_medium()
            .text_color(palette.foreground.opacity(0.78))
            .hover(move |s| s.bg(palette.hover_bg).text_color(palette.foreground))
    };

    row = row
        .child(
            div()
                .w(px(6.))
                .h(px(6.))
                .rounded_full()
                .flex_shrink_0()
                .bg(if is_busy {
                    palette.warning
                } else {
                    palette.muted_foreground.opacity(0.5)
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child("Activity"),
        );

    if is_busy {
        row = row.child(
            div()
                .flex_shrink_0()
                .text_size(px(11.))
                .font_medium()
                .text_color(palette.warning)
                .child(active_jobs_count.to_string()),
        );
    }

    row.child(render_shortcut_hint(shortcuts::ACTIVITY, palette))
}

fn render_settings_button<T: 'static>(
    settings_open: bool,
    is_settings_tab: bool,
    on_select_tab: fn(&mut T, WorkspaceTab, &mut Context<T>),
    palette: SidebarPalette,
    cx: &Context<T>,
) -> impl IntoElement {
    if is_settings_tab {
        let settings_shortcut =
            render_shortcut_hint(shortcuts::SETTINGS, palette).into_any_element();
        let settings_tip: SharedString = format!("Open Settings ({})", shortcuts::SETTINGS).into();
        return render_nav_row(
            "nav-settings",
            settings_icon().w(px(14.)).h(px(14.)).into_any_element(),
            "Settings…",
            Some(settings_shortcut),
            Some(settings_tip),
            true,
            palette,
            cx,
            move |this, cx| on_select_tab(this, WorkspaceTab::Settings, cx),
        )
        .into_any_element();
    }

    let settings_tip: SharedString = if settings_open {
        format!("Focus Settings Window ({})", shortcuts::SETTINGS).into()
    } else {
        format!("Open Settings ({})", shortcuts::SETTINGS).into()
    };

    // Match Activity's subtle modeless-window treatment so Settings doesn't steal the page selection bar.
    div()
        .id("nav-settings")
        .relative()
        .cursor_pointer()
        .h(px(27.))
        .px_2()
        .rounded(px(metrics::RADIUS_CONTROL))
        .border_1()
        .border_color(if settings_open {
            palette.foreground.opacity(0.20)
        } else {
            gpui_kit::transparent_black()
        })
        .bg(if settings_open {
            palette.selected_bg
        } else {
            gpui_kit::transparent_black()
        })
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .text_size(px(12.5))
        .font_medium()
        .text_color(if settings_open {
            palette.foreground
        } else {
            palette.foreground.opacity(0.78)
        })
        .hover(move |s| s.bg(palette.hover_bg).text_color(palette.foreground))
        .active(move |s| s.bg(palette.pressed_bg))
        .tooltip(move |window, cx| Tooltip::new(settings_tip.clone()).build(window, cx))
        .on_click(
            cx.listener(move |this, _, _, cx| on_select_tab(this, WorkspaceTab::Settings, cx)),
        )
        .child(settings_icon().w(px(14.)).h(px(14.)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child("Settings…"),
        )
        .child(render_shortcut_hint(shortcuts::SETTINGS, palette))
        .into_any_element()
}

pub(super) fn render_sidebar_footer<T: 'static>(
    props: &SidebarProps<'_>,
    actions: &SidebarActions<T>,
    palette: SidebarPalette,
    cx: &Context<T>,
) -> impl IntoElement {
    div()
        .border_t_1()
        .border_color(palette.border)
        .p_2()
        .flex()
        .flex_col()
        .gap_0p5()
        .flex_shrink_0()
        .child(render_activity_button(
            props.active_jobs_count,
            props.activity_open,
            actions.on_open_activity,
            palette,
            cx,
        ))
        .child(render_settings_button(
            props.settings_open,
            props.current_tab == WorkspaceTab::Settings,
            actions.on_select_tab,
            palette,
            cx,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_tooltip_surfaces_running_count_and_shortcut() {
        let idle = activity_tooltip(0);
        assert!(idle.contains(shortcuts::ACTIVITY));
        assert!(!idle.contains("running"));

        let busy = activity_tooltip(3);
        assert!(busy.contains("3 running"));
        assert!(busy.contains(shortcuts::ACTIVITY));
    }
}
