//! Compact App Store spotlight strip, cards, loading skeleton, and shared status helpers.

use crate::components::avatar::repo_icon_with_provider;
use crate::components::badge::{PillVariant, status_pill, tabular_nums};
use crate::components::motion_button::Button;
use crate::controllers::store_controller::StoreActivity;
use crate::store_catalog::StoreApp;
use crate::styles::theme::{icon_ring_color, is_dark_theme, metrics};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::{
    Context, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, black, div, px, relative, white,
};
use release_desk_core::app_catalog::AppActionState;

pub(super) const STORE_CARD_W: f32 = 440.;
const CARD_ICON_SIZE: f32 = 38.;
const SPOTLIGHT_ICON_SIZE: f32 = 44.;

/// Calibrated card hover tint lifting gently above Carbon Dark (`#19191C`)
/// and Soft Warm Stone Light (`#EFECE6`) without pure `#FFFFFF`.
fn card_hover_bg(is_dark: bool) -> Hsla {
    if is_dark {
        white().opacity(0.04)
    } else {
        white().opacity(0.32)
    }
}

fn card_meta_label(category: &str, project_name: &str) -> String {
    match (category.trim(), project_name.trim()) {
        ("", "") => String::new(),
        (cat, "") => cat.to_string(),
        ("", proj) => proj.to_string(),
        (cat, proj) => format!("{cat} · {proj}"),
    }
}

fn card_version_label(latest_tag: &str, state: Option<&AppActionState>) -> (String, bool) {
    if let Some(AppActionState::UpdateAvailable {
        installed_version,
        latest_version,
    }) = state
    {
        let installed = installed_version.trim();
        let latest = latest_version.trim();
        if !installed.is_empty() && !latest.is_empty() && installed.len() + latest.len() <= 16 {
            return (format!("{installed} → {latest}"), true);
        }
        return (format!("{latest_tag} ready"), true);
    }
    (latest_tag.to_string(), false)
}

fn compact_activity_cta(activity: StoreActivity) -> &'static str {
    match activity {
        StoreActivity::Downloading(_) => "Downloading",
        StoreActivity::Installing => "Installing",
    }
}

fn spotlight_badge(
    latest_tag: &str,
    state: Option<&AppActionState>,
) -> (String, PillVariant, bool) {
    match state {
        Some(AppActionState::UpdateAvailable { .. }) => {
            (format!("{latest_tag} ready"), PillVariant::Warning, false)
        }
        Some(AppActionState::UpToDate { .. }) => (
            format!("{latest_tag} installed"),
            PillVariant::Success,
            true,
        ),
        Some(AppActionState::Installable) | None => {
            (latest_tag.to_string(), PillVariant::Neutral, false)
        }
    }
}

/// Slim Carbon/Paper Spotlight strip matching `docs/redesign-app.html`.
pub(super) fn render_spotlight<
    T: 'static,
    FSelect: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FAction: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
