//! Release shelf backed by fetched provider data and ArtCraft application catalog.

mod queue;
mod table;

pub(crate) use queue::{DownloadQueueProps, render_download_queue};

use crate::components::badge::tabular_nums;
use crate::components::icons::{
    alert_circle_icon, check_icon, chevron_down_icon, download_icon, folder_icon, refresh_icon,
};
use crate::components::motion_button::Button;
use crate::styles::theme::is_dark_theme;
use crate::styles::{CssExt as _, metrics};
use crate::workspace_releases::ReleaseViewState;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    ScrollHandle, StatefulInteractiveElement as _, Styled as _, Window, anchored, black, deferred,
    div, point, px, white,
};
use release_desk_store::workspace_releases::{
    RELEASE_ASSET_TYPES, ReleaseAssetType, release_asset_type, release_asset_type_for_extension,
};
use std::collections::HashSet;
use table::{
    COL_ACTION_W, COL_APP_MIN_W, COL_CHEVRON_W, COL_LATEST_W, COL_LOCAL_W, COL_RELEASED_W,
    COL_STATUS_W, bulk_download_requests, format_failure_summary, render_releases_table,
    render_table_header,
};

fn available_release_types(
    state: &ReleaseViewState,
    selected: &str,
) -> Vec<&'static ReleaseAssetType> {
    let mut available = Vec::new();
    if let Some(repositories) = state.repositories() {
        for repository in repositories {
            let Ok(releases) = &repository.result else {
                continue;
            };
            for release in releases {
                if release.is_draft {
                    continue;
                }
                for asset in &release.assets {
                    if let Some(kind) = release_asset_type(&asset.name) {
                        if !available.iter().any(|existing: &&ReleaseAssetType| {
                            existing.extension == kind.extension
                        }) {
                            available.push(kind);
                        }
                    }
                }
            }
        }
    }
    if let Some(kind) = release_asset_type_for_extension(selected) {
        if !available
            .iter()
            .any(|existing: &&ReleaseAssetType| existing.extension == kind.extension)
        {
            available.push(kind);
        }
    }
    available.sort_by_key(|kind| {
        RELEASE_ASSET_TYPES
            .iter()
            .position(|candidate| candidate.extension == kind.extension)
            .unwrap_or(usize::MAX)
    });
    available
}

fn empty_state_icon(
    icon: impl IntoElement,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    div()
        .w(px(38.))
        .h(px(38.))
        .rounded(px(10.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.muted)
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme.muted_foreground)
        .child(icon)
}

