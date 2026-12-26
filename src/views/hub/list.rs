//! Headerless compact 4-column List layout matching `docs/redesign-app.html`.

use super::cards::project_icon_tile;
use super::model::{ProjectCardView, ProjectHealthTone};
use crate::components::badge::tabular_nums;
use crate::styles::CssExt as _;
use crate::styles::theme::{is_dark_theme, metrics};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, black, div, px, white,
};

pub(super) const LIST_MAX_W: f32 = 860.;
const COL_META_W: f32 = 140.;
const COL_BADGE_MIN_W: f32 = 108.;
const COL_AGE_W: f32 = 60.;

/// Renders a bounded (`860px`) headerless list surface matching `docs/redesign-app.html`:
/// `[icon + name / mono path] [N repos · Layout] [uniform 108px pill] [age]`.
pub(super) fn render_project_list(
    cards: &[ProjectCardView],
    on_open: impl Fn(u128, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.075)
    };

    let mut table = div()
        .w_full()
        .max_w(px(LIST_MAX_W))
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .overflow_hidden();

    let last_idx = cards.len().saturating_sub(1);
    for (idx, card) in cards.iter().enumerate() {
        let on_open = on_open.clone();
        table = table.child(render_list_row(card, idx < last_idx, divider, on_open, cx));
    }

    table
}

fn uniform_status_pill(text: &str, tone: ProjectHealthTone, theme: &Theme) -> impl IntoElement {
    match tone {
        ProjectHealthTone::Ok => div().css_pill_success(theme),
        ProjectHealthTone::Warning => div().css_pill_warning(theme),
        ProjectHealthTone::Danger => div().css_pill_danger(theme),
        ProjectHealthTone::Neutral => div().css_pill_neutral(theme),
    }
    .min_w(px(COL_BADGE_MIN_W))
    .flex_shrink_0()
    .flex()
    .items_center()
    .justify_center()
    .whitespace_nowrap()
    .font_features(tabular_nums())
    .child(text.to_string())
}

fn render_list_row(
    card: &ProjectCardView,
    has_bottom_border: bool,
    divider: gpui_kit::Hsla,
    on_open: impl Fn(u128, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let id = card.id;
    let tooltip: SharedString = card.tooltip_text.clone().into();
    let hover_bg = if is_dark {
        white().opacity(0.045)
    } else {
        black().opacity(0.04)
    };
    let pressed_bg = if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.07)
    };

    let mut row = div()
        .id(format!("hub-row-{id}"))
        .cursor_pointer()
        .px(px(13.))
        .py(px(10.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.))
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(pressed_bg))
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .on_click(move |_, window, cx| on_open(id, window, cx));

    if has_bottom_border {
        row = row.border_b_1().border_color(divider);
    }

    row.child(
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
                            .text_size(px(12.5))
                            .font_semibold()
                            .text_color(theme.foreground)
                            .truncate()
                            .child(card.name.clone()),
                    )
                    .child(
                        div()
                            .font_family(theme.mono_font_family.clone())
                            .text_size(px(11.))
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(card.short_path.clone()),
                    ),
            ),
    )
    .child(
        div()
            .w(px(COL_META_W))
            .flex_shrink_0()
            .text_size(px(11.5))
            .font_features(tabular_nums())
            .text_color(theme.foreground.opacity(0.82))
            .truncate()
            .child(card.list_meta_label.clone()),
    )
    .child(uniform_status_pill(&card.badge_label, card.tone, theme))
    .child(
        div()
            .w(px(COL_AGE_W))
            .flex_shrink_0()
            .text_size(px(11.5))
            .font_features(tabular_nums())
            .text_color(theme.muted_foreground)
            .flex()
            .justify_end()
            .whitespace_nowrap()
            .child(card.checked_label.clone()),
    )
}
