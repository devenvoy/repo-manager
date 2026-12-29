//! App Store discovery and application detail views.

mod cards;
mod detail;

use crate::components::badge::tabular_nums;
use crate::components::icons::{close_icon, refresh_icon, store_icon};
use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::controllers::store_controller::{StoreActivity, StoreFilter, StoreSort};
use crate::store_catalog::StoreApp;
use crate::styles::metrics;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{icon_ring_color, is_dark_theme, modal_scrim_color};
use cards::{render_app_card, render_spotlight, render_store_skeleton};
use detail::{preview_label, preview_well_bg, render_detail};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    App, Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    ObjectFit, ParentElement as _, RenderOnce, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Window, black, div, img, px, white,
};
use release_desk_core::app_catalog::AppActionState;
use std::rc::Rc;
use std::{collections::HashMap, path::Path};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct StoreCounts {
    updates: usize,
    installed: usize,
    available: usize,
}

fn compute_store_counts(
    listings: &[&StoreApp],
    install_states: &HashMap<String, AppActionState>,
) -> StoreCounts {
    let mut counts = StoreCounts::default();
    for item in listings {
        match install_states.get(&item.key) {
            Some(AppActionState::UpdateAvailable { .. }) => {
                counts.updates += 1;
                counts.installed += 1;
            }
            Some(AppActionState::UpToDate { .. }) => counts.installed += 1,
            Some(AppActionState::Installable) => counts.available += 1,
            None => {}
        }
    }
    counts
}

fn format_filter_label(filter: StoreFilter, count: usize) -> String {
    match (filter, count) {
        (StoreFilter::All, _) => "Discover".to_string(),
        (StoreFilter::Updates, 0) => "Updates".to_string(),
        (StoreFilter::Updates, n) => format!("Updates {n}"),
        (StoreFilter::Installed, 0) => "Installed".to_string(),
        (StoreFilter::Installed, n) => format!("Installed {n}"),
        (StoreFilter::Available, 0) => "Available".to_string(),
        (StoreFilter::Available, n) => format!("Available {n}"),
    }
}

fn matches_store_filter(filter: StoreFilter, state: Option<&AppActionState>) -> bool {
    match filter {
        StoreFilter::All => true,
        StoreFilter::Installed => state.is_some_and(AppActionState::is_installed),
        StoreFilter::Updates => state.is_some_and(AppActionState::requires_update),
        StoreFilter::Available => matches!(state, Some(AppActionState::Installable)),
    }
}

fn collect_categories(listings: &[&StoreApp]) -> Vec<String> {
    let mut categories = vec!["All".to_string()];
    for item in listings {
        let value = item.display_category();
        let trimmed = value.trim();
        if !trimmed.is_empty() && !categories.iter().any(|existing| existing == trimmed) {
            categories.push(trimmed.to_string());
        }
    }
    categories[1..].sort_by(|a, b| match (a == "Other", b == "Other") {
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        _ => a.cmp(b),
    });
    categories
}

fn resolve_active_category<'a>(requested: &'a str, categories: &[String]) -> &'a str {
    if categories.iter().any(|c| c == requested) {
        requested
    } else {
        "All"
    }
}

fn sort_store_items(items: &mut [&StoreApp], sort: StoreSort) {
    match sort {
        StoreSort::Name => items.sort_by_key(|item| item.display_name().to_lowercase()),
        StoreSort::RecentlyUpdated => items.sort_by(|a, b| {
            let a_date = a
                .platform_release()
                .and_then(|release| release.published_at.as_deref());
            let b_date = b
                .platform_release()
                .and_then(|release| release.published_at.as_deref());
            b_date.cmp(&a_date).then_with(|| {
                a.display_name()
                    .to_lowercase()
                    .cmp(&b.display_name().to_lowercase())
            })
        }),
    }
}

fn featured_sort_key(item: &StoreApp) -> (Option<&str>, std::cmp::Reverse<String>) {
    (
        item.platform_release()
            .and_then(|release| release.published_at.as_deref()),
        std::cmp::Reverse(item.display_name().to_lowercase()),
    )
}

