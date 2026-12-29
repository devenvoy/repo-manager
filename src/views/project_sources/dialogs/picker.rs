//! `Choose Repositories` modal sheet with search, segmented filtering, and real cached icons.

use super::super::avatar::profile_image_with_theme;
use super::super::{SourceDialog, SourceFilter, matches_repository};
use super::chrome::{
    ROW_ICON_SIZE, SHEET_W, dialog_footer_bar, dialog_sheet_shell, dialog_titlebar, modal_scrim,
    row_hover_bg, row_selected_bg, subtle_divider,
};
use super::model::{
    IconMap, PickerCounts, classify_picker_badge, compute_picker_counts, icon_cache_key,
    provider_display_name, repo_row_meta, summarize_picker_footer,
};
use crate::components::avatar::repo_icon_with_provider;
use crate::components::badge::{checkbox, status_pill, tabular_nums};
use crate::components::icons::{external_link_icon, refresh_icon};
use crate::components::motion_button::{Button, focus_ring_shadow};
use crate::styles::theme::{is_dark_theme, metrics};
use crate::workspace_sources::{RepoKey, SourceRepository, WorkspaceSource};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{
    AnyElement, App, BoxShadow, ElementId, Entity, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, RenderOnce, StatefulInteractiveElement as _, Styled as _,
    Window, black, div, point, px, white,
};
use release_desk_git::DestinationKind;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const PICKER_SHEET_H: f32 = 560.;

pub(super) type IndexWindowCb = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub(super) type ToggleRepoCb = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;
pub(super) type DialogCb = Rc<dyn Fn(SourceDialog, &mut App)>;
pub(super) type OpenUrlCb = Rc<dyn Fn(String, &mut App)>;
pub(super) type NotifyHostCb = Rc<dyn Fn(&mut App)>;

#[derive(IntoElement)]
pub(super) struct SourcePickerSheet {
    pub(super) source_index: usize,
    pub(super) source: WorkspaceSource,
    pub(super) search: Entity<InputState>,
    pub(super) query: String,
    pub(super) destinations: HashMap<RepoKey, DestinationKind>,
    pub(super) icons: IconMap,
    pub(super) on_toggle: ToggleRepoCb,
    pub(super) on_refresh: IndexWindowCb,
    pub(super) on_dialog: DialogCb,
    pub(super) on_open: OpenUrlCb,
    pub(super) on_notify_host: NotifyHostCb,
}

