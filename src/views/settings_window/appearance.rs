//! Appearance preferences tab: theme switcher, labeled visual color swatches,
//! Hue + Tone custom color picker with hex validation, and live component preview.

use super::color_state::{HUE_STOPS, HexValidation, rgb_to_hsl, tone_stops_for_hue};
use super::preview::{PreviewCallbacks, PreviewState, render_live_preview};
use super::rows::{divider_color, settings_card};
use crate::colors::rgb;
use crate::components::icons::{check_icon, plus_icon};
use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::settings::Appearance;
use crate::styles::theme::{
    AccentPreset, contrasting_ink, format_hex_color, hsl_to_rgb_hex, is_dark_theme,
};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    Context, Entity, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, black, div, px, white,
};

/// Bundle of Appearance state needed to render the tab cleanly.
pub(super) struct AppearanceTabState<'a> {
    pub appearance: Appearance,
    pub accent: AccentPreset,
    pub custom_hex_input: &'a Entity<InputState>,
    pub preview_hex: u32,
    pub hex_validation: HexValidation,
    pub show_hex_error: bool,
    pub preview_state: PreviewState,
}

/// Action handlers wired into the Appearance tab by `SettingsWindowView`.
pub(super) struct AppearanceTabActions<T: 'static> {
    pub on_theme: fn(&mut T, Appearance, &mut Window, &mut Context<T>),
    pub on_accent: fn(&mut T, AccentPreset, &mut Window, &mut Context<T>),
    pub on_apply_custom_hex: fn(&mut T, &mut Window, &mut Context<T>),
    pub preview_callbacks: PreviewCallbacks<T>,
}

fn swatch_ring(is_dark: bool) -> Hsla {
    if is_dark {
        white().opacity(0.20)
    } else {
        black().opacity(0.20)
    }
}

/// Renders the row of built-in circular color swatches (plus optional Custom swatch).
///
/// Reused by both the modeless Settings utility window and the legacy in-window Settings view.
pub(crate) fn render_accent_swatches<T: 'static>(
    id_prefix: &'static str,
    accent: AccentPreset,
    custom_hex: Option<u32>,
    show_labels: bool,
    cx: &Context<T>,
    on_select: impl Fn(&mut T, AccentPreset, &mut Window, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let inner_ring = swatch_ring(is_dark);
    let dot_size = if show_labels { 26. } else { 22. };
    let icon_size = if show_labels { 11. } else { 10. };

    let mut row = div()
        .flex()
        .items_center()
        .gap(px(if show_labels { 4. } else { 6. }));

    for preset in AccentPreset::BUILTINS {
        let hex = preset.swatch_hex(is_dark);
        let selected = accent == preset;
        let check_fg = rgb(contrasting_ink(hex));
        let tip: SharedString = format!("{} ({})", preset.label(), format_hex_color(hex)).into();
        let ring_color = if selected {
            theme.foreground
        } else {
            gpui_kit::transparent_black()
        };

        let circle = div()
            .w(px(dot_size))
            .h(px(dot_size))
            .rounded_full()
            .p(px(2.))
            .border_2()
            .border_color(ring_color)
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .bg(rgb(hex))
                    .border_1()
                    .border_color(inner_ring)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if selected {
                        check_icon()
                            .w(px(icon_size))
                            .h(px(icon_size))
                            .text_color(check_fg)
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    }),
            );

        let mut tile = div()
            .id(format!("{id_prefix}-{}", preset.label()))
            .cursor_pointer()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .rounded(px(6.))
            .px(px(if show_labels { 5. } else { 0. }))
            .py(px(if show_labels { 3. } else { 0. }))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .hover(|s| s.top(px(-1.)))
            .active(|s| s.top(px(1.)))
            .on_click(cx.listener(move |this, _, window, cx| on_select(this, preset, window, cx)))
            .child(circle);

        if show_labels {
            tile = tile.flex_1().min_w(px(52.)).child(
                div()
                    .text_size(px(10.5))
                    .font_medium()
                    .text_color(if selected {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .whitespace_nowrap()
                    .child(preset.label()),
            );
        }

        row = row.child(tile);
    }

    if let Some(hex) = custom_hex {
        let selected = accent.is_custom();
        let fg = rgb(contrasting_ink(hex));
        let tip: SharedString = format!("Custom ({})", format_hex_color(hex)).into();
        let ring_color = if selected {
            theme.foreground
        } else {
            gpui_kit::transparent_black()
        };

        let circle = div()
            .w(px(dot_size))
            .h(px(dot_size))
            .rounded_full()
            .p(px(2.))
            .border_2()
            .border_color(ring_color)
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .bg(rgb(hex))
                    .border_1()
                    .border_color(inner_ring)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if selected {
                        check_icon()
                            .w(px(icon_size))
                            .h(px(icon_size))
                            .text_color(fg)
                            .into_any_element()
                    } else {
                        plus_icon()
                            .w(px(icon_size))
                            .h(px(icon_size))
                            .text_color(fg)
                            .into_any_element()
                    }),
            );

        let mut tile = div()
            .id(format!("{id_prefix}-custom"))
            .cursor_pointer()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .rounded(px(6.))
            .px(px(if show_labels { 5. } else { 0. }))
            .py(px(if show_labels { 3. } else { 0. }))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .hover(|s| s.top(px(-1.)))
            .active(|s| s.top(px(1.)))
            .on_click(cx.listener(move |this, _, window, cx| {
                on_select(this, AccentPreset::Custom(hex), window, cx)
            }))
            .child(circle);

        if show_labels {
            tile = tile.flex_1().min_w(px(52.)).child(
                div()
                    .text_size(px(10.5))
                    .font_medium()
                    .text_color(if selected {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .whitespace_nowrap()
                    .child("Custom"),
            );
        }

        row = row.child(tile);
    }

    row
}

