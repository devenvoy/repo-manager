//! Project Hub card grid, framed artwork/provider tile, and dashed "New Project…" card.

use super::model::{ProjectAttention, ProjectCardView, ProjectHealthTone};
use crate::components::badge::tabular_nums;
use crate::components::icons::plus_icon;
use crate::components::provider_icon::provider_icon;
use crate::modules::icon_thumbnails::resolve_crisp_icon_path;
use crate::styles::theme::{icon_ring_color, is_dark_theme, metrics};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{
    App, Hsla, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Window, black, div, img, px,
    rgb, white,
};

const ICON_SIZE: f32 = 32.;
const ICON_RADIUS: f32 = 7.;
const CARD_MIN_H: f32 = 124.;

/// Crisp `32×32` framed project artwork tile matching `ai-32` in `docs/redesign-app.html`.
///
/// Prefers real cached org avatar / repository artwork (`ObjectFit::Cover` + Lanczos3 thumbnail),
/// gracefully falling back to the framed provider logo (with a soft off-white plate in Carbon Dark
/// for dark-ink SVGs such as GitHub and AWS).
pub(super) fn project_icon_tile(
    card: &ProjectCardView,
    theme: &Theme,
    is_dark: bool,
) -> impl IntoElement {
    let fallback_provider = card.provider;
    let dark_ink = card.dark_svg_ink;
    let fallback_bg = theme.background;

    let render_provider_fallback = move || {
        let tile_bg: Hsla = if dark_ink && is_dark {
            rgb(0xE9E7E2).into()
        } else {
            fallback_bg
        };
        let ring = if dark_ink && is_dark {
            black().opacity(0.14)
        } else {
            icon_ring_color(is_dark)
        };
        div()
            .relative()
            .w(px(ICON_SIZE))
            .h(px(ICON_SIZE))
            .rounded(px(ICON_RADIUS))
            .flex_shrink_0()
            .bg(tile_bg)
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .child(provider_icon(fallback_provider).w(px(19.)).h(px(19.)))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(ICON_RADIUS))
                    .border_1()
                    .border_color(ring),
            )
    };

    if let Some(path) = card.artwork_path.as_deref() {
        let crisp_path = resolve_crisp_icon_path(path, ICON_SIZE);
        let ring = icon_ring_color(is_dark);
        let fb_provider = fallback_provider;
        let fb_bg = fallback_bg;
        div()
            .relative()
            .w(px(ICON_SIZE))
            .h(px(ICON_SIZE))
            .rounded(px(ICON_RADIUS))
            .flex_shrink_0()
            .overflow_hidden()
            .child(
                img(crisp_path)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(ICON_RADIUS))
                    .with_fallback(move || {
                        let tile_bg: Hsla = if dark_ink && is_dark {
                            rgb(0xE9E7E2).into()
                        } else {
                            fb_bg
                        };
                        div()
                            .w_full()
                            .h_full()
                            .bg(tile_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(provider_icon(fb_provider).w(px(19.)).h(px(19.)))
                            .into_any_element()
                    }),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(ICON_RADIUS))
                    .border_1()
                    .border_color(ring),
            )
            .into_any_element()
    } else {
        render_provider_fallback().into_any_element()
    }
}

