//! Compact App Store spotlight strip, cards, and shared status helpers.

use crate::components::avatar::repo_icon_with_provider;
use crate::components::badge::{PillVariant, status_pill};
use crate::components::motion_button::Button;
use crate::controllers::store_controller::StoreActivity;
use crate::store_catalog::StoreApp;
use crate::styles::theme::is_dark_theme;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, black, div, px, white,
};
use release_desk_core::app_catalog::AppActionState;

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
    let is_dark = is_dark_theme(cx.theme());
    let hover_bg = if is_dark {
        white().opacity(0.03)
    } else {
        black().opacity(0.02)
    };
    let latest_tag = item
        .platform_release()
        .or_else(|| item.latest())
        .map(|r| r.tag.as_str())
        .unwrap_or("Latest");
    let badge_label = if state.is_some_and(AppActionState::requires_update) {
        format!("{latest_tag} ready")
    } else {
        latest_tag.to_string()
    };
    let badge_variant = if state.is_some_and(AppActionState::requires_update) {
        PillVariant::Warning
    } else {
        PillVariant::Neutral
    };
    let primary_cta = activity.map_or_else(
        || action_label(item, state).to_string(),
        StoreActivity::label,
    );
    let cta_disabled =
        activity.is_some() || matches!(action_label(item, state), "Unavailable" | "Checking…");

    div()
        .id("store-featured")
        .relative()
        .cursor_pointer()
        .w_full()
        .px_4()
        .py_3()
        .rounded(px(9.))
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .hover(move |s| {
            s.bg(hover_bg)
                .border_color(cx.theme().foreground.opacity(0.20))
        })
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
                    44.,
                    item.icon_path.as_deref(),
                    Some(&item.provider),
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
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(item.display_name()),
                                )
                                .child(status_pill(&badge_label, badge_variant, false, cx.theme())),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(item.description.clone()),
                        )
                        .child(activity_indicator(activity, cx)),
                ),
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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            on_select(notes_key.clone(), this, cx);
                        })),
                )
                .child(
                    Button::new("featured-action")
                        .label(primary_cta)
                        .primary()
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
    let is_dark = is_dark_theme(cx.theme());
    let hover_bg = if is_dark {
        white().opacity(0.035)
    } else {
        black().opacity(0.025)
    };
    let version = item
        .platform_release()
        .or_else(|| item.latest())
        .map(|r| r.tag.as_str())
        .unwrap_or("—");
    let is_update = state.is_some_and(AppActionState::requires_update);
    let cta_label = activity.map_or_else(
        || action_label(item, state).to_string(),
        StoreActivity::label,
    );
    let cta_disabled =
        activity.is_some() || matches!(action_label(item, state), "Unavailable" | "Checking…");

    let mut cta = Button::new(format!("app-action-{action_key}"))
        .label(cta_label)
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

    div()
        .id(format!("app-row-{key}"))
        .relative()
        .cursor_pointer()
        .w(px(436.))
        .max_w_full()
        .p(px(13.))
        .rounded(px(9.))
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .flex()
        .items_start()
        .justify_between()
        .gap_3()
        .hover(move |s| {
            s.bg(hover_bg)
                .border_color(cx.theme().foreground.opacity(0.20))
        })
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
                    38.,
                    item.icon_path.as_deref(),
                    Some(&item.provider),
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
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(item.display_name()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(cx.theme().muted_foreground)
                                        .flex_shrink_0()
                                        .child(version.to_string()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(format!(
                                    "{} · {}",
                                    item.display_category(),
                                    item.project_name
                                )),
                        )
                        .child(
                            div()
                                .mt_0p5()
                                .text_size(px(11.5))
                                .text_color(cx.theme().foreground.opacity(0.78))
                                .line_clamp(2)
                                .child(item.description.clone()),
                        )
                        .child(activity_indicator(activity, cx)),
                ),
        )
        .child(div().flex_shrink_0().child(cta))
}

pub(super) fn activity_indicator<T: 'static>(
    activity: Option<StoreActivity>,
    cx: &Context<T>,
) -> impl IntoElement {
    let mut indicator = div().flex().flex_col().gap_1();
    if let Some(activity) = activity {
        indicator = indicator.child(
            div()
                .mt_1()
                .text_size(px(10.5))
                .font_medium()
                .text_color(cx.theme().muted_foreground)
                .child(activity.label()),
        );
        if let StoreActivity::Downloading(Some(percent)) = activity {
            indicator = indicator.child(
                div()
                    .w(px(140.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(cx.theme().border)
                    .overflow_hidden()
                    .child(
                        div()
                            .w(px(140. * f32::from(percent) / 100.))
                            .h_full()
                            .rounded_full()
                            .bg(cx.theme().primary),
                    ),
            );
        }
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