fn render_custom_picker<T: 'static>(
    state: &AppearanceTabState<'_>,
    on_accent: fn(&mut T, AccentPreset, &mut Window, &mut Context<T>),
    on_apply_custom_hex: fn(&mut T, &mut Window, &mut Context<T>),
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider = divider_color(is_dark);
    let inner_ring = swatch_ring(is_dark);

    let (active_hue, _, _) = rgb_to_hsl(state.preview_hex);
    let (is_error, feedback_text) = state.hex_validation.feedback_message(state.show_hex_error);
    let can_apply = state.hex_validation.parsed_hex().is_some();

    let mut hue_strip = div().flex().items_center().gap_1().w_full();
    for (idx, hue) in HUE_STOPS.into_iter().enumerate() {
        let light = if is_dark { 0.62 } else { 0.46 };
        let hex = hsl_to_rgb_hex(hue, 0.68, light);
        let is_pick = matches!(state.accent, AccentPreset::Custom(h) if h == hex);
        let tip: SharedString = format!("Hue {:.0}° ({})", hue, format_hex_color(hex)).into();
        hue_strip = hue_strip.child(
            div()
                .id(format!("hue-pick-{idx}"))
                .cursor_pointer()
                .flex_1()
                .h(px(18.))
                .rounded(px(4.))
                .bg(rgb(hex))
                .border_1()
                .border_color(if is_pick {
                    theme.foreground
                } else {
                    inner_ring
                })
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .hover(|s| s.top(px(-1.)))
                .active(|s| s.top(px(1.)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    on_accent(this, AccentPreset::Custom(hex), window, cx)
                })),
        );
    }

    let tone_stops = tone_stops_for_hue(active_hue, is_dark);
    let mut tone_strip = div().flex().items_center().gap_1().w_full();
    for (idx, hex) in tone_stops.into_iter().enumerate() {
        let is_pick = matches!(state.accent, AccentPreset::Custom(h) if h == hex);
        let tip: SharedString = format!("Tone {} ({})", idx + 1, format_hex_color(hex)).into();
        tone_strip = tone_strip.child(
            div()
                .id(format!("tone-pick-{idx}"))
                .cursor_pointer()
                .flex_1()
                .h(px(14.))
                .rounded(px(4.))
                .bg(rgb(hex))
                .border_1()
                .border_color(if is_pick {
                    theme.foreground
                } else {
                    inner_ring
                })
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .hover(|s| s.top(px(-1.)))
                .active(|s| s.top(px(1.)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    on_accent(this, AccentPreset::Custom(hex), window, cx)
                })),
        );
    }

    let input_border = if is_error {
        theme.danger
    } else {
        gpui_kit::transparent_black()
    };

    div()
        .p_2p5()
        .rounded(px(7.))
        .bg(theme.background)
        .border_1()
        .border_color(divider)
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_size(px(10.))
                        .font_semibold()
                        .text_color(theme.muted_foreground)
                        .child("CUSTOM COLOR"),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(theme.muted_foreground)
                        .child("Pick hue, refine tone, or enter hex"),
                ),
        )
        .child(hue_strip)
        .child(tone_strip)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .pt_0p5()
                .child(
                    div()
                        .id("custom-preview-dot")
                        .w(px(26.))
                        .h(px(26.))
                        .rounded(px(6.))
                        .bg(rgb(state.preview_hex))
                        .border_1()
                        .border_color(inner_ring)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .rounded(px(metrics_input_radius()))
                        .border_1()
                        .border_color(input_border)
                        .child(Input::new(state.custom_hex_input)),
                )
                .child(
                    Button::new("apply-custom-hex")
                        .label("Apply")
                        .outline()
                        .compact()
                        .disabled(!can_apply && !is_error)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_apply_custom_hex(this, window, cx)
                        })),
                ),
        )
        .child(
            div()
                .h(px(15.))
                .text_size(px(11.))
                .text_color(if is_error {
                    theme.danger
                } else {
                    theme.muted_foreground
                })
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(feedback_text),
        )
}

