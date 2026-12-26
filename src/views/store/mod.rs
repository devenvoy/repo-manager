//! App Store discovery and application detail views.

mod cards;
mod detail;

use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::controllers::store_controller::{StoreActivity, StoreFilter, StoreSort};
use crate::store_catalog::StoreApp;
use crate::styles::metrics;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, modal_scrim_color};
use cards::{render_app_card, render_spotlight};
use detail::render_detail;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
    Styled as _, StyledImage as _, div, img, px,
};
use release_desk_core::app_catalog::AppActionState;
use std::{collections::HashMap, path::Path};

fn matches_store_filter(filter: StoreFilter, state: Option<&AppActionState>) -> bool {
    match filter {
        StoreFilter::All => true,
        StoreFilter::Installed => state.is_some_and(AppActionState::is_installed),
        StoreFilter::Updates => state.is_some_and(AppActionState::requires_update),
        StoreFilter::Available => matches!(state, Some(AppActionState::Installable)),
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
    let mut visible: Vec<&StoreApp> = listings
        .iter()
        .copied()
        .filter(|item| {
            (category == "All" || item.display_category() == category)
                && matches_store_filter(filter, install_states.get(&item.key))
                && (query.is_empty()
                    || item.display_name().to_lowercase().contains(&query)
                    || item.description.to_lowercase().contains(&query)
                    || item.display_category().to_lowercase().contains(&query)
                    || item.project_name.to_lowercase().contains(&query))
        })
        .collect();
    match sort {
        StoreSort::Name => visible.sort_by_key(|item| item.display_name().to_lowercase()),
        StoreSort::RecentlyUpdated => visible.sort_by(|a, b| {
            b.platform_release()
                .and_then(|release| release.published_at.as_deref())
                .cmp(
                    &a.platform_release()
                        .and_then(|release| release.published_at.as_deref()),
                )
        }),
    }
    let featured = visible
        .iter()
        .copied()
        .find(|item| {
            install_states
                .get(&item.key)
                .is_some_and(AppActionState::requires_update)
        })
        .or_else(|| {
            visible.iter().copied().max_by_key(|item| {
                item.platform_release()
                    .and_then(|release| release.published_at.as_deref())
            })
        });
    let updates = listings
        .iter()
        .filter(|item| {
            install_states
                .get(&item.key)
                .is_some_and(AppActionState::requires_update)
        })
        .count();
    let installed = listings
        .iter()
        .filter(|item| {
            install_states
                .get(&item.key)
                .is_some_and(AppActionState::is_installed)
        })
        .count();

    let mut status_tabs = segmented_track(cx);
    for (choice, label) in [
        (StoreFilter::All, "Discover".to_string()),
        (StoreFilter::Updates, format!("Updates {updates}")),
        (StoreFilter::Installed, format!("Installed {installed}")),
        (StoreFilter::Available, "Available".to_string()),
    ] {
        status_tabs = status_tabs.child(segment_item(
            format!("store-tab-{choice:?}"),
            label,
            filter == choice,
            cx,
            cx.listener(move |this, _, _, cx| on_filter(choice, this, cx)),
        ));
    }

    let mut categories = vec!["All".to_string()];
    for item in &listings {
        let value = item.display_category();
        if !categories.contains(&value) {
            categories.push(value);
        }
    }
    categories[1..].sort();
    let mut category_tabs = segmented_track(cx).flex_wrap();
    for value in categories {
        let selected = value == category;
        let id = format!("store-category-{value}");
        let selected_value = value.clone();
        category_tabs = category_tabs.child(segment_item(
            id,
            value,
            selected,
            cx,
            cx.listener(move |this, _, _, cx| on_category(selected_value.clone(), this, cx)),
        ));
    }

    let mut cards = div().flex().flex_wrap().gap_3();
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

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .size_full()
        .px_6()
        .py_5()
        .pb_8()
        .overflow_y_scrollbar()
        .child(
            div()
                .w_full()
                .max_w(px(metrics::MAX_STORE_W))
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
                                .child(div().text_size(px(18.)).font_semibold().child("App Store"))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(
                                            "Install runnable releases from your tracked projects.",
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap_2()
                                .child(status_tabs)
                                .child(
                                    Button::new("refresh-store")
                                        .label(if busy { "Refreshing…" } else { "Refresh" })
                                        .outline()
                                        .disabled(busy)
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| on_refresh(this, cx)),
                                        ),
                                ),
                        ),
                )
                .child(
                    if filter == StoreFilter::All && query.is_empty() && category == "All" {
                        featured
                            .map(|item| {
                                render_spotlight(
                                    item,
                                    install_states.get(&item.key),
                                    activities.get(&item.key).copied(),
                                    cx,
                                    on_select,
                                    on_action,
                                )
                                .into_any_element()
                            })
                            .unwrap_or_else(|| div().into_any_element())
                    } else {
                        div().into_any_element()
                    },
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_wrap()
                                .gap_2()
                                .child(div().w(px(210.)).child(Input::new(search)))
                                .child(category_tabs),
                        )
                        .child(
                            segmented_track(cx)
                                .child(segment_item(
                                    "sort-store-name",
                                    "Name",
                                    sort == StoreSort::Name,
                                    cx,
                                    cx.listener(move |this, _, _, cx| {
                                        on_sort(StoreSort::Name, this, cx)
                                    }),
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
                        ),
                )
                .child(if visible.is_empty() {
                    div()
                        .p_6()
                        .rounded(px(9.))
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary)
                        .text_size(px(12.5))
                        .text_color(cx.theme().muted_foreground)
                        .child(if busy {
                            "Finding apps across your projects…"
                        } else if listings.is_empty() {
                            "No apps saved yet. Open a project's Releases page or choose Refresh."
                        } else {
                            "No apps match this view."
                        })
                        .into_any_element()
                } else {
                    cards.into_any_element()
                }),
        )
        .into_any_element()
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
    let sheet = div()
        .occlude()
        .relative()
        .w_full()
        .max_w(px(680.))
        .rounded(px(11.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation()
        })
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .h(px(36.))
                .px_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().muted)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(12.))
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child(format!("{app_name} — Preview ({}/{count})", index + 1)),
                )
                .child(
                    Button::new("close-store-preview")
                        .label("Close")
                        .ghost()
                        .on_click(cx.listener(move |this, _, _, cx| on_change(None, this, cx))),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(400.))
                .p_3()
                .bg(cx.theme().background)
                .child(
                    img(path.to_path_buf())
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                ),
        )
        .child(
            div()
                .px_4()
                .py_2p5()
                .border_t_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().muted)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    Button::new("previous-store-preview")
                        .label("← Prev")
                        .outline()
                        .disabled(index == 0)
                        .on_click(
                            cx.listener(move |this, _, _, cx| on_change(Some(index - 1), this, cx)),
                        ),
                )
                .child(
                    Button::new("next-store-preview")
                        .label("Next →")
                        .outline()
                        .disabled(index + 1 >= count)
                        .on_click(
                            cx.listener(move |this, _, _, cx| on_change(Some(index + 1), this, cx)),
                        ),
                ),
        );

    div()
        .occlude()
        .absolute()
        .inset_0()
        .bg(modal_scrim_color(is_dark_theme(cx.theme())))
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation()
        })
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(animate_sheet_enter("store-lightbox-enter", sheet))
}

