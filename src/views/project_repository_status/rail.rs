//! Dense Fork/Tower-style left rail for Repositories view (`284px` fixed width).

use super::types::{
    BadgeTone, RailCounts, RailFilterCb, RepoKeyCb, RepoRailFilter, VirtualRowData,
};
use crate::components::avatar::repo_icon_with_provider;
use crate::components::motion_button::Button;
use crate::styles::metrics;
use crate::styles::theme::is_dark_theme;
use crate::workspace_sources::RepoKey;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, black, div, px,
    transparent_black, uniform_list, white,
};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

pub(super) struct RailRenderProps {
    pub rows: Vec<VirtualRowData>,
    pub counts: RailCounts,
    pub filter: RepoRailFilter,
    pub has_search_query: bool,
    pub search_input: Entity<InputState>,
    pub list_scroll: UniformListScrollHandle,
    pub visible_keys_sink: Arc<Mutex<HashSet<RepoKey>>>,
    pub rail_focus: FocusHandle,
    pub on_select: RepoKeyCb,
    pub on_set_filter: RailFilterCb,
}

pub(super) fn render_repo_rail(props: RailRenderProps, cx: &App) -> impl IntoElement + use<> {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let hover_bg = if is_dark {
        white().opacity(0.045)
    } else {
        black().opacity(0.04)
    };
    let selected_bg = if is_dark {
        white().opacity(0.085)
    } else {
        black().opacity(0.065)
    };
    let track_bg = if is_dark {
        black().opacity(0.32)
    } else {
        cx.theme().muted
    };
    let track_border = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.075)
    };

    let ok_color = cx.theme().success;
    let warn_color = cx.theme().warning;
    let bad_color = cx.theme().danger;
    let muted_color = cx.theme().muted_foreground;
    let fg_color = cx.theme().foreground;
    let accent_color = cx.theme().primary;
    let sidebar_bg = cx.theme().secondary;

    let count = props.rows.len();
    let is_filtered = props.filter != RepoRailFilter::All || props.has_search_query;
    let summary_text = build_summary_line(props.counts, count, is_filtered);

    let filter_track = render_filter_segmented(
        props.filter,
        props.counts,
        track_bg,
        track_border,
        is_dark,
        fg_color,
        muted_color,
        sidebar_bg,
        props.on_set_filter.clone(),
    );

    let body = if props.rows.is_empty() {
        let on_clear = props.on_set_filter;
        let show_clear_filter = props.filter != RepoRailFilter::All;
        if let Ok(mut guard) = props.visible_keys_sink.try_lock() {
            guard.clear();
        }
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .px_4()
            .child(
                div()
                    .text_size(px(12.))
                    .font_medium()
                    .text_color(fg_color)
                    .child("No matching repositories"),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(muted_color)
                    .child(if show_clear_filter {
                        "Try another status filter or clear search."
                    } else {
                        "Try a different name, owner, or description."
                    }),
            )
            .when(show_clear_filter, |d| {
                d.child(
                    Button::new("repo-rail-clear-filter")
                        .label("Show all")
                        .compact()
                        .outline()
                        .on_click(move |_, window, cx| on_clear(RepoRailFilter::All, window, cx)),
                )
            })
            .into_any_element()
    } else {
        let rows_for_list = props.rows;
        let visible_sink = Arc::clone(&props.visible_keys_sink);
        let on_select = props.on_select;
        let rail_focus = props.rail_focus;

        uniform_list(
            "repo-virtual-rail-list",
            count,
            move |range: std::ops::Range<usize>, _window, _cx| {
                let mut vis = HashSet::with_capacity(range.len());
                let mut items = Vec::with_capacity(range.len());
                for idx in range {
                    let Some(row) = rows_for_list.get(idx) else {
                        continue;
                    };
                    vis.insert(row.key.clone());
                    let row_key = row.key.clone();
                    let is_active = row.is_active;
                    let on_select = on_select.clone();
                    let focus = rail_focus.clone();
                    let badge_color = match row.badge_tone {
                        BadgeTone::Success => ok_color,
                        BadgeTone::Warning => warn_color,
                        BadgeTone::Danger => bad_color,
                        BadgeTone::Muted => muted_color,
                    };
                    let mut meta = format!("{} · {}", row.owner_handle, row.branch);
                    if let Some(ref ver) = row.version_tag {
                        meta.push_str(&format!(" · {ver}"));
                    }

                    let el = div()
                        .id(format!("repo-rail-row-{idx}"))
                        .relative()
                        .cursor_pointer()
                        .w_full()
                        .h(px(52.))
                        .px(px(10.))
                        .border_b_1()
                        .border_color(divider)
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .bg(if is_active {
                            selected_bg
                        } else {
                            transparent_black()
                        })
                        .when(is_active, |d| {
                            d.debug_selector(|| "repo-row-active".into()).child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .bottom_0()
                                    .w(px(2.))
                                    .bg(accent_color),
                            )
                        })
                        .hover(move |s| {
                            if is_active {
                                s.bg(selected_bg)
                            } else {
                                s.bg(hover_bg)
                            }
                        })
                        .active(|s| s.top(px(1.)))
                        .on_click(move |_, window, cx| {
                            focus.focus(window, cx);
                            on_select(row_key.clone(), window, cx);
                        })
                        .child(repo_icon_with_provider(
                            &row.name,
                            26.,
                            row.icon_path.as_deref(),
                            Some(&row.provider),
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(px(12.5))
                                                .font_semibold()
                                                .text_color(fg_color)
                                                .truncate()
                                                .child(row.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(px(10.5))
                                                .font_medium()
                                                .whitespace_nowrap()
                                                .text_color(badge_color)
                                                .child(row.badge_label.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(muted_color)
                                        .truncate()
                                        .child(meta),
                                ),
                        );
                    items.push(el);
                }
                if let Ok(mut guard) = visible_sink.try_lock() {
                    *guard = vis;
                }
                items
            },
        )
        .size_full()
        .track_scroll(&props.list_scroll)
        .into_any_element()
    };

    div()
        .w(px(metrics::REPO_RAIL_W))
        .flex_shrink_0()
        .h_full()
        .min_h_0()
        .border_r_1()
        .border_color(divider)
        .bg(sidebar_bg)
        .flex()
        .flex_col()
        .overflow_hidden()
        .debug_selector(|| "repo-rail".into())
        .child(
            div()
                .px(px(10.))
                .py(px(9.))
                .border_b_1()
                .border_color(divider)
                .flex()
                .flex_col()
                .gap(px(7.))
                .flex_shrink_0()
                .child(Input::new(&props.search_input))
                .child(filter_track)
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(muted_color)
                        .truncate()
                        .child(summary_text),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .h_full()
                .w_full()
                .overflow_hidden()
                .child(body),
        )
}