impl RenderOnce for SourcePickerSheet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let filter_key = format!("source-picker-filter-{}", self.source_index);
        let filter_state = window.use_keyed_state(filter_key, cx, |_, _| SourceFilter::All);
        let active_filter = *filter_state.read(cx);
        let theme = cx.theme();
        let is_dark = is_dark_theme(theme);

        let counts = compute_picker_counts(&self.source, &self.destinations);
        let provider_label = provider_display_name(&self.source.provider);
        let source_index = self.source_index;

        let filtered_indices: Vec<usize> = self
            .source
            .repositories
            .iter()
            .enumerate()
            .filter_map(|(idx, repo)| {
                matches_repository(repo, &self.query, active_filter).then_some(idx)
            })
            .collect();

        let mut rows = div()
            .w_full()
            .rounded(px(metrics::RADIUS_CARD))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .overflow_hidden()
            .flex()
            .flex_col();

        let last_pos = filtered_indices.len().saturating_sub(1);
        for (pos, repo_index) in filtered_indices.iter().copied().enumerate() {
            let repo = &self.source.repositories[repo_index];
            let key = RepoKey::from_source_repo(&self.source, repo);
            let dest_kind = self
                .destinations
                .get(&key)
                .unwrap_or(&DestinationKind::Missing);
            let owner = crate::repository_git::repository_owner(&self.source, repo);
            let icon_path = self
                .icons
                .get(&icon_cache_key(&self.source.provider, owner, &repo.name))
                .map(PathBuf::as_path);

            rows = rows.child(render_picker_row(
                source_index,
                repo_index,
                &self.source,
                repo,
                dest_kind,
                icon_path,
                provider_label,
                pos == last_pos,
                self.on_toggle.clone(),
                self.on_open.clone(),
                theme,
            ));
        }

        if filtered_indices.is_empty() {
            rows = rows.child(render_picker_empty_state(
                source_index,
                self.source.repositories.is_empty(),
                &self.query,
                active_filter,
                filter_state.clone(),
                self.on_refresh.clone(),
                self.on_notify_host.clone(),
                theme,
            ));
        }

        let review_label = if counts.actionable > 0 {
            format!("Review Destinations ({})…", counts.actionable)
        } else {
            "Review Destinations…".to_string()
        };

        let on_close_title = self.on_dialog.clone();
        let on_close_done = self.on_dialog.clone();
        let on_review = self.on_dialog.clone();
        let on_refresh = self.on_refresh.clone();

        let sheet = dialog_sheet_shell(SHEET_W, theme.border, theme)
            .h(px(PICKER_SHEET_H))
            .max_h_full()
            .child(dialog_titlebar(
                format!("Choose Repositories — @{}", self.source.handle),
                theme,
                "close-repository-picker",
                move |_, cx| on_close_title(SourceDialog::Closed, cx),
            ))
            .child(render_picker_header(
                source_index,
                &self.source,
                provider_label,
                counts,
                on_refresh,
                theme,
            ))
            .child(
                div()
                    .px_4()
                    .pb_2p5()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.))
                            .child(Input::new(&self.search)),
                    )
                    .child(render_filter_segmented(
                        active_filter,
                        counts,
                        filter_state,
                        self.on_notify_host,
                        theme,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .px_4()
                    .pb_3()
                    .overflow_y_scrollbar()
                    .child(rows),
            )
            .child(
                dialog_footer_bar(theme)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_features(tabular_nums())
                            .text_size(px(11.5))
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(summarize_picker_footer(counts)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .gap_2()
                            .child(
                                Button::new("cancel-picker")
                                    .label("Done")
                                    .compact()
                                    .outline()
                                    .on_click(move |_, _, cx| {
                                        on_close_done(SourceDialog::Closed, cx)
                                    }),
                            )
                            .child(
                                Button::new("review-selected-repositories")
                                    .label(review_label)
                                    .compact()
                                    .primary()
                                    .disabled(counts.selected == 0)
                                    .on_click(move |_, _, cx| {
                                        on_review(SourceDialog::Review(source_index), cx)
                                    }),
                            ),
                    ),
            );

        modal_scrim(is_dark, "source-dialog-select", sheet)
    }
}

