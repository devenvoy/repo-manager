use super::Button;
use super::state::VisualState;
use super::style::{StyleContext, focus_ring_shadow, hsla_to_hex, resolve_button_style};
use crate::colors::rgb;
use crate::styles::theme::{AccentPreset, apply_theme, contrast_ratio, contrasting_ink, palette};
use gpui_kit::component::Theme;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::px;
use std::time::{Duration, Instant};

#[test]
fn danger_outline_matches_prototype_contract() {
    let mut theme = Theme::default();
    for is_dark in [true, false] {
        apply_theme(&mut theme, is_dark, AccentPreset::Mono);

        let rest = resolve_button_style(
            StyleContext {
                variant: ButtonVariant::Danger,
                is_outline: true,
                is_dark,
                hovered: false,
                pressed: false,
            },
            &theme,
        );
        assert_eq!(rest.bg, theme.transparent);
        assert_eq!(rest.fg, theme.danger);
        assert!(rest.shadows.is_empty());
        assert!(!rest.show_hover_sheen);

        let hover = resolve_button_style(
            StyleContext {
                variant: ButtonVariant::Danger,
                is_outline: true,
                is_dark,
                hovered: true,
                pressed: false,
            },
            &theme,
        );
        assert!(hover.bg.a > 0.0);
        assert_eq!(hover.fg, theme.danger);

        let ring = focus_ring_shadow(&theme);
        assert_eq!(ring.spread_radius, px(2.));
        assert_eq!(ring.blur_radius, px(0.));
        assert!(ring.color.a > 0.4);
    }
}

#[test]
fn button_debounce_default_and_custom() {
    let btn = Button::new("test-btn");
    assert_eq!(btn.debounce, Duration::from_millis(300));

    let btn_custom = btn.debounce(Duration::from_millis(150));
    assert_eq!(btn_custom.debounce, Duration::from_millis(150));

    let btn_ms = Button::new("test-ms").debounce_ms(500);
    assert_eq!(btn_ms.debounce, Duration::from_millis(500));
}

#[test]
fn try_accept_click_enforces_debounce_window() {
    let mut state = VisualState::default();
    let debounce = Duration::from_millis(300);
    let t0 = Instant::now();

    assert!(state.try_accept_click(t0, debounce));
    assert_eq!(state.presses, 1);

    // Duplicate inside window is rejected and clears pressed flag.
    state.pressed = true;
    assert!(!state.try_accept_click(t0 + Duration::from_millis(10), debounce));
    assert!(!state.pressed);
    assert_eq!(state.presses, 1);

    // Exact boundary and beyond are accepted.
    assert!(state.try_accept_click(t0 + Duration::from_millis(300), debounce));
    assert_eq!(state.presses, 2);

    // Zero debounce accepts consecutive clicks immediately.
    assert!(state.try_accept_click(t0 + Duration::from_millis(300), Duration::ZERO));
    assert_eq!(state.presses, 3);
}

#[test]
fn danger_button_foreground_passes_wcag_aa_in_both_themes() {
    for danger_hex in [palette::DARK_DANGER, palette::LIGHT_DANGER] {
        let color: gpui_kit::Hsla = rgb(danger_hex).into();
        let fg = contrasting_ink(hsla_to_hex(color));
        assert!(
            contrast_ratio(danger_hex, fg) >= 4.5,
            "danger #{danger_hex:06X} with fg #{fg:06X} must meet WCAG AA"
        );
    }
}