>(
    item: &StoreApp,
    state: Option<&AppActionState>,
    activity: Option<StoreActivity>,
    cx: &Context<T>,
    on_select: FSelect,
    on_action: FAction,
) -> impl IntoElement {
    let key = item.key.clone();
    let notes_key = key.clone();
    let action_key = key.clone();
    let theme = cx.theme();
    let hover_bg = card_hover_bg(is_dark_theme(theme));
    let latest_tag = item
        .platform_release()
        .or_else(|| item.latest())
        .map_or("Latest", |r| r.tag.as_str());
    let (badge_label, badge_variant, show_check) = spotlight_badge(latest_tag, state);
    let meta = card_meta_label(&item.display_category(), &item.project_name);
    let base_action = action_label(item, state);
    let primary_cta = activity.map_or(base_action, compact_activity_cta);
    let cta_disabled = activity.is_some() || matches!(base_action, "Unavailable" | "Checking…");

    let mut subtitle_row = div()
        .flex()
        .items_center()
        .gap_1p5()
        .min_w_0()
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(theme.muted_foreground)
        .child(div().min_w_0().truncate().child(item.description.clone()));
    if !meta.is_empty() {
        subtitle_row = subtitle_row.child(
            div()
                .flex_shrink_0()
                .text_size(px(11.))
                .text_color(theme.muted_foreground.opacity(0.8))
                .child(format!("· {meta}")),
        );
    }

    let mut text_col = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .truncate()
                        .child(item.display_name()),
                )
                .child(status_pill(&badge_label, badge_variant, show_check, theme)),
        )
        .child(subtitle_row);

    if activity.is_some() {
        text_col = text_col.child(activity_indicator(activity, cx));
    }

    div()
        .id("store-featured")
        .relative()
        .cursor_pointer()
        .w_full()
        .px_4()
        .py_3()
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.secondary)
        .border_1()
        .border_color(theme.border)
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .hover(move |s| s.bg(hover_bg).border_color(theme.foreground.opacity(0.20)))
        .active(|s| s.top(px(1.)))
        .on_click(cx.listener(move |this, _, _, cx| on_select(key.clone(), this, cx)))
        .child(
            div()
                .flex()
                .items_center()
                .flex_1()
                .min_w_0()
                .gap_3()
                .child(repo_icon_with_provider(
                    &item.display_name(),
                    SPOTLIGHT_ICON_SIZE,
                    item.icon_path.as_deref(),
                    Some(&item.provider),
                ))
                .child(text_col),
        )
        .child(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .gap_2()
                .child(
                    Button::new("featured-notes")
                        .label("Notes")
                        .outline()
                        .compact()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            on_select(notes_key.clone(), this, cx);
                        })),
                )
                .child(
                    Button::new("featured-action")
                        .label(primary_cta)
                        .primary()
                        .compact()
                        .loading(activity.is_some())
                        .disabled(cta_disabled)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            on_action(action_key.clone(), this, cx);
                        })),
                ),
        )
}

/// Compact capped-width app card matching `docs/redesign-app.html` (`320–440px`, `38px` icon).
pub(super) fn render_app_card<
    T: 'static,
    FSelect: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FAction: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
>(
    item: &StoreApp,
    state: Option<&AppActionState>,
    activity: Option<StoreActivity>,
    cx: &Context<T>,
    on_select: FSelect,
    on_action: FAction,
) -> impl IntoElement {
    let key = item.key.clone();
    let action_key = key.clone();
    let theme = cx.theme();
    let hover_bg = card_hover_bg(is_dark_theme(theme));
    let latest_tag = item
        .platform_release()
        .or_else(|| item.latest())
        .map_or("—", |r| r.tag.as_str());
    let (version_label, is_update_label) = card_version_label(latest_tag, state);
    let meta = card_meta_label(&item.display_category(), &item.project_name);
    let is_update = state.is_some_and(AppActionState::requires_update);
    let base_action = action_label(item, state);
    let cta_label = activity.map_or(base_action, compact_activity_cta);
    let cta_disabled = activity.is_some() || matches!(base_action, "Unavailable" | "Checking…");

    let mut cta = Button::new(format!("app-action-{action_key}"))
        .label(cta_label)
        .compact()
        .loading(activity.is_some())
        .disabled(cta_disabled)
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            on_action(action_key.clone(), this, cx);
        }));
    cta = if is_update {
        cta.primary()
    } else {
        cta.outline()
    };

    let mut info_col = div().flex().flex_col().flex_1().min_w_0().gap_0p5().child(
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .min_w_0()
            .child(
                div()
                    .text_size(px(13.))
                    .font_semibold()
                    .text_color(theme.foreground)
                    .truncate()
                    .child(item.display_name()),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .font_medium()
                    .font_features(tabular_nums())
                    .text_color(if is_update_label {
                        theme.warning
                    } else {
                        theme.muted_foreground
                    })
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child(version_label),
            ),
    );
    if !meta.is_empty() {
        info_col = info_col.child(
            div()
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(meta),
        );
    }
    info_col = info_col.child(
        div()
            .mt_0p5()
            .text_size(px(11.5))
            .line_height(px(16.))
            .text_color(theme.foreground.opacity(0.76))
            .line_clamp(2)
            .child(item.description.clone()),
    );

    if activity.is_some() {
        info_col = info_col.child(activity_indicator(activity, cx));
    }

    div()
        .id(format!("app-row-{key}"))
        .relative()
        .cursor_pointer()
        .w(px(STORE_CARD_W))
        .max_w_full()
        .p(px(13.))
        .rounded(px(metrics::RADIUS_CARD))
        .bg(theme.secondary)
        .border_1()
        .border_color(theme.border)
        .flex()
        .items_start()
        .justify_between()
        .gap_3()
        .hover(move |s| s.bg(hover_bg).border_color(theme.foreground.opacity(0.20)))
        .active(|s| s.top(px(1.)))
        .on_click(cx.listener(move |this, _, _, cx| on_select(key.clone(), this, cx)))
        .child(
            div()
                .flex()
                .items_start()
                .flex_1()
                .min_w_0()
                .gap(px(11.))
                .child(repo_icon_with_provider(
                    &item.display_name(),
                    CARD_ICON_SIZE,
                    item.icon_path.as_deref(),
                    Some(&item.provider),
                ))
                .child(info_col),
        )
        .child(div().flex_shrink_0().child(cta))
}