fn metrics_input_radius() -> f32 {
    crate::styles::theme::metrics::RADIUS_CONTROL
}

/// Renders the complete Appearance tab with theme selector, labeled swatches,
/// Hue + Tone custom color picker, and interactive Live Component Preview.
pub(super) fn render_appearance_tab<T: 'static>(
    state: AppearanceTabState<'_>,
    actions: AppearanceTabActions<T>,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider = divider_color(is_dark);
    let on_theme = actions.on_theme;
    let on_accent = actions.on_accent;
    let active_hex_label = format!(
        "{} · {}",
        state.accent.label(),
        format_hex_color(state.accent.swatch_hex(is_dark))
    );

    let controls_card = settings_card(cx)
        .child(
            div()
                .px_3p5()
                .py_3()
                .border_b_1()
                .border_color(divider)
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(div().text_size(px(12.5)).font_semibold().child("Theme"))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.muted_foreground)
                                .child("Carbon Dark, Soft Stone Light, or system."),
                        ),
                )
                .child(
                    segmented_track(cx)
                        .child(segment_item(
                            "win-theme-dark",
                            "Carbon",
                            state.appearance == Appearance::Dark,
                            cx,
                            cx.listener(move |this, _, window, cx| {
                                on_theme(this, Appearance::Dark, window, cx)
                            }),
                        ))
                        .child(segment_item(
                            "win-theme-light",
                            "Stone",
                            state.appearance == Appearance::Light,
                            cx,
                            cx.listener(move |this, _, window, cx| {
                                on_theme(this, Appearance::Light, window, cx)
                            }),
                        ))
                        .child(segment_item(
                            "win-theme-sys",
                            "System",
                            state.appearance == Appearance::System,
                            cx,
                            cx.listener(move |this, _, window, cx| {
                                on_theme(this, Appearance::System, window, cx)
                            }),
                        )),
                ),
        )
        .child(
            div()
                .px_3p5()
                .py_3()
                .flex()
                .flex_col()
                .gap_2p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_semibold()
                                .child("Accent Color"),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_medium()
                                .text_color(theme.muted_foreground)
                                .child(active_hex_label),
                        ),
                )
                .child(render_accent_swatches(
                    "swatch",
                    state.accent,
                    Some(state.preview_hex),
                    true,
                    cx,
                    on_accent,
                ))
                .child(render_custom_picker(
                    &state,
                    on_accent,
                    actions.on_apply_custom_hex,
                    cx,
                )),
        );

    let preview_card = render_live_preview(
        state.accent,
        state.preview_state,
        actions.preview_callbacks,
        cx,
    );

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(controls_card)
        .child(preview_card)
}