#[cfg(test)]
mod tests {
    use super::detail::{format_date, note_lines};
    use super::matches_store_filter;
    use crate::controllers::store_controller::StoreFilter;
    use release_desk_core::app_catalog::AppActionState;

    #[test]
    fn filters_use_cached_state_and_do_not_assume_unknown_is_installable() {
        let update = AppActionState::UpdateAvailable {
            installed_version: "1".into(),
            latest_version: "2".into(),
        };
        let installed = AppActionState::UpToDate {
            version: "1".into(),
        };
        assert!(matches_store_filter(StoreFilter::All, None));
        assert!(!matches_store_filter(StoreFilter::Installed, None));
        assert!(!matches_store_filter(StoreFilter::Updates, None));
        assert!(!matches_store_filter(StoreFilter::Available, None));
        assert!(matches_store_filter(StoreFilter::Updates, Some(&update)));
        assert!(matches_store_filter(StoreFilter::Installed, Some(&update)));
        assert!(matches_store_filter(
            StoreFilter::Installed,
            Some(&installed)
        ));
        assert!(matches_store_filter(
            StoreFilter::Available,
            Some(&AppActionState::Installable)
        ));
    }

    #[test]
    fn release_notes_hide_markdown_noise_and_raw_links() {
        let notes = "## What's Changed\n* Fixed export crash by @dev in https://github.com/x/y/pull/1\n\n**Full Changelog**: https://github.com/x/y/compare/1...2";
        assert_eq!(note_lines(notes), vec!["Fixed export crash"]);
    }

    #[test]
    fn release_notes_skip_developer_noise_and_dates_are_readable() {
        let notes = "## What's Changed\n* ci: update build job by @dev\n* M7: home tests wait for files\n* Community batch 1: 22 reviewed fixes\n* fix(ui): page stays open after double-click (#42) by @dev in https://github.com/x/y/pull/42";
        assert_eq!(
            note_lines(notes),
            vec!["Page stays open after double-click"]
        );
        assert_eq!(format_date("2026-10-18T04:05:18Z"), "Oct 18, 2026");
    }
}