/// Layout-matched loading skeleton rendered while the catalog is empty and refreshing.
pub(super) fn render_store_skeleton<T: 'static>(cx: &Context<T>) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let ring = icon_ring_color(is_dark);
    let bar_strong = theme.muted;
    let bar_soft = theme.muted.opacity(0.65);
    let track_bg = if is_dark {
        white().opacity(0.06)
    } else {
        black().opacity(0.06)
    };

    let mut grid = div().flex().flex_wrap().items_stretch().gap_3();
    for _ in 0..4 {
        grid = grid.child(
            div()
                .w(px(STORE_CARD_W))
                .max_w_full()
                .p(px(13.))
                .rounded(px(metrics::RADIUS_CARD))
                .bg(theme.secondary)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_start()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .flex_1()
                        .min_w_0()
                        .gap(px(11.))
                        .child(
                            div()
                                .relative()
                                .w(px(CARD_ICON_SIZE))
                                .h(px(CARD_ICON_SIZE))
                                .rounded(px(8.))
                                .flex_shrink_0()
                                .bg(bar_strong)
                                .child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .rounded(px(8.))
                                        .border_1()
                                        .border_color(ring),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_1p5()
                                .pt_0p5()
                                .child(div().w(px(124.)).h(px(12.)).rounded(px(4.)).bg(bar_strong))
                                .child(div().w(px(92.)).h(px(9.)).rounded(px(4.)).bg(bar_soft))
                                .child(
                                    div()
                                        .mt_0p5()
                                        .w_full()
                                        .max_w(px(230.))
                                        .h(px(10.))
                                        .rounded(px(4.))
                                        .bg(track_bg),
                                ),
                        ),
                )
                .child(
                    div()
                        .w(px(58.))
                        .h(px(26.))
                        .rounded(px(metrics::RADIUS_CONTROL))
                        .flex_shrink_0()
                        .bg(bar_soft),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.muted_foreground)
                .child("Finding apps across your projects…"),
        )
        .child(grid)
}