fn render_picker_header(
    source_index: usize,
    source: &WorkspaceSource,
    provider_label: &'static str,
    counts: PickerCounts,
    on_refresh: IndexWindowCb,
    theme: &Theme,
) -> impl IntoElement {
    div()
        .px_4()
        .pt_3()
        .pb_2()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap_2p5()
        .child(
            div()
                .flex()
                .items_center()
                .flex_1()
                .min_w_0()
                .gap_2p5()
                .child(profile_image_with_theme(source, 26., theme))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .truncate()
                                        .child(format!("@{}", source.handle)),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(theme.muted_foreground)
                                        .flex_shrink_0()
                                        .whitespace_nowrap()
                                        .child(format!("· {provider_label}")),
                                ),
                        )
                        .child(
                            div()
                                .font_features(tabular_nums())
                                .text_size(px(11.))
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(format!(
                                    "{} found · {} selected · {} cloned",
                                    counts.total, counts.selected, counts.cloned
                                )),
                        ),
                ),
        )
        .child(
            Button::new("refresh-source-modal")
                .icon(refresh_icon().w(px(14.)).h(px(14.)))
                .compact()
                .outline()
                .tooltip("Refresh repository list")
                .on_click(move |_, window, cx| on_refresh(source_index, window, cx)),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_picker_row(
    source_index: usize,
    repo_index: usize,
    source: &WorkspaceSource,
    repo: &SourceRepository,
    dest_kind: &DestinationKind,
    icon_path: Option<&Path>,
    provider_label: &'static str,
    is_last: bool,
    on_toggle: ToggleRepoCb,
    on_open: OpenUrlCb,
    theme: &Theme,
) -> impl IntoElement {
    let badge = classify_picker_badge(dest_kind, repo.selected);
    let meta = repo_row_meta(source, repo, badge.detail);
    let hover_bg = row_hover_bg(theme);
    let selected_bg = row_selected_bg(theme);

    let mut right_group = div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap_1p5()
        .child(status_pill(
            badge.label,
            badge.variant,
            badge.show_check,
            theme,
        ));

    if let Some(url) = source.repository_browser_url(repo) {
        right_group = right_group.child(
            Button::new(format!("repo-provider-{source_index}-{repo_index}"))
                .icon(
                    external_link_icon()
                        .w(px(13.))
                        .h(px(13.))
                        .text_color(theme.muted_foreground),
                )
                .compact()
                .ghost()
                .tooltip(format!("Open {} on {provider_label}", repo.name))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    on_open(url.clone(), cx);
                }),
        );
    }

    let mut row = div()
        .id(format!("pick-repo-{source_index}-{repo_index}"))
        .cursor_pointer()
        .w_full()
        .min_h(px(44.))
        .px_3()
        .py_2()
        .bg(if repo.selected {
            selected_bg
        } else {
            theme.transparent
        })
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .hover(move |s| s.bg(hover_bg))
        .on_click(move |_, window, cx| on_toggle(source_index, repo_index, window, cx))
        .child(
            div()
                .flex()
                .items_center()
                .flex_1()
                .min_w_0()
                .gap_2p5()
                .child(checkbox(repo.selected, theme))
                .child(repo_icon_with_provider(
                    &repo.name,
                    ROW_ICON_SIZE,
                    icon_path,
                    Some(&source.provider),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_semibold()
                                .text_color(theme.foreground)
                                .truncate()
                                .child(repo.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(meta),
                        ),
                ),
        )
        .child(right_group);

    if !is_last {
        row = row.border_b_1().border_color(subtle_divider(theme));
    }
    row
}

#[allow(clippy::too_many_arguments)]
fn render_picker_empty_state(
    source_index: usize,
    source_is_empty: bool,
    query: &str,
    active_filter: SourceFilter,
    filter_state: Entity<SourceFilter>,
    on_refresh: IndexWindowCb,
    on_notify_host: NotifyHostCb,
    theme: &Theme,
) -> impl IntoElement {
    let empty_msg = if source_is_empty {
        "No repositories discovered for this source yet."
    } else if !query.trim().is_empty() {
        "No repositories match your search and filter."
    } else {
        match active_filter {
            SourceFilter::Selected => "No repositories are selected yet.",
            SourceFilter::Unselected => "Every discovered repository is selected.",
            SourceFilter::All => "No repositories match your search.",
        }
    };

    let mut empty = div()
        .w_full()
        .p_6()
        .flex()
        .flex_col()
        .items_center()
        .gap_2p5()
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.muted_foreground)
                .child(empty_msg),
        );

    if !source_is_empty && active_filter != SourceFilter::All {
        empty = empty.child(
            Button::new("picker-reset-filter")
                .label("Show all repositories")
                .compact()
                .outline()
                .on_click(move |_, window, cx| {
                    filter_state.update(cx, |current, cx| {
                        *current = SourceFilter::All;
                        cx.notify();
                    });
                    on_notify_host(cx);
                    window.refresh();
                }),
        );
    } else if source_is_empty {
        empty = empty.child(
            Button::new("picker-empty-refresh")
                .icon(refresh_icon().w(px(13.)).h(px(13.)))
                .label("Refresh")
                .compact()
                .outline()
                .on_click(move |_, window, cx| on_refresh(source_index, window, cx)),
        );
    }

    empty
}