fn select_featured_app<'a>(
    visible: &[&'a StoreApp],
    install_states: &HashMap<String, AppActionState>,
) -> Option<&'a StoreApp> {
    visible
        .iter()
        .copied()
        .filter(|item| {
            install_states
                .get(&item.key)
                .is_some_and(AppActionState::requires_update)
        })
        .max_by_key(|item| featured_sort_key(item))
        .or_else(|| {
            visible
                .iter()
                .copied()
                .max_by_key(|item| featured_sort_key(item))
        })
}

fn empty_state_copy(
    filter: StoreFilter,
    query: &str,
    active_category: &str,
) -> (&'static str, String) {
    let trimmed = query.trim();
    if !trimmed.is_empty() {
        return (
            "No matching apps",
            format!("Nothing in this view matches \"{trimmed}\"."),
        );
    }
    if active_category != "All" {
        return (
            "No apps in this category",
            format!("No apps matched {active_category} with the current filter."),
        );
    }
    match filter {
        StoreFilter::Updates => (
            "All caught up",
            "Every installed app from your projects is on its latest release.".to_string(),
        ),
        StoreFilter::Installed => (
            "Nothing installed yet",
            "Install any app from Discover to open and update it here.".to_string(),
        ),
        StoreFilter::Available => (
            "Everything is installed",
            "All available releases for this platform are already installed.".to_string(),
        ),
        StoreFilter::All => (
            "No apps match this view",
            "Try clearing your filters or refreshing the catalog.".to_string(),
        ),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_store<
    T: 'static,
    FSelect: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FAction: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FRelease: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FBack: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FCategory: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FFilter: Fn(StoreFilter, &mut T, &mut Context<T>) + Copy + 'static,
    FSort: Fn(StoreSort, &mut T, &mut Context<T>) + Copy + 'static,
    FRefresh: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FPreview: Fn(usize, &mut T, &mut Context<T>) + Copy + 'static,
>(
    items: &[StoreApp],
    selected_app_id: Option<&str>,
    selected_release: Option<&str>,
    search: &Entity<InputState>,
    category: &str,
    filter: StoreFilter,
    sort: StoreSort,
    install_states: &HashMap<String, AppActionState>,
    busy: bool,
    activities: &HashMap<String, StoreActivity>,
    cx: &Context<T>,
    on_select: FSelect,
    on_action: FAction,
    on_release: FRelease,
    on_back: FBack,
    on_category: FCategory,
    on_filter: FFilter,
    on_sort: FSort,
    on_refresh: FRefresh,
    on_preview: FPreview,
) -> impl IntoElement {
    let listings: Vec<&StoreApp> = items.iter().filter(|item| item.is_app_listing()).collect();
    if let Some(item) =
        selected_app_id.and_then(|id| listings.iter().copied().find(|item| item.key == id))
    {
        return render_detail(
            item,
            selected_release,
            install_states.get(&item.key),
            activities.get(&item.key).copied(),
            cx,
            on_action,
            on_release,
            on_back,
            on_preview,
        )
        .into_any_element();
    }

    let query = search.read(cx).value().trim().to_lowercase();
    let categories = collect_categories(&listings);
    let active_category = resolve_active_category(category, &categories);
    let mut visible: Vec<&StoreApp> = listings
        .iter()
        .copied()
        .filter(|item| {
            (active_category == "All" || item.display_category().trim() == active_category)
                && matches_store_filter(filter, install_states.get(&item.key))
                && (query.is_empty()
                    || item.display_name().to_lowercase().contains(&query)
                    || item.description.to_lowercase().contains(&query)
                    || item.display_category().to_lowercase().contains(&query)
                    || item.project_name.to_lowercase().contains(&query))
        })
        .collect();
    sort_store_items(&mut visible, sort);
    let is_filtered = filter != StoreFilter::All || !query.is_empty() || active_category != "All";
    let show_spotlight = !is_filtered;
    let featured = if show_spotlight {
        select_featured_app(&visible, install_states)
    } else {
        None
    };
    let counts = compute_store_counts(&listings, install_states);
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);

    let mut status_tabs = segmented_track(cx).font_features(tabular_nums());
    for (choice, count) in [
        (StoreFilter::All, 0),
        (StoreFilter::Updates, counts.updates),
        (StoreFilter::Installed, counts.installed),
        (StoreFilter::Available, counts.available),
    ] {
        status_tabs = status_tabs.child(segment_item(
            format!("store-tab-{choice:?}"),
            format_filter_label(choice, count),
            filter == choice,
            cx,
            cx.listener(move |this, _, _, cx| on_filter(choice, this, cx)),
        ));
    }

    let show_categories = categories.len() > 2;
    let mut category_tabs = segmented_track(cx).flex_wrap();
    for value in &categories {
        let selected = value == active_category;
        let id = format!("store-category-{value}");
        let selected_value = value.clone();
        category_tabs = category_tabs.child(segment_item(
            id,
            value.clone(),
            selected,
            cx,
            cx.listener(move |this, _, _, cx| on_category(selected_value.clone(), this, cx)),
        ));
    }

    let mut cards = div().flex().flex_wrap().items_stretch().gap_3();
    for item in visible.iter().copied() {
        cards = cards.child(render_app_card(
            item,
            install_states.get(&item.key),
            activities.get(&item.key).copied(),
            cx,
            on_select,
            on_action,
        ));
    }

    let search_for_clear = search.clone();
    let body = if busy && listings.is_empty() {
        render_store_skeleton(cx).into_any_element()
    } else if listings.is_empty() {
        div()
            .w_full()
            .flex()
            .justify_center()
            .pt_4()
            .child(
                div()
                    .w_full()
                    .max_w(px(520.))
                    .p_7()
                    .rounded(px(metrics::RADIUS_CARD))
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.secondary)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3p5()
                    .child(
                        div()
                            .relative()
                            .w(px(42.))
                            .h(px(42.))
                            .rounded(px(10.))
                            .bg(theme.background)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(theme.foreground.opacity(0.82))
                            .child(store_icon().w(px(19.)).h(px(19.)))
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(px(10.))
                                    .border_1()
                                    .border_color(icon_ring_color(is_dark)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .text_center()
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("No apps yet"),
                            )
                            .child(
                                div()
                                    .max_w(px(380.))
                                    .text_size(px(12.))
                                    .text_color(theme.muted_foreground)
                                    .child(
                                        "Open a project's Releases page or refresh to discover runnable apps from your tracked repositories.",
                                    ),
                            ),
                    )
                    .child(
                        Button::new("store-empty-refresh")
                            .icon(refresh_icon().w(px(13.)).h(px(13.)))
                            .label("Refresh Catalog")
                            .primary()
                            .loading(busy)
                            .on_click(cx.listener(move |this, _, _, cx| on_refresh(this, cx))),
                    ),
            )
            .into_any_element()
    } else if visible.is_empty() {
        let (title, description) = empty_state_copy(filter, &query, active_category);
        let mut empty_card = div()
            .w_full()
            .p_7()
            .rounded(px(metrics::RADIUS_CARD))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .flex()
            .flex_col()
            .items_center()
            .gap_2p5()
            .text_center()
            .child(
                div()
                    .text_size(px(14.))
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child(title),
            )
            .child(
                div()
                    .max_w(px(380.))
                    .text_size(px(12.))
                    .text_color(theme.muted_foreground)
                    .child(description),
            );
        if is_filtered {
            empty_card = empty_card.child(
                div().pt_1().child(
                    Button::new("store-clear-filters")
                        .label("Show all apps")
                        .outline()
                        .compact()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            search_for_clear.update(cx, |input, cx| {
                                input.set_value("", window, cx);
                            });
                            on_filter(StoreFilter::All, this, cx);
                            on_category("All".to_string(), this, cx);
                        })),
                ),
            );
        }
        empty_card.into_any_element()
    } else {
        cards.into_any_element()
    };

    let mut header_actions = div().flex().items_center().flex_wrap().gap_2();
    if !listings.is_empty() {
        header_actions = header_actions.child(status_tabs);
    }
    header_actions = header_actions.child(
        Button::new("refresh-store")
            .icon(refresh_icon().w(px(13.)).h(px(13.)))
            .label(if busy { "Refreshing…" } else { "Refresh" })
            .outline()
            .loading(busy)
            .tooltip("Refresh releases and app catalog")
            .on_click(cx.listener(move |this, _, _, cx| on_refresh(this, cx))),
    );

    let mut container = div()
        .w_full()
        .max_w(px(metrics::MAX_STORE_W))
        .px_6()
        .py_5()
        .pb_8()
        .flex()
        .flex_col()
        .gap_4()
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
                                .text_color(theme.foreground)
                                .child("App Store"),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.muted_foreground)
                                .child("Install runnable releases from your tracked projects."),
                        ),
                )
                .child(header_actions),
        );

    if let Some(item) = featured {
        container = container.child(render_spotlight(
            item,
            install_states.get(&item.key),
            activities.get(&item.key).copied(),
            cx,
            on_select,
            on_action,
        ));
    }

    if !listings.is_empty() {
        let mut left_controls = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_2()
            .child(div().w(px(210.)).child(Input::new(search)));
        if show_categories {
            left_controls = left_controls.child(category_tabs);
        }

        let mut right_controls = div().flex().items_center().gap_2().flex_shrink_0();
        if is_filtered {
            right_controls = right_controls.child(
                div()
                    .text_size(px(11.))
                    .font_features(tabular_nums())
                    .text_color(theme.muted_foreground)
                    .whitespace_nowrap()
                    .child(format!("{} of {}", visible.len(), listings.len())),
            );
        }
        right_controls = right_controls.child(
            segmented_track(cx)
                .child(segment_item(
                    "sort-store-name",
                    "Name",
                    sort == StoreSort::Name,
                    cx,
                    cx.listener(move |this, _, _, cx| on_sort(StoreSort::Name, this, cx)),
                ))
                .child(segment_item(
                    "sort-store-recent",
                    "Newest",
                    sort == StoreSort::RecentlyUpdated,
                    cx,
                    cx.listener(move |this, _, _, cx| {
                        on_sort(StoreSort::RecentlyUpdated, this, cx)
                    }),
                )),
        );

        container = container.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_2()
                .child(left_controls)
                .child(right_controls),
        );
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .size_full()
        .overflow_y_scrollbar()
        .child(container.child(body))
        .into_any_element()
}

