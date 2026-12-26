//! Release shelf backed by fetched provider data and ArtCraft application catalog.

mod queue;
mod table;

pub(crate) use queue::{DownloadQueueProps, render_download_queue};

use crate::components::icons::{check_icon, chevron_down_icon, download_icon, refresh_icon};
use crate::components::motion_button::Button;
use crate::styles::{CssExt as _, metrics};
use crate::workspace_releases::ReleaseViewState;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Window, deferred, div, px,
};
use release_desk_store::workspace_releases::{
    RELEASE_ASSET_TYPES, ReleaseAssetType, release_asset_type, release_asset_type_for_extension,
};
use std::collections::HashSet;
use table::{bulk_download_requests, render_releases_table};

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

    let available_types = available_release_types(state, extension);
    let selected_type = release_asset_type_for_extension(extension);
    let selected_label = selected_type
        .map(|kind| kind.label.to_string())
        .unwrap_or_else(|| extension.to_ascii_uppercase());
    let bulk_requests = bulk_download_requests(state);
    let bulk_count = bulk_requests.len();

    let mut type_menu_items = div().flex().flex_col().gap_0p5();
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

    let mut type_selector = div().relative().flex().items_center().child(
        div()
            .id("release-type-trigger")
            .h(px(28.))
            .px_2p5()
            .rounded(px(6.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .hover(|style| style.bg(cx.theme().muted))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .text_size(px(11.5))
                    .font_medium()
                    .text_color(cx.theme().foreground)
                    .child(selected_label.clone()),
            )
            .child(
                chevron_down_icon()
                    .w(px(11.))
                    .h(px(11.))
                    .text_color(cx.theme().muted_foreground),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                on_toggle_type_menu(this, cx);
            })),
    );

    if type_menu_open && !available_types.is_empty() {
        type_selector = type_selector.child(
            deferred(
                div()
                    .child(
                        div()
                            .id("release-type-backdrop")
                            .occlude()
                            .absolute()
                            .top(px(-1000.))
                            .left(px(-2000.))
                            .w(px(5000.))
                            .h(px(5000.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_toggle_type_menu(this, cx);
                            })),
                    )
                    .child(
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
                            .child(type_menu_items),
                    ),
            )
            .priority(10),
        );
    }

    let scroll_handle = scroll_handle.clone();
    let mut inner = div()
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
                        .child(
                            div()
                                .text_size(px(18.))
                                .font_semibold()
                                .child("Releases"),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "Click a row to expand previous versions and {selected_label} filenames."
                                )),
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
                                .label(if busy || matches!(state, ReleaseViewState::Loading) {
                                    "Checking…"
                                } else {
                                    "Check"
                                })
                                .outline()
                                .disabled(busy || matches!(state, ReleaseViewState::Loading))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_refresh(this, window, cx)
                                })),
                        )
                        .child(
                            Button::new("download-all-releases")
                                .icon(download_icon())
                                .label(if bulk_count > 0 {
                                    format!("Download ({bulk_count})")
                                } else {
                                    "Download".to_string()
                                })
                                .primary()
                                .disabled(busy || bulk_requests.is_empty())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_download_all(bulk_requests.clone(), this, window, cx);
                                })),
                        ),
                ),
        );

    match state {
        ReleaseViewState::NotLoaded => {
            inner = inner.child(
                div()
                    .css_empty_state(cx.theme())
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
                                cx.listener(move |this, _, window, cx| {
                                    on_refresh(this, window, cx)
                                }),
                            ),
                    ),
            );
        }
        ReleaseViewState::Loading => {
            inner = inner.child(
                div()
                    .w_full()
                    .rounded(px(9.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(div().h(px(32.)).rounded(px(5.)).bg(cx.theme().muted))
                    .child(div().h(px(32.)).rounded(px(5.)).bg(cx.theme().muted))
                    .child(div().h(px(32.)).rounded(px(5.)).bg(cx.theme().muted))
                    .child(div().h(px(32.)).rounded(px(5.)).bg(cx.theme().muted)),
            );
        }
        ReleaseViewState::Loaded { repositories, .. } if repositories.is_empty() => {
            inner = inner.child(
                div()
                    .css_empty_state(cx.theme())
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
                            .child(
                                "Select repositories in Sources, then return here to view releases.",
                            ),
                    ),
            );
        }
        ReleaseViewState::Loaded {
            repositories,
            presentations,
            extension: loaded_extension,
        } => {
            if loaded_extension != extension || presentations.len() != repositories.len() {
                inner = inner.child(
                    div()
                        .css_empty_state(cx.theme())
                        .child(refresh_icon().w(px(16.)).h(px(16.)))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Preparing {selected_label} releases…")),
                        ),
                );
            } else {
                let (table_el, matched_any, fetch_errors) = render_releases_table(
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
                if matched_any == 0 {
                    inner = inner.child(
                        div()
                            .css_empty_state(cx.theme())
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
                                        format!("{fetch_errors} repositories could not be checked; try Check again.")
                                    } else {
                                        "Choose another format or check releases again.".to_string()
                                    }),
                            ),
                    );
                } else {
                    inner = inner.child(table_el);
                    if fetch_errors > 0 {
                        inner = inner.child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "{fetch_errors} repositories could not be checked. Click Check to retry."
                                )),
                        );
                    }
                }
            }
        }
    }

    let body = div()
        .id("release-list-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .px_6()
        .py_5()
        .pb_10()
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
        ))
}
