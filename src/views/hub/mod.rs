//! Projects Hub view: bounded overview grid/list with persisted layout, live health, and artwork.

mod cards;
mod empty;
mod import_picker;
mod list;
mod model;
#[cfg(test)]
mod tests;

pub use import_picker::render_import_project_picker;
pub use model::HubProjectHealth;

use cards::render_project_grid;
use empty::render_empty_hub;
use list::render_project_list;
use model::{ProjectCardView, build_hub_summary, build_project_card, current_unix_secs};

use crate::components::badge::tabular_nums;
use crate::components::{segment_item, segmented_track};
use crate::settings::HubDisplayMode;
use crate::styles::theme::metrics;
use crate::workspace::WorkspaceProject;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, Window, div, px};
use std::collections::HashMap;

/// Renders the Projects Hub (`Projects` tab root), keeping widths bounded across laptop and ultrawide displays.
///
/// `Import…` and `New Project…` live in the top toolbar per `docs/redesign-app.html`, while the
/// Grid keeps a trailing dashed `"New Project…"` card and the empty state keeps `"Create Project…"`.
pub fn render_hub<
    T: 'static,
    FNew: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FOpen: Fn(u128, &mut T, &mut Context<T>) + Copy + 'static,
    FLayout: Fn(HubDisplayMode, &mut T, &mut Context<T>) + Copy + 'static,
>(
    projects: &[WorkspaceProject],
    healths: &HashMap<u128, HubProjectHealth>,
    active_layout: HubDisplayMode,
    cx: &Context<T>,
    on_new: FNew,
    on_open: FOpen,
    on_layout: FLayout,
) -> impl IntoElement {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let now_unix = current_unix_secs();
    let summary = build_hub_summary(projects, healths);
    let cards: Vec<ProjectCardView> = projects
        .iter()
        .map(|project| {
            build_project_card(project, healths.get(&project.id), home.as_deref(), now_unix)
        })
        .collect();

    let theme = cx.theme();
    let has_projects = !cards.is_empty();
    let host_new = cx.entity().clone();
    let host_open = cx.entity().clone();
    let host_new_dashed = cx.entity().clone();

    let subtitle = if has_projects {
        summary.subtitle()
    } else {
        "Organize local folders, Git sources, and app releases.".to_string()
    };

    let mut header = div()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_3()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(
                    div()
                        .text_size(px(18.))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child("Projects"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .font_features(tabular_nums())
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(subtitle),
                ),
        );

    if has_projects {
        let grid_host = cx.entity().clone();
        let list_host = cx.entity().clone();
        header = header.child(
            segmented_track(cx)
                .child(segment_item(
                    "hub-layout-grid",
                    "Grid",
                    active_layout == HubDisplayMode::Grid,
                    cx,
                    move |_, _, cx| {
                        grid_host.update(cx, |this, cx| on_layout(HubDisplayMode::Grid, this, cx));
                    },
                ))
                .child(segment_item(
                    "hub-layout-list",
                    "List",
                    active_layout == HubDisplayMode::List,
                    cx,
                    move |_, _, cx| {
                        list_host.update(cx, |this, cx| on_layout(HubDisplayMode::List, this, cx));
                    },
                )),
        );
    }

    let body = if !has_projects {
        div()
            .w_full()
            .flex()
            .justify_center()
            .pt_6()
            .child(render_empty_hub(
                move |window, cx| {
                    host_new.update(cx, |this, cx| on_new(this, window, cx));
                },
                cx,
            ))
            .into_any_element()
    } else {
        match active_layout {
            HubDisplayMode::Grid => render_project_grid(
                &cards,
                move |id, _window, cx| {
                    host_open.update(cx, |this, cx| on_open(id, this, cx));
                },
                move |window, cx| {
                    host_new_dashed.update(cx, |this, cx| on_new(this, window, cx));
                },
                cx,
            )
            .into_any_element(),
            HubDisplayMode::List => render_project_list(
                &cards,
                move |id, _window, cx| {
                    host_open.update(cx, |this, cx| on_open(id, this, cx));
                },
                cx,
            )
            .into_any_element(),
        }
    };

    let container_max_w = if has_projects && active_layout == HubDisplayMode::List {
        list::LIST_MAX_W
    } else {
        metrics::MAX_HUB_W
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .size_full()
        .px_6()
        .py_5()
        .pb_10()
        .overflow_y_scrollbar()
        .child(
            div()
                .w_full()
                .max_w(px(container_max_w))
                .flex()
                .flex_col()
                .gap_4()
                .child(header)
                .child(body),
        )
}