fn filter_segment_item(
    id: &'static str,
    label: String,
    active: bool,
    target: SourceFilter,
    filter_state: Entity<SourceFilter>,
    on_notify_host: NotifyHostCb,
    theme: &Theme,
) -> AnyElement {
    let is_dark = is_dark_theme(theme);
    let focus_ring = focus_ring_shadow(theme);
    let active_bg = if is_dark {
        white().opacity(0.13)
    } else {
        theme.secondary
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
    let thumb_shadows = vec![
        BoxShadow {
            color: black().opacity(if is_dark { 0.42 } else { 0.11 }),
            offset: point(px(0.), px(1.)),
            blur_radius: px(2.),
            spread_radius: px(0.),
            inset: false,
        },
        BoxShadow {
            color: white().opacity(if is_dark { 0.08 } else { 0.55 }),
            offset: point(px(0.), px(1.)),
            blur_radius: px(0.),
            spread_radius: px(0.),
            inset: true,
        },
    ];

    let item = div()
        .id(ElementId::Name(id.into()))
        .relative()
        .tab_stop(true)
        .focus_visible(move |s| s.shadow(vec![focus_ring]))
        .h(px(22.))
        .px_2()
        .rounded(px(metrics::RADIUS_CHIP))
        .border_1()
        .flex()
        .items_center()
        .justify_center()
        .font_features(tabular_nums())
        .text_size(px(11.))
        .whitespace_nowrap()
        .flex_shrink_0()
        .on_mouse_down(MouseButton::Left, |_, window, _| {
            window.prevent_default();
        })
        .on_click(move |_, window, cx| {
            let changed = filter_state.update(cx, |current, cx| {
                if *current != target {
                    *current = target;
                    cx.notify();
                    true
                } else {
                    false
                }
            });
            if changed {
                on_notify_host(cx);
                window.refresh();
            }
        });

    if active {
        item.cursor_default()
            .bg(active_bg)
            .border_color(active_border)
            .shadow(thumb_shadows)
            .font_semibold()
            .text_color(theme.foreground)
            .child(label)
            .into_any_element()
    } else {
        let fg = theme.foreground;
        item.cursor_pointer()
            .border_color(theme.transparent)
            .font_medium()
            .text_color(theme.muted_foreground)
            .hover(move |s| s.bg(hover_bg).text_color(fg))
            .active(|s| s.top(px(1.)))
            .child(label)
            .into_any_element()
    }
}

fn render_filter_segmented(
    active: SourceFilter,
    counts: PickerCounts,
    filter_state: Entity<SourceFilter>,
    on_notify_host: NotifyHostCb,
    theme: &Theme,
) -> impl IntoElement {
    let is_dark = is_dark_theme(theme);
    let track_bg = if is_dark {
        black().opacity(0.32)
    } else {
        theme.muted
    };
    let track_border = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.075)
    };

    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap_0p5()
        .p(px(2.))
        .rounded(px(7.))
        .bg(track_bg)
        .border_1()
        .border_color(track_border)
        .child(filter_segment_item(
            "source-filter-all",
            format!("All {}", counts.total),
            active == SourceFilter::All,
            SourceFilter::All,
            filter_state.clone(),
            on_notify_host.clone(),
            theme,
        ))
        .child(filter_segment_item(
            "source-filter-selected",
            format!("Selected {}", counts.selected),
            active == SourceFilter::Selected,
            SourceFilter::Selected,
            filter_state.clone(),
            on_notify_host.clone(),
            theme,
        ))
        .child(filter_segment_item(
            "source-filter-unselected",
            format!("Unselected {}", counts.unselected),
            active == SourceFilter::Unselected,
            SourceFilter::Unselected,
            filter_state,
            on_notify_host,
            theme,
        ))
}