fn build_summary_line(counts: RailCounts, shown_count: usize, is_filtered: bool) -> String {
    if is_filtered {
        return format!("{shown_count} of {} tracked", counts.total);
    }
    let mut parts = vec![format!("{} tracked", counts.total)];
    if counts.behind > 0 {
        parts.push(format!("{} behind", counts.behind));
    }
    if counts.issues > 0 {
        let unit = if counts.issues == 1 {
            "issue"
        } else {
            "issues"
        };
        parts.push(format!("{} {unit}", counts.issues));
    }
    if counts.missing > 0 {
        parts.push(format!("{} remote", counts.missing));
    }
    parts.join(" · ")
}

#[allow(clippy::too_many_arguments)]
fn render_filter_segmented(
    active: RepoRailFilter,
    counts: RailCounts,
    track_bg: gpui_kit::Hsla,
    track_border: gpui_kit::Hsla,
    is_dark: bool,
    fg_color: gpui_kit::Hsla,
    muted_color: gpui_kit::Hsla,
    light_surface: gpui_kit::Hsla,
    on_set_filter: RailFilterCb,
) -> impl IntoElement {
    let active_bg = if is_dark {
        white().opacity(0.13)
    } else {
        light_surface
    };
    let active_border = if is_dark {
        white().opacity(0.11)
    } else {
        black().opacity(0.09)
    };
    let hover_bg = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.05)
    };

    let options = [
        (RepoRailFilter::All, "All".to_string(), "repo-filter-all"),
        (
            RepoRailFilter::Behind,
            if counts.behind > 0 {
                format!("Behind {}", counts.behind)
            } else {
                "Behind".to_string()
            },
            "repo-filter-behind",
        ),
        (
            RepoRailFilter::Issues,
            if counts.issues > 0 {
                format!("Issues {}", counts.issues)
            } else {
                "Issues".to_string()
            },
            "repo-filter-issues",
        ),
        (
            RepoRailFilter::Clean,
            "Clean".to_string(),
            "repo-filter-clean",
        ),
    ];

    let mut track = div()
        .w_full()
        .flex()
        .items_center()
        .gap_0p5()
        .p(px(2.))
        .rounded(px(7.))
        .bg(track_bg)
        .border_1()
        .border_color(track_border);

    for (filter, label, id) in options {
        let is_sel = active == filter;
        let on_set = on_set_filter.clone();
        let mut item = div()
            .id(id)
            .flex_1()
            .min_w_0()
            .h(px(22.))
            .px(px(4.))
            .rounded(px(5.))
            .border_1()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.5))
            .whitespace_nowrap()
            .truncate()
            .on_click(move |_, window, cx| on_set(filter, window, cx));

        item = if is_sel {
            item.cursor_default()
                .bg(active_bg)
                .border_color(active_border)
                .font_semibold()
                .text_color(fg_color)
        } else {
            item.cursor_pointer()
                .border_color(transparent_black())
                .font_medium()
                .text_color(muted_color)
                .hover(move |s| s.bg(hover_bg).text_color(fg_color))
        };

        track = track.child(item.child(label));
    }

    track
}
