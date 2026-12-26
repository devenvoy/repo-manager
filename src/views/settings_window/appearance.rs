//! Appearance preferences tab: Theme switcher, visual color swatches, custom picker, and live component preview.

use crate::colors::rgb;
use crate::components::badge::{PillVariant, checkbox, status_pill};
use crate::components::icons::check_icon;
use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::settings::Appearance;
use crate::styles::theme::{
    AccentPreset, contrasting_ink, format_hex_color, hsl_to_rgb_hex, is_dark_theme, parse_hex_color,
};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, black, div, px, white,
};

const HUE_STOPS: [f32; 12] = [
    0.0, 22.0, 40.0, 60.0, 110.0, 145.0, 175.0, 200.0, 222.0, 255.0, 290.0, 330.0,
];

#[allow(clippy::too_many_arguments)]
pub(super) fn render_appearance_tab<T: 'static>(
    appearance: Appearance,
    accent: AccentPreset,
    custom_hex_input: &Entity<InputState>,
    cx: &Context<T>,
    on_theme: impl Fn(&mut T, Appearance, &mut Window, &mut Context<T>) + Copy + 'static,
    on_accent: impl Fn(&mut T, AccentPreset, &mut Window, &mut Context<T>) + Copy + 'static,
    on_apply_custom_hex: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.09)
    };

    // Visual circular swatches (Mono, Copper, Emerald, Slate, Amber, Rose, Custom)
    let mut swatches = div().flex().items_center().flex_wrap().gap_2();
    for preset in AccentPreset::BUILTINS {
        let hex = preset.swatch_hex(is_dark);
        let selected = accent == preset;
        let check_fg = rgb(contrasting_ink(hex));
        swatches = swatches.child(
            div()
                .id(format!("swatch-{}", preset.label()))
                .cursor_pointer()
                .w(px(26.))
                .h(px(26.))
                .rounded_full()
                .p(px(2.))
                .border_2()
                .border_color(if selected {
                    cx.theme().foreground
                } else {
                    gpui_kit::transparent_black()
                })
                .flex()
                .items_center()
                .justify_center()
                .hover(|s| s.top(px(-1.)))
                .active(|s| s.top(px(1.)))
                .on_click(
                    cx.listener(move |this, _, window, cx| on_accent(this, preset, window, cx)),
                )
                .child(
                    div()
                        .size_full()
                        .rounded_full()
                        .bg(rgb(hex))
                        .border_1()
                        .border_color(if is_dark {
                            white().opacity(0.18)
                        } else {
                            black().opacity(0.18)
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(if selected {
                            check_icon()
                                .w(px(11.))
                                .h(px(11.))
                                .text_color(check_fg)
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                ),
        );
    }

    // Custom swatch trigger
    let custom_hex = match accent {
        AccentPreset::Custom(h) => h,
        _ => parse_hex_color(&custom_hex_input.read(cx).value()).unwrap_or(0x7C5CFF),
    };
    let custom_selected = accent.is_custom();
    let custom_check_fg = rgb(contrasting_ink(custom_hex));
    swatches = swatches.child(
        div()
            .id("swatch-custom")
            .cursor_pointer()
            .w(px(26.))
            .h(px(26.))
            .rounded_full()
            .p(px(2.))
            .border_2()
            .border_color(if custom_selected {
                cx.theme().foreground
            } else {
                cx.theme().border
            })
            .flex()
            .items_center()
            .justify_center()
            .hover(|s| s.top(px(-1.)))
            .on_click(cx.listener(move |this, _, window, cx| {
                on_accent(this, AccentPreset::Custom(custom_hex), window, cx)
            }))
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .bg(rgb(custom_hex))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .font_semibold()
                    .text_color(custom_check_fg)
                    .child(if custom_selected { "✓" } else { "+" }),
            ),
    );

    // Quick Hue strip + Hex input for custom color picking
    let mut hue_strip = div().flex().items_center().gap_1().w_full();
    for (idx, hue) in HUE_STOPS.into_iter().enumerate() {
        let light = if is_dark { 0.62 } else { 0.46 };
        let hex = hsl_to_rgb_hex(hue, 0.68, light);
        let is_pick = matches!(accent, AccentPreset::Custom(h) if h == hex);
        hue_strip = hue_strip.child(
            div()
                .id(format!("hue-pick-{idx}"))
                .cursor_pointer()
                .flex_1()
                .h(px(20.))
                .rounded(px(4.))
                .bg(rgb(hex))
                .border_1()
                .border_color(if is_pick {
                    cx.theme().foreground
                } else {
                    black().opacity(0.14)
                })
                .hover(|s| s.top(px(-1.)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    on_accent(this, AccentPreset::Custom(hex), window, cx)
                })),
        );
    }

    let current_label = format!(
        "{} · {}",
        accent.label(),
        format_hex_color(accent.swatch_hex(is_dark))
    );

    // Live Component Preview card directly below the picker
    let preview_card = div()
        .rounded(px(9.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px_3p5()
                .py_2()
                .border_b_1()
                .border_color(divider)
                .bg(cx.theme().muted.opacity(0.75))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.))
                        .font_semibold()
                        .text_color(cx.theme().muted_foreground)
                        .child("LIVE PREVIEW"),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(cx.theme().muted_foreground)
                        .child(current_label.clone()),
                ),
        )
        .child(
            div()
                .p_3p5()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(Button::new("prev-btn-primary").label("Primary").primary())
                        .child(
                            Button::new("prev-btn-secondary")
                                .label("Secondary")
                                .outline(),
                        )
                        .child(Button::new("prev-btn-ghost").label("Ghost").ghost())
                        .child(status_pill(
                            "Updated",
                            PillVariant::Primary,
                            true,
                            cx.theme(),
                        ))
                        .child(status_pill(
                            "Latest",
                            PillVariant::Success,
                            false,
                            cx.theme(),
                        ))
                        .child(status_pill(
                            "Behind",
                            PillVariant::Warning,
                            false,
                            cx.theme(),
                        )),
                )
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
                                .child(checkbox(true, cx.theme()))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(cx.theme().foreground)
                                        .child("Track releases"),
                                ),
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
                                        .h(px(5.))
                                        .flex_1()
                                        .rounded_full()
                                        .bg(cx.theme().muted)
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui_kit::relative(0.68))
                                                .rounded_full()
                                                .bg(cx.theme().primary),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child("68%"),
                                ),
                        ),
                )
                .child(
                    segmented_track(cx)
                        .child(segment_item("prev-seg-1", "All", true, cx, |_, _, _| {}))
                        .child(segment_item(
                            "prev-seg-2",
                            "Behind",
                            false,
                            cx,
                            |_, _, _| {},
                        ))
                        .child(segment_item("prev-seg-3", "Clean", false, cx, |_, _, _| {})),
                ),
        );

    div()
        .flex()
        .flex_col()
        .gap_3p5()
        .child(
            div()
                .rounded(px(9.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .overflow_hidden()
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
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Carbon Dark, Soft Stone Light, or system."),
                                ),
                        )
                        .child(
                            segmented_track(cx)
                                .child(segment_item(
                                    "win-theme-dark",
                                    "Carbon",
                                    appearance == Appearance::Dark,
                                    cx,
                                    cx.listener(move |this, _, window, cx| {
                                        on_theme(this, Appearance::Dark, window, cx)
                                    }),
                                ))
                                .child(segment_item(
                                    "win-theme-light",
                                    "Stone",
                                    appearance == Appearance::Light,
                                    cx,
                                    cx.listener(move |this, _, window, cx| {
                                        on_theme(this, Appearance::Light, window, cx)
                                    }),
                                ))
                                .child(segment_item(
                                    "win-theme-sys",
                                    "System",
                                    appearance == Appearance::System,
                                    cx,
                                    cx.listener(move |this, _, window, cx| {
                                        on_theme(this, Appearance::System, window, cx)
                                    }),
                                )),
                        ),
                )
                .child(
                    div()
                        .p_3p5()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_0p5()
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_semibold()
                                                .child("Accent Color"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(cx.theme().muted_foreground)
                                                .child(current_label),
                                        ),
                                )
                                .child(swatches),
                        )
                        .child(
                            div()
                                .p_2p5()
                                .rounded(px(7.))
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(divider)
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_semibold()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("CUSTOM COLOR PICKER"),
                                )
                                .child(hue_strip)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .w(px(26.))
                                                .h(px(26.))
                                                .rounded(px(6.))
                                                .bg(rgb(custom_hex))
                                                .border_1()
                                                .border_color(cx.theme().border)
                                                .flex_shrink_0(),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(Input::new(custom_hex_input)),
                                        )
                                        .child(
                                            Button::new("apply-custom-hex")
                                                .label("Apply")
                                                .outline()
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        on_apply_custom_hex(this, window, cx)
                                                    },
                                                )),
                                        ),
                                ),
                        ),
                ),
        )
        .child(preview_card)
}
