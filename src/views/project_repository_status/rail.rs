//! Dense Fork/Tower-style left rail for Repositories view (`284px` fixed width).

use super::types::{BadgeTone, VirtualRowData};
use crate::components::avatar::repo_icon_with_provider;
use crate::styles::metrics;
use crate::styles::theme::is_dark_theme;
use crate::workspace_sources::RepoKey;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, black, div, px,
    uniform_list, white,
};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

pub(super) struct RailProps<'a> {
    pub rows: Vec<VirtualRowData>,
    pub total_count: usize,
    pub behind_count: usize,
    pub issue_count: usize,
    pub search_input: &'a Entity<InputState>,
    pub list_scroll: &'a UniformListScrollHandle,
    pub visible_keys_sink: &'a Arc<Mutex<HashSet<RepoKey>>>,
}

pub(super) fn render_repo_rail<
    T: 'static,
    FSelect: Fn(RepoKey, &mut T, &mut Context<T>) + Copy + 'static,
>(
    props: RailProps<'_>,
    cx: &Context<T>,
    on_select: FSelect,
) -> impl IntoElement {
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
        black().opacity(0.07)
    };

    let ok_color = cx.theme().success;
    let warn_color = cx.theme().warning;
    let bad_color = cx.theme().danger;
    let muted_color = cx.theme().muted_foreground;
    let fg_color = cx.theme().foreground;
    let accent_color = cx.theme().primary;

    let count = props.rows.len();
    let rows_for_list = props.rows;
    let visible_sink = Arc::clone(props.visible_keys_sink);
    let summary_text = format!(
        "{} tracked · {} behind{}",
        props.total_count,
        props.behind_count,
        if props.issue_count > 0 {
            format!(" · {} issues", props.issue_count)
        } else {
            String::new()
        }
    );

    let list_el = uniform_list(
        "repo-virtual-rail-list",
        count,
        cx.processor(move |_this, range: std::ops::Range<usize>, _window, cx| {
            let mut vis = HashSet::with_capacity(range.len());
            let mut items = Vec::with_capacity(range.len());
            for idx in range {
                let Some(row) = rows_for_list.get(idx) else {
                    continue;
                };
                vis.insert(row.key.clone());
                let row_key = row.key.clone();
                let is_active = row.is_active;
                let badge_color = match row.badge_tone {
                    BadgeTone::Success => ok_color,
                    BadgeTone::Warning => warn_color,
                    BadgeTone::Danger => bad_color,
                    BadgeTone::Muted => muted_color,
                };
                let mut meta = format!("{} · {}", row.owner_handle, row.default_branch);
                if let Some(ref ver) = row.version_tag {
                    meta.push_str(&format!(" · {ver}"));
                }

                let el = div()
                    .id(format!("repo-rail-row-{idx}"))
                    .relative()
                    .cursor_pointer()
                    .w_full()
                    .h(px(56.))
                    .px(px(10.))
                    .border_b_1()
                    .border_color(divider)
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .bg(if is_active {
                        selected_bg
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .when(is_active, |d| {
                        d.border_l_2()
                            .border_color(accent_color)
                            .debug_selector(|| "repo-row-active".into())
                    })
                    .hover(move |s| {
                        if is_active {
                            s.bg(selected_bg)
                        } else {
                            s.bg(hover_bg)
                        }
                    })
                    .active(|s| s.top(px(1.)))
                    .on_click(
                        cx.listener(move |this, _, _, cx| on_select(row_key.clone(), this, cx)),
                    )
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
        }),
    )
    .size_full()
    .track_scroll(props.list_scroll);

    div()
        .w(px(metrics::REPO_RAIL_W))
        .flex_shrink_0()
        .h_full()
        .min_h_0()
        .border_r_1()
        .border_color(divider)
        .bg(cx.theme().secondary)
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
                .gap(px(6.))
                .flex_shrink_0()
                .child(Input::new(props.search_input))
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(cx.theme().muted_foreground)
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
                .child(list_el),
        )
}