pub(super) fn activity_indicator<T: 'static>(
    activity: Option<StoreActivity>,
    cx: &Context<T>,
) -> impl IntoElement {
    let mut indicator = div().flex().flex_col().gap_1();
    if let Some(activity) = activity {
        let theme = cx.theme();
        let (fill_ratio, fill_color) = match activity {
            StoreActivity::Downloading(Some(percent)) => {
                (f32::from(percent.min(100)) / 100.0, theme.primary)
            }
            StoreActivity::Downloading(None) => (0.32, theme.primary.opacity(0.55)),
            StoreActivity::Installing => (0.86, theme.primary.opacity(0.75)),
        };

        indicator = indicator
            .child(
                div()
                    .mt_1()
                    .text_size(px(10.5))
                    .font_medium()
                    .font_features(tabular_nums())
                    .text_color(theme.muted_foreground)
                    .child(activity.label()),
            )
            .child(
                div()
                    .w_full()
                    .max_w(px(220.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(theme.border)
                    .overflow_hidden()
                    .child(
                        div()
                            .w(relative(fill_ratio))
                            .h_full()
                            .rounded_full()
                            .bg(fill_color),
                    ),
            );
    }
    indicator
}

pub(super) fn action_label(item: &StoreApp, state: Option<&AppActionState>) -> &'static str {
    match state {
        None => "Checking…",
        Some(AppActionState::UpToDate { .. }) => "Open",
        Some(AppActionState::Installable | AppActionState::UpdateAvailable { .. }) => {
            if item.platform_asset().is_none() {
                "Unavailable"
            } else if cfg!(target_os = "macos")
                && item
                    .platform_asset()
                    .is_some_and(|asset| asset.name.to_ascii_lowercase().ends_with(".dmg"))
            {
                if state.is_some_and(AppActionState::is_installed) {
                    "Update"
                } else {
                    "Install"
                }
            } else {
                "Download"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{card_meta_label, card_version_label, compact_activity_cta, spotlight_badge};
    use crate::components::badge::PillVariant;
    use crate::controllers::store_controller::StoreActivity;
    use release_desk_core::app_catalog::AppActionState;

    #[test]
    fn card_meta_label_omits_blank_segments() {
        assert_eq!(card_meta_label("Design", "ArtCraft"), "Design · ArtCraft");
        assert_eq!(card_meta_label(" ", "ArtCraft"), "ArtCraft");
        assert_eq!(card_meta_label("Design", ""), "Design");
        assert_eq!(card_meta_label("", "  "), "");
    }

    #[test]
    fn card_version_label_surfaces_short_update_delta_and_caps_long_tags() {
        let short_update = AppActionState::UpdateAvailable {
            installed_version: "v1.0.0".into(),
            latest_version: "v1.2.0".into(),
        };
        assert_eq!(
            card_version_label("v1.2.0", Some(&short_update)),
            ("v1.0.0 → v1.2.0".into(), true)
        );

        let long_update = AppActionState::UpdateAvailable {
            installed_version: "v1.0.0-alpha.1".into(),
            latest_version: "v1.2.0-beta.2".into(),
        };
        assert_eq!(
            card_version_label("v1.2.0-beta.2", Some(&long_update)),
            ("v1.2.0-beta.2 ready".into(), true)
        );

        let current = AppActionState::UpToDate {
            version: "v1.2.0".into(),
        };
        assert_eq!(
            card_version_label("v1.2.0", Some(&current)),
            ("v1.2.0".into(), false)
        );
        assert_eq!(card_version_label("v1.2.0", None), ("v1.2.0".into(), false));
    }

    #[test]
    fn spotlight_badge_and_activity_cta_match_state() {
        let update = AppActionState::UpdateAvailable {
            installed_version: "1".into(),
            latest_version: "2".into(),
        };
        let installed = AppActionState::UpToDate {
            version: "2".into(),
        };
        assert_eq!(
            spotlight_badge("v2.0", Some(&update)),
            ("v2.0 ready".into(), PillVariant::Warning, false)
        );
        assert_eq!(
            spotlight_badge("v2.0", Some(&installed)),
            ("v2.0 installed".into(), PillVariant::Success, true)
        );
        assert_eq!(
            spotlight_badge("v2.0", Some(&AppActionState::Installable)),
            ("v2.0".into(), PillVariant::Neutral, false)
        );
        assert_eq!(
            compact_activity_cta(StoreActivity::Downloading(Some(42))),
            "Downloading"
        );
        assert_eq!(
            compact_activity_cta(StoreActivity::Installing),
            "Installing"
        );
    }
}