/// Renders the responsive, width-capped card grid plus a trailing dashed `"New Project…"` card.
pub(super) fn render_project_grid(
    cards: &[ProjectCardView],
    on_open: impl Fn(u128, &mut Window, &mut App) + Clone + 'static,
    on_new: impl Fn(&mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> impl IntoElement {
    let mut grid = div().flex().flex_wrap().items_stretch().gap_3();

    for card in cards {
        let on_open = on_open.clone();
        grid = grid.child(render_project_card(card, on_open, cx));
    }

    grid.child(render_new_project_dashed_card(on_new, cx))
}

fn render_health_or_coverage_bar(card: &ProjectCardView, theme: &Theme) -> impl IntoElement {
    if card.attention == ProjectAttention::LiveHealth {
        let mut bar = div()
            .w_full()
            .h(px(3.))
            .rounded_full()
            .bg(theme.background)
            .overflow_hidden()
            .flex()
            .gap(px(1.));

        let (clean_w, updates_w, alerts_w) =
            segment_shares(card.clean_count, card.updates_count, card.alerts_count);
        if clean_w > 0.0 {
            bar = bar.child(
                div()
                    .h_full()
                    .w(gpui_kit::relative(clean_w))
                    .bg(theme.success),
            );
        }
        if updates_w > 0.0 {
            bar = bar.child(
                div()
                    .h_full()
                    .w(gpui_kit::relative(updates_w))
                    .bg(theme.warning),
            );
        }
        if alerts_w > 0.0 {
            bar = bar.child(
                div()
                    .h_full()
                    .w(gpui_kit::relative(alerts_w))
                    .bg(theme.danger),
            );
        }
        return bar;
    }

    let mut bar = div()
        .w_full()
        .h(px(3.))
        .rounded_full()
        .bg(theme.background)
        .overflow_hidden();

    if let Some(pct) = card.coverage_pct
        && pct > 0
    {
        let fill = match card.tone {
            ProjectHealthTone::Warning => theme.warning,
            ProjectHealthTone::Danger => theme.danger,
            ProjectHealthTone::Ok => theme.success,
            ProjectHealthTone::Neutral => theme.primary,
        };
        bar = bar.child(
            div()
                .h_full()
                .rounded_full()
                .w(gpui_kit::relative(f32::from(pct) / 100.0))
                .bg(fill),
        );
    }

    bar
}

/// Computes normalized width shares summing to `1.0`, giving tiny non-zero segments at least 4%.
fn segment_shares(clean: usize, updates: usize, locks: usize) -> (f32, f32, f32) {
    let raw = [clean as f32, updates as f32, locks as f32];
    let total: f32 = raw.iter().sum();
    if total <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let mut shares = raw.map(|v| if v > 0.0 { (v / total).max(0.04) } else { 0.0 });
    let sum: f32 = shares.iter().sum();
    if sum > 0.0 {
        for s in &mut shares {
            *s /= sum;
        }
    }
    (shares[0], shares[1], shares[2])
}

fn render_project_card(
    card: &ProjectCardView,
    on_open: impl Fn(u128, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let id = card.id;
    let tooltip: SharedString = card.tooltip_text.clone().into();
    let hover_bg = if is_dark {
        theme.muted.opacity(0.65)
    } else {
        theme.muted.opacity(0.45)
    };

    let mut footer_row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .text_size(px(11.))
        .font_features(tabular_nums())
        .text_color(theme.muted_foreground)
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(card.card_footer_label.clone()),
        );

    if !card.checked_label.is_empty() {
        footer_row = footer_row.child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .child(card.checked_label.clone()),
        );
    }

    div()
        .id(format!("hub-card-{id}"))
        .relative()
        .cursor_pointer()
        .w(px(metrics::CARD_HUB_W))
        .min_w(px(260.))
        .max_w(px(310.))
        .min_h(px(CARD_MIN_H))
        .p(px(14.))
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .hover(move |s| s.bg(hover_bg).border_color(theme.foreground.opacity(0.24)))
        .active(|s| s.top(px(1.)))
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(11.))
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .on_click(move |_, window, cx| on_open(id, window, cx))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .flex_1()
                        .min_w_0()
                        .child(project_icon_tile(card, theme, is_dark))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .truncate()
                                        .child(card.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(theme.muted_foreground)
                                        .truncate()
                                        .child(card.provider_subtitle.clone()),
                                ),
                        ),
                )
                .child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded(px(metrics::RADIUS_CHIP))
                        .border_1()
                        .border_color(theme.border.opacity(0.8))
                        .bg(theme.background)
                        .text_size(px(10.5))
                        .font_medium()
                        .text_color(theme.muted_foreground)
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .child(card.layout_label),
                ),
        )
        .child(
            div()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(card.short_path.clone()),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(render_health_or_coverage_bar(card, theme))
                .child(footer_row),
        )
}

fn render_new_project_dashed_card(
    on_new: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let hover_bg = if is_dark {
        white().opacity(0.04)
    } else {
        black().opacity(0.035)
    };

    div()
        .id("hub-card-new-project")
        .relative()
        .cursor_pointer()
        .w(px(metrics::CARD_HUB_W))
        .min_w(px(260.))
        .max_w(px(310.))
        .min_h(px(CARD_MIN_H))
        .p(px(14.))
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_dashed()
        .border_color(theme.border)
        .bg(gpui_kit::transparent_black())
        .hover(move |s| {
            s.bg(hover_bg)
                .border_color(theme.foreground.opacity(0.28))
                .text_color(theme.foreground)
        })
        .active(|s| s.top(px(1.)))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1p5()
        .text_color(theme.muted_foreground)
        .on_click(move |_, window, cx| on_new(window, cx))
        .child(
            div()
                .w(px(28.))
                .h(px(28.))
                .rounded_full()
                .border_1()
                .border_color(theme.border)
                .bg(theme.secondary)
                .flex()
                .items_center()
                .justify_center()
                .child(plus_icon().w(px(14.)).h(px(14.))),
        )
        .child(div().text_size(px(12.)).font_medium().child("New Project…"))
}
