//! Live interactive component preview confirming accent contrast before closing Settings.

use super::color_state::{ContrastRating, contrast_assessment};
use super::rows::divider_color;
use crate::colors::rgb;
use crate::components::badge::{PillVariant, checkbox, status_pill};
use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::styles::theme::{AccentPreset, contrasting_ink, is_dark_theme, metrics};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, relative,
};

/// Interactive state for the Appearance Live Preview controls.
#[derive(Clone, Copy, Debug)]
pub(super) struct PreviewState {
    pub checked: bool,
    pub switch_on: bool,
    pub segment: usize,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            checked: true,
            switch_on: true,
            segment: 0,
        }
    }
}

/// Interactive callbacks driving the Live Preview's checkbox, switch, and segmented filter.
pub(super) struct PreviewCallbacks<T: 'static> {
    pub on_toggle_check: fn(&mut T, &mut Context<T>),
    pub on_toggle_switch: fn(&mut T, &mut Context<T>),
    pub on_select_segment: fn(&mut T, usize, &mut Context<T>),
}

/// Small WCAG contrast badge showing ratio and rating for the active accent fill vs button ink.
pub(crate) fn contrast_badge<T: 'static>(
    id: &'static str,
    accent_hex: u32,
    cx: &Context<T>,
) -> impl IntoElement {
    let fg_hex = contrasting_ink(accent_hex);
    let (ratio, rating) = contrast_assessment(accent_hex, fg_hex);
    let variant = match rating {
        ContrastRating::Enhanced | ContrastRating::Good => PillVariant::Success,
        ContrastRating::Low => PillVariant::Warning,
    };
    let text = format!("{} {:.1}:1", rating.short_label(), ratio);
    let tip: SharedString = match rating {
        ContrastRating::Enhanced => {
            format!("Enhanced WCAG AAA contrast ({ratio:.1}:1) on primary buttons.")
        }
        ContrastRating::Good => {
            format!("Passes WCAG AA contrast ({ratio:.1}:1) on primary buttons.")
        }
        ContrastRating::Low => format!(
            "Low contrast ({ratio:.1}:1) — pick a lighter or deeper tone for easier reading."
        ),
    }
    .into();

    div()
        .id(id)
        .flex_shrink_0()
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .child(status_pill(&text, variant, false, cx.theme()))
}

fn accent_switch<T: 'static>(
    id: &'static str,
    on: bool,
    cx: &Context<T>,
    on_toggle: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> impl IntoElement {
    let theme = cx.theme();
    let track_bg = if on { theme.primary } else { theme.muted };
    let track_border = if on { theme.primary } else { theme.border };
    let thumb_bg = if on {
        theme.primary_foreground
    } else {
        theme.muted_foreground
    };

    let mut thumb = div().w(px(11.)).h(px(11.)).rounded_full().bg(thumb_bg);
    if on {
        thumb = thumb.ml_auto();
    }

    div()
        .id(id)
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_2()
        .on_click(cx.listener(move |this, _, window, cx| on_toggle(this, window, cx)))
        .child(
            div()
                .w(px(30.))
                .h(px(17.))
                .p(px(2.))
                .rounded_full()
                .border_1()
                .border_color(track_border)
                .bg(track_bg)
                .flex()
                .items_center()
                .child(thumb),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(theme.foreground)
                .whitespace_nowrap()
                .child("Auto-check"),
        )
}

/// Renders the full interactive Live Component Preview card inside Window #13.
pub(super) fn render_live_preview<T: 'static>(
    accent: AccentPreset,
    state: PreviewState,
    callbacks: PreviewCallbacks<T>,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider = divider_color(is_dark);
    let on_check = callbacks.on_toggle_check;
    let on_switch = callbacks.on_toggle_switch;
    let on_seg = callbacks.on_select_segment;

    let active_hex = accent.swatch_hex(is_dark);
    let accent_color = rgb(active_hex);
    let accent_fg = rgb(contrasting_ink(active_hex));

    div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px_3p5()
                .py_2()
                .border_b_1()
                .border_color(divider)
                .bg(theme.muted.opacity(0.60))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_semibold()
                        .text_color(theme.muted_foreground)
                        .child("LIVE PREVIEW"),
                )
                .child(contrast_badge("prev-contrast-badge", active_hex, cx)),
        )
        .child(
            div()
                .p_3()
                .flex()
                .flex_col()
                .gap_2p5()
                // Row 1: Action hierarchy + accent switch toggle
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("prev-btn-primary")
                                        .label("Primary")
                                        .primary()
                                        .compact(),
                                )
                                .child(
                                    Button::new("prev-btn-secondary")
                                        .label("Secondary")
                                        .outline()
                                        .compact(),
                                )
                                .child(
                                    Button::new("prev-btn-ghost")
                                        .label("Ghost")
                                        .ghost()
                                        .compact(),
                                ),
                        )
                        .child(accent_switch(
                            "prev-switch-auto",
                            state.switch_on,
                            cx,
                            move |this, _, cx| on_switch(this, cx),
                        )),
                )
                // Row 2: Semantic status pills + interactive checkbox
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(status_pill("Updated", PillVariant::Primary, true, theme))
                                .child(status_pill("Latest", PillVariant::Success, false, theme))
                                .child(status_pill("Behind", PillVariant::Warning, false, theme)),
                        )
                        .child(
                            div()
                                .id("prev-check-track")
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_2()
                                .on_click(cx.listener(move |this, _, _, cx| on_check(this, cx)))
                                .child(checkbox(state.checked, theme))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme.foreground)
                                        .whitespace_nowrap()
                                        .child("Track releases"),
                                ),
                        ),
                )
                // Row 3: Interactive segmented filter + accent progress indicator
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            segmented_track(cx)
                                .child(segment_item(
                                    "prev-seg-1",
                                    "All",
                                    state.segment == 0,
                                    cx,
                                    cx.listener(move |this, _, _, cx| on_seg(this, 0, cx)),
                                ))
                                .child(segment_item(
                                    "prev-seg-2",
                                    "Behind",
                                    state.segment == 1,
                                    cx,
                                    cx.listener(move |this, _, _, cx| on_seg(this, 1, cx)),
                                ))
                                .child(segment_item(
                                    "prev-seg-3",
                                    "Clean",
                                    state.segment == 2,
                                    cx,
                                    cx.listener(move |this, _, _, cx| on_seg(this, 2, cx)),
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_1()
                                .max_w(px(210.))
                                .child(
                                    div()
                                        .h(px(6.))
                                        .flex_1()
                                        .rounded_full()
                                        .bg(theme.muted)
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(relative(0.68))
                                                .rounded_full()
                                                .bg(theme.primary),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(theme.muted_foreground)
                                        .child("68%"),
                                )
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded(px(4.))
                                        .bg(accent_color)
                                        .text_size(px(10.))
                                        .font_semibold()
                                        .text_color(accent_fg)
                                        .child("Aa"),
                                ),
                        ),
                ),
        )
}

/// Compact read-only preview strip shared by the legacy in-window Settings view.
pub(crate) fn render_accent_preview_strip<T: 'static>(
    accent: AccentPreset,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let hex = accent.swatch_hex(is_dark);

    div()
        .px_3p5()
        .py_2p5()
        .bg(theme.background.opacity(0.65))
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("set-prev-primary")
                        .label("Primary")
                        .primary()
                        .compact(),
                )
                .child(
                    Button::new("set-prev-secondary")
                        .label("Secondary")
                        .outline()
                        .compact(),
                )
                .child(checkbox(true, theme)),
        )
        .child(contrast_badge("set-prev-contrast", hex, cx))
}