type PreviewChangeHandler = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;

#[derive(IntoElement)]
struct StorePreviewLightbox {
    path: std::path::PathBuf,
    title: String,
    index: usize,
    count: usize,
    on_change: PreviewChangeHandler,
}

impl RenderOnce for StorePreviewLightbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus_handle = window
            .use_keyed_state("store-lightbox-focus", cx, |window, cx| {
                let handle = cx.focus_handle();
                handle.focus(window, cx);
                handle
            })
            .read(cx)
            .clone();
        if !focus_handle.contains_focused(window, cx) {
            focus_handle.focus(window, cx);
        }

        let theme = cx.theme();
        let is_dark = is_dark_theme(theme);
        let chrome_divider = if is_dark {
            white().opacity(0.065)
        } else {
            black().opacity(0.07)
        };
        let well_bg = preview_well_bg(is_dark, theme);
        let index = self.index.min(self.count.saturating_sub(1));
        let count = self.count;
        let can_prev = index > 0;
        let can_next = index + 1 < count;

        let on_close_header = self.on_change.clone();
        let on_close_backdrop = self.on_change.clone();
        let on_key = self.on_change.clone();
        let on_prev = self.on_change.clone();
        let on_next = self.on_change.clone();

        let mut sheet = div()
            .occlude()
            .id("store-lightbox-sheet")
            .relative()
            .w_full()
            .max_w(px(680.))
            .max_h_full()
            .rounded(px(metrics::RADIUS_MODAL))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .h(px(38.))
                    .px_3p5()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(chrome_divider)
                    .bg(theme.muted)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(12.5))
                            .font_semibold()
                            .font_features(tabular_nums())
                            .text_color(theme.foreground)
                            .truncate()
                            .child(self.title),
                    )
                    .child(
                        Button::new("close-store-preview")
                            .icon(close_icon().w(px(12.)).h(px(12.)))
                            .ghost()
                            .compact()
                            .tooltip("Close Preview (Esc)")
                            .on_click(move |_, window, cx| on_close_header(None, window, cx)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(220.))
                    .max_h(px(420.))
                    .w_full()
                    .p_3()
                    .bg(well_bg)
                    .child(img(self.path).size_full().object_fit(ObjectFit::Contain)),
            );

        let footer = if count > 1 {
            let mut center = div().flex().items_center().gap_2();
            if count <= 8 {
                let mut dots = div().flex().items_center().gap_1p5();
                for dot_idx in 0..count {
                    let active = dot_idx == index;
                    let on_dot = self.on_change.clone();
                    dots = dots.child(
                        div()
                            .id(format!("store-preview-dot-{dot_idx}"))
                            .cursor_pointer()
                            .w(px(if active { 14. } else { 6. }))
                            .h(px(6.))
                            .rounded_full()
                            .bg(if active {
                                theme.foreground
                            } else {
                                theme.muted_foreground.opacity(0.45)
                            })
                            .hover(|s| s.bg(theme.foreground.opacity(0.8)))
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                on_dot(Some(dot_idx), window, cx);
                            }),
                    );
                }
                center = center.child(dots);
            } else {
                center = center.child(
                    div()
                        .text_size(px(11.))
                        .font_features(tabular_nums())
                        .text_color(theme.muted_foreground)
                        .child(format!("{} of {count}", index + 1)),
                );
            }

            div()
                .px_4()
                .py_2p5()
                .flex_shrink_0()
                .border_t_1()
                .border_color(chrome_divider)
                .bg(theme.muted)
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    Button::new("previous-store-preview")
                        .label("← Prev")
                        .outline()
                        .compact()
                        .disabled(!can_prev)
                        .tooltip("Previous screenshot (←)")
                        .on_click(move |_, window, cx| {
                            if can_prev {
                                on_prev(Some(index.saturating_sub(1)), window, cx);
                            }
                        }),
                )
                .child(center)
                .child(
                    Button::new("next-store-preview")
                        .label("Next →")
                        .outline()
                        .compact()
                        .disabled(!can_next)
                        .tooltip("Next screenshot (→)")
                        .on_click(move |_, window, cx| {
                            if can_next {
                                on_next(Some(index + 1), window, cx);
                            }
                        }),
                )
        } else {
            div()
                .px_4()
                .py_2()
                .flex_shrink_0()
                .border_t_1()
                .border_color(chrome_divider)
                .bg(theme.muted)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.))
                        .font_features(tabular_nums())
                        .text_color(theme.muted_foreground)
                        .child("1 of 1"),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme.muted_foreground)
                        .child("Press Esc to close"),
                )
        };
        sheet = sheet.child(footer);

        div()
            .occlude()
            .id("store-lightbox-backdrop")
            .track_focus(&focus_handle)
            .absolute()
            .inset_0()
            .bg(modal_scrim_color(is_dark))
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, cx| on_close_backdrop(None, window, cx))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => {
                        on_key(None, window, cx);
                        cx.stop_propagation();
                    }
                    "left" if can_prev => {
                        on_key(Some(index.saturating_sub(1)), window, cx);
                        cx.stop_propagation();
                    }
                    "right" if can_next => {
                        on_key(Some(index + 1), window, cx);
                        cx.stop_propagation();
                    }
                    "left" | "right" => {
                        cx.stop_propagation();
                    }
                    _ => {}
                }
            })
            .child(animate_sheet_enter("store-lightbox-enter", sheet))
    }
}

/// Modal Quick Look-style screenshot lightbox matching `docs/redesign-app.html`.
pub fn render_store_preview<
    T: 'static,
    FChange: Fn(Option<usize>, &mut T, &mut Context<T>) + Copy + 'static,
>(
    path: &Path,
    app_name: &str,
    index: usize,
    count: usize,
    cx: &Context<T>,
    on_change: FChange,
) -> impl IntoElement {
    let clamped_index = index.min(count.saturating_sub(1));
    let label = preview_label(path).unwrap_or_else(|| "Preview".to_string());
    let title = if count > 0 {
        format!("{app_name} — {label} ({}/{count})", clamped_index + 1)
    } else {
        format!("{app_name} — {label}")
    };
    let entity = cx.entity().downgrade();
    let on_change: PreviewChangeHandler = Rc::new(
        move |next: Option<usize>, _window: &mut Window, app: &mut App| {
            let _ = entity.update(app, |this, cx| on_change(next, this, cx));
        },
    );

    StorePreviewLightbox {
        path: path.to_path_buf(),
        title,
        index: clamped_index,
        count,
        on_change,
    }
}

#[cfg(test)]
mod tests;