/// Table-matched skeleton preserving exact column widths so loading never jumps layout.
fn render_table_skeleton(
    selected_label: &str,
    row_count: usize,
    caption: Option<String>,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    let is_dark = is_dark_theme(theme);
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let bar_strong = theme.muted;
    let bar_soft = theme.muted.opacity(0.65);

    let mut table = div()
        .w_full()
        .rounded(px(9.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(render_table_header(selected_label, theme));

    if let Some(text) = caption {
        table = table.child(
            div()
                .w_full()
                .px_3()
                .py_1p5()
                .border_b_1()
                .border_color(divider)
                .bg(theme.muted.opacity(0.35))
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .child(text),
        );
    }

    for idx in 0..row_count {
        let mut row = div()
            .w_full()
            .px_3()
            .py(px(9.))
            .flex()
            .items_center()
            .gap_2()
            .child(div().w(px(COL_CHEVRON_W)).flex_shrink_0())
            .child(
                div()
                    .flex_1()
                    .min_w(px(COL_APP_MIN_W))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(
                        div()
                            .w(px(26.))
                            .h(px(26.))
                            .flex_shrink_0()
                            .rounded(px(6.))
                            .bg(bar_strong),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .h(px(11.))
                                    .w(px(if idx % 2 == 0 { 108. } else { 86. }))
                                    .rounded(px(4.))
                                    .bg(bar_strong),
                            )
                            .child(div().h(px(9.)).w(px(62.)).rounded(px(4.)).bg(bar_soft)),
                    ),
            )
            .child(
                div()
                    .w(px(COL_LOCAL_W))
                    .flex_shrink_0()
                    .child(div().h(px(10.)).w(px(96.)).rounded(px(4.)).bg(bar_soft)),
            )
            .child(
                div()
                    .w(px(COL_LATEST_W))
                    .flex_shrink_0()
                    .child(div().h(px(10.)).w(px(104.)).rounded(px(4.)).bg(bar_strong)),
            )
            .child(
                div()
                    .w(px(COL_RELEASED_W))
                    .flex_shrink_0()
                    .child(div().h(px(10.)).w(px(44.)).rounded(px(4.)).bg(bar_soft)),
            )
            .child(
                div()
                    .w(px(COL_STATUS_W))
                    .flex_shrink_0()
                    .child(div().h(px(18.)).w(px(58.)).rounded_full().bg(bar_soft)),
            )
            .child(
                div()
                    .w(px(COL_ACTION_W))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .child(
                        div()
                            .h(px(26.))
                            .w(px(90.))
                            .rounded(px(metrics::RADIUS_CONTROL))
                            .bg(bar_soft),
                    ),
            );
        if idx + 1 < row_count {
            row = row.border_b_1().border_color(divider);
        }
        table = table.child(row);
    }

    table
}

fn bulk_button_label(bulk_count: usize, loaded_with_matches: bool) -> String {
    if bulk_count > 1 {
        format!("Download all ({bulk_count})")
    } else if bulk_count == 1 {
        "Download (1)".to_string()
    } else if loaded_with_matches {
        "Up to date".to_string()
    } else {
        "Download".to_string()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ReleaseShelfControls<'a> {
    pub busy: bool,
    pub downloading: &'a HashSet<String>,
    pub expanded_rows: &'a HashSet<String>,
    pub project_id: u128,
    pub(crate) queue: &'a [crate::release_queue::DownloadJob],
    pub queue_open: bool,
    pub extension: &'a str,
    pub type_menu_open: bool,
    pub scroll_handle: &'a ScrollHandle,
    pub queue_scroll_handle: &'a ScrollHandle,
    pub scroll_generation: &'a std::rc::Rc<std::cell::Cell<u64>>,
}

pub type ReleaseDownloadRequest = (String, String, String, String, String, String, Option<u64>);

/// Render the bounded `940px` expandable Releases table matching `docs/redesign-app.html`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_live_releases<T: 'static>(
    state: &ReleaseViewState,
    controls: ReleaseShelfControls<'_>,
    window: &Window,
    cx: &Context<T>,
    on_refresh: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    on_toggle_type_menu: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_select_type: impl Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    on_download: impl Fn(
        String,
        String,
        String,
        String,
        String,
        String,
        Option<u64>,
        &mut T,
        &mut Window,
        &mut Context<T>,
    ) + Copy
    + 'static,
    on_download_all: impl Fn(Vec<ReleaseDownloadRequest>, &mut T, &mut Window, &mut Context<T>)
    + Copy
    + 'static,
    on_toggle_expand: impl Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    on_toggle_queue: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_cancel_queue_item: impl Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    on_clear_completed_queue: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let ReleaseShelfControls {
        busy,
        downloading,
        expanded_rows,
        project_id,
        queue,
        queue_open,
        extension,
        type_menu_open,
        scroll_handle,
        queue_scroll_handle,
        scroll_generation,
    } = controls;
    let _ = scroll_generation;

    let is_loading = matches!(state, ReleaseViewState::Loading);
    let available_types = available_release_types(state, extension);
    let can_switch_type = !is_loading && available_types.len() > 1;
    let selected_type = release_asset_type_for_extension(extension);
    let selected_label = selected_type
        .map(|kind| kind.label.to_string())
        .unwrap_or_else(|| extension.to_ascii_uppercase());
    let bulk_requests = bulk_download_requests(state);
    let bulk_count = bulk_requests.len();
    let has_project_queue = queue.iter().any(|job| job.project_id == project_id);

    // Pre-build table content so header subtitle and toolbar CTA reflect real state.
    let (content_el, subtitle_text, loaded_with_matches) = match state {
        ReleaseViewState::NotLoaded => (
            div()
                .css_empty_state(cx.theme())
                .child(empty_state_icon(download_icon(), cx.theme()))
                .child(
                    div()
                        .font_semibold()
                        .text_size(px(14.))
                        .child("Check for downloadable releases"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .text_center()
                        .child("Inspect published installers for your tracked repositories."),
                )
                .child(
                    Button::new("shelf-initial-refresh")
                        .icon(refresh_icon())
                        .label("Check releases")
                        .primary()
                        .on_click(
                            cx.listener(move |this, _, window, cx| on_refresh(this, window, cx)),
                        ),
                )
                .into_any_element(),
            format!("Compare installed and latest {selected_label} installers."),
            false,
        ),
        ReleaseViewState::Loading => (
            render_table_skeleton(&selected_label, 5, None, cx.theme()).into_any_element(),
            format!("Checking {selected_label} releases across tracked repositories…"),
            false,
        ),
        ReleaseViewState::Loaded { repositories, .. } if repositories.is_empty() => (
            div()
                .css_empty_state(cx.theme())
                .child(empty_state_icon(folder_icon(), cx.theme()))
                .child(
                    div()
                        .font_semibold()
                        .text_size(px(14.))
                        .child("No repositories tracked"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .text_center()
                        .child(
                            "Select repositories in Sources, then return here to view releases.",
                        ),
                )
                .into_any_element(),
            "No repositories tracked in this project.".to_string(),
            false,
        ),
        ReleaseViewState::Loaded {
            repositories,
            presentations,
            extension: loaded_extension,
        } if loaded_extension != extension || presentations.len() != repositories.len() => (
            render_table_skeleton(
                &selected_label,
                repositories.len().clamp(3, 6),
                Some(format!("Preparing {selected_label} releases…")),
                cx.theme(),
            )
            .into_any_element(),
            format!("Preparing {selected_label} releases…"),
            false,
        ),
        ReleaseViewState::Loaded { .. } => {
            let (table_el, summary) = render_releases_table(
                state,
                &selected_label,
                extension,
                project_id,
                busy,
                downloading,
                expanded_rows,
                cx,
                on_download,
                on_toggle_expand,
            );
            let fetch_errors = summary.failed.len();
            if summary.matched == 0 {
                let mut empty = div()
                    .css_empty_state(cx.theme())
                    .child(empty_state_icon(
                        if fetch_errors > 0 {
                            alert_circle_icon().into_any_element()
                        } else {
                            download_icon().into_any_element()
                        },
                        cx.theme(),
                    ))
                    .child(
                        div()
                            .font_semibold()
                            .text_size(px(14.))
                            .child(format!("No {selected_label} downloads available")),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(cx.theme().muted_foreground)
                            .text_center()
                            .child(if fetch_errors > 0 {
                                format_failure_summary(&summary.failed)
                            } else {
                                "Choose another format or check releases again.".to_string()
                            }),
                    );
                if fetch_errors > 0 {
                    empty =
                        empty.child(
                            Button::new("shelf-retry-empty")
                                .icon(refresh_icon())
                                .label("Check again")
                                .outline()
                                .disabled(busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_refresh(this, window, cx)
                                })),
                        );
                }
                (
                    empty.into_any_element(),
                    format!("No matching {selected_label} installers found."),
                    false,
                )
            } else {
                let subtitle = summary
                    .subtitle()
                    .unwrap_or_else(|| format!("Showing {selected_label} releases."));
                let mut stack = div().flex().flex_col().gap_3().child(table_el);
                if !summary.failed.is_empty() {
                    stack = stack.child(
                        div()
                            .w_full()
                            .px_3()
                            .py_2()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(cx.theme().warning.opacity(0.28))
                            .bg(cx.theme().warning.opacity(if is_dark_theme(cx.theme()) {
                                0.08
                            } else {
                                0.09
                            }))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        alert_circle_icon()
                                            .w(px(13.))
                                            .h(px(13.))
                                            .text_color(cx.theme().warning),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(11.5))
                                            .text_color(cx.theme().foreground.opacity(0.88))
                                            .truncate()
                                            .child(format_failure_summary(&summary.failed)),
                                    ),
                            )
                            .child(
                                Button::new("shelf-retry-partial")
                                    .icon(refresh_icon())
                                    .label("Retry")
                                    .compact()
                                    .outline()
                                    .disabled(busy)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        on_refresh(this, window, cx)
                                    })),
                            ),
                    );
                }
                (stack.into_any_element(), subtitle, true)
            }
        }
    };

    let mut type_menu_items = div().flex().flex_col().gap_0p5();
    type_menu_items = type_menu_items.child(
        div()
            .px_2p5()
            .pt_1()
            .pb_1()
            .text_size(px(9.5))
            .font_semibold()
            .text_color(cx.theme().muted_foreground)
            .child("FORMAT"),
    );
    for kind in &available_types {
        let is_selected = kind.extension == extension;
        let kind_label = kind.label.to_string();
        let kind_extension = kind.extension.to_string();
        let mut item = div()
            .id(ElementId::Name(
                format!("release-type-{}", kind.extension).into(),
            ))
            .flex()
            .items_center()
            .justify_between()
            .px_2p5()
            .py_1p5()
            .rounded(px(5.))
            .cursor_pointer()
            .bg(if is_selected {
                cx.theme().muted
            } else {
                cx.theme().secondary
            })
            .hover(|style| style.bg(cx.theme().muted))
            .on_click(cx.listener(move |this, _, _, cx| {
                on_select_type(kind_extension.clone(), this, cx);
            }))
            .child(
                div()
                    .text_size(px(12.))
                    .font_medium()
                    .text_color(cx.theme().foreground)
                    .child(kind_label),
            );
        if is_selected {
            item = item.child(
                check_icon()
                    .w(px(12.))
                    .h(px(12.))
                    .text_color(cx.theme().primary),
            );
        }
        type_menu_items = type_menu_items.child(item);
    }

    let menu_active = type_menu_open && can_switch_type;
    let mut trigger = div()
        .id("release-type-trigger")
        .h(px(28.))
        .px_2p5()
        .rounded(px(metrics::RADIUS_CONTROL))
        .border_1()
        .border_color(if menu_active {
            cx.theme().foreground.opacity(0.26)
        } else {
            cx.theme().border
        })
        .bg(if menu_active {
            cx.theme().muted
        } else {
            cx.theme().secondary
        })
        .flex()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .text_size(px(11.5))
                .font_medium()
                .text_color(if can_switch_type {
                    cx.theme().foreground
                } else {
                    cx.theme().muted_foreground
                })
                .child(selected_label.clone()),
        );
    if can_switch_type {
        trigger = trigger
            .cursor_pointer()
            .hover(|style| style.bg(cx.theme().muted))
            .child(
                chevron_down_icon()
                    .w(px(11.))
                    .h(px(11.))
                    .text_color(if menu_active {
                        cx.theme().foreground
                    } else {
                        cx.theme().muted_foreground
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                on_toggle_type_menu(this, cx);
            }));
    }

    let mut type_selector = div().relative().flex().items_center().child(trigger);

    if menu_active {
        let viewport = window.viewport_size();
        type_selector = type_selector
            .child(
                deferred(
                    anchored()
                        .position(point(px(0.), px(0.)))
                        .snap_to_window()
                        .child(
                            div()
                                .id("release-type-backdrop")
                                .occlude()
                                .w(viewport.width)
                                .h(viewport.height)
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_toggle_type_menu(this, cx);
                                })),
                        ),
                )
                .priority(9),
            )
            .child(
                deferred(
                    div()
                        .occlude()
                        .absolute()
                        .top_full()
                        .right_0()
                        .mt_1p5()
                        .w(px(164.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary)
                        .shadow_lg()
                        .p_1()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                        .child(type_menu_items),
                )
                .priority(10),
            );
    }

    let scroll_handle = scroll_handle.clone();
    let bulk_label = bulk_button_label(bulk_count, loaded_with_matches);
    let bulk_icon = if loaded_with_matches && bulk_count == 0 {
        check_icon()
    } else {
        download_icon()
    };

    let inner = div()
        .w_full()
        .max_w(px(metrics::MAX_RELEASES_W))
        .flex()
        .flex_col()
        .gap_3p5()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .min_w_0()
                        .child(div().text_size(px(18.)).font_semibold().child("Releases"))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_features(tabular_nums())
                                .text_color(cx.theme().muted_foreground)
                                .child(subtitle_text),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(type_selector)
                        .child(
                            Button::new("refresh-releases")
                                .icon(refresh_icon())
                                .label(if busy || is_loading {
                                    "Checking…"
                                } else {
                                    "Check"
                                })
                                .outline()
                                .disabled(busy || is_loading)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_refresh(this, window, cx)
                                })),
                        )
                        .child(
                            Button::new("download-all-releases")
                                .icon(bulk_icon)
                                .label(bulk_label)
                                .primary()
                                .disabled(busy || bulk_requests.is_empty())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_download_all(bulk_requests.clone(), this, window, cx);
                                })),
                        ),
                ),
        )
        .child(content_el);

    let body = div()
        .id("release-list-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .px_6()
        .py_5()
        .pb(px(if has_project_queue { 64. } else { 40. }))
        .overflow_y_scroll()
        .track_scroll(&scroll_handle)
        .child(inner);

    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(body)
        .vertical_scrollbar(&scroll_handle)
        .child(render_download_queue(
            DownloadQueueProps {
                queue,
                project_id,
                open: queue_open,
                scroll_handle: queue_scroll_handle,
            },
            window,
            cx,
            on_toggle_queue,
            on_cancel_queue_item,
            on_clear_completed_queue,
        ))
}

#[cfg(test)]
mod tests {
    use super::bulk_button_label;

    #[test]
    fn bulk_button_label_clarifies_count_and_up_to_date_state() {
        assert_eq!(bulk_button_label(0, false), "Download");
        assert_eq!(bulk_button_label(0, true), "Up to date");
        assert_eq!(bulk_button_label(1, true), "Download (1)");
        assert_eq!(bulk_button_label(4, true), "Download all (4)");
    }
}
