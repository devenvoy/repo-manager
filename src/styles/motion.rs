//! Centralized tactile motion tokens and easing curves for GPUI.
//!
//! Inspired by Apple Fluid Interfaces, Raycast, and Linear:
//! - Fast, interruptible, snappy durations (95ms–220ms).
//! - Decelerating `ease_out_quint` curves for navigation and reveals.
//! - Critically-damped `spring_settle` for physical button/key releases.

use gpui_kit::{Animation, ElementId, IntoElement, px};
use std::time::Duration;

/// Instant physical press response.
pub const PRESS_MS: u64 = 95;
/// Hover wash, lift, and border response.
pub const HOVER_MS: u64 = 120;
/// Accordion / tree expand reveal.
pub const EXPAND_MS: u64 = 180;
/// Tab / navigation directional slide & fade.
pub const NAV_MS: u64 = 200;
/// Modal sheet / dialog entrance.
pub const SHEET_MS: u64 = 190;
/// Sidebar slide & fade open/close transition.
pub const SIDEBAR_MS: u64 = 200;
/// Crisp tactile button release settle.
pub const SPRING_MS: u64 = 200;

/// Linear interpolation between `from` and `to`.
#[inline]
pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t.clamp(0.0, 1.0)
}

/// Fast start with smooth long deceleration: `1 - (1 - t)^5`.
#[inline]
pub fn ease_out_quint(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(5)
}

/// Gentle deceleration: `1 - (1 - t)^3`.
#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Critically-damped spring progress for tactile release feedback (0 -> ~1.03 -> 1.0).
#[inline]
pub fn spring_settle(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let decay = (-7.5 * t).exp();
    1.0 - decay * (t * std::f32::consts::PI * 2.0).cos()
}

/// Applies a crisp fade transition when navigating between pages or tabs without shifting split-pane bounds.
///
/// Using opacity on the outer viewport keeps scrollbars, split rails, and hitboxes strictly inside
/// window bounds on every animation frame while still delivering smooth `ease_out_quint` motion.
pub fn animate_page_enter(
    id: impl Into<ElementId>,
    _direction: f32,
    element: impl IntoElement + StyledExtMarker,
) -> impl IntoElement {
    element.with_animation(
        id.into(),
        Animation::new(Duration::from_millis(NAV_MS)).with_easing(ease_out_quint),
        move |el, t| el.opacity(lerp(0.15, 1.0, t)),
    )
}

/// Applies a subtle vertical glide + fade transition when expanding a sidebar group or popover.
pub fn animate_expand_enter(
    id: impl Into<ElementId>,
    element: impl IntoElement + StyledExtMarker,
) -> impl IntoElement {
    element.with_animation(
        id.into(),
        Animation::new(Duration::from_millis(EXPAND_MS)).with_easing(ease_out_quint),
        |el, t| el.opacity(lerp(0.0, 1.0, t)).top(px(lerp(-6.0, 0.0, t))),
    )
}

/// Applies an upward glide + fade entrance for modal sheets and dialog panels.
pub fn animate_sheet_enter(
    id: impl Into<ElementId>,
    element: impl IntoElement + StyledExtMarker,
) -> impl IntoElement {
    element.with_animation(
        id.into(),
        Animation::new(Duration::from_millis(SHEET_MS)).with_easing(ease_out_quint),
        |el, t| el.opacity(lerp(0.0, 1.0, t)).top(px(lerp(12.0, 0.0, t))),
    )
}

/// Smoothly animates a sidebar container's width and opacity between collapsed (`0px`) and expanded (`target_width`).
/// When `anim_gen == 0` (initial mount), renders directly in its resting state without playing an entrance animation.
pub fn animate_sidebar_panel(
    anim_gen: u64,
    opening: bool,
    target_width: f32,
    element: impl IntoElement + StyledExtMarker,
) -> gpui_kit::AnyElement {
    use gpui_kit::IntoElement as _;
    let (from_w, to_w, from_op, to_op) = if opening {
        (0.0, target_width, 0.0, 1.0)
    } else {
        (target_width, 0.0, 1.0, 0.0)
    };
    if anim_gen == 0 {
        return element.w(px(to_w)).opacity(to_op).into_any_element();
    }
    element
        .with_animation(
            ElementId::Name(format!("sidebar-slide-{anim_gen}").into()),
            Animation::new(Duration::from_millis(SIDEBAR_MS)).with_easing(ease_out_quint),
            move |el, t| {
                el.w(px(lerp(from_w, to_w, t)))
                    .opacity(lerp(from_op, to_op, t))
            },
        )
        .into_any_element()
}

/// Helper marker trait for GPUI elements supporting `with_animation` and styling.
pub trait StyledExtMarker: gpui_kit::Styled + gpui_kit::AnimationExt + Sized + 'static {}
impl<T: gpui_kit::Styled + gpui_kit::AnimationExt + Sized + 'static> StyledExtMarker for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_durations_stay_snappy() {
        for ms in [
            PRESS_MS, HOVER_MS, EXPAND_MS, NAV_MS, SHEET_MS, SIDEBAR_MS, SPRING_MS,
        ] {
            assert!((95..=220).contains(&ms), "duration {ms}ms outside 95..=220");
        }
    }

    #[test]
    fn easing_curves_hit_endpoints_and_clamp() {
        assert_eq!(ease_out_quint(-0.5), 0.0);
        assert_eq!(ease_out_quint(0.0), 0.0);
        assert_eq!(ease_out_quint(1.0), 1.0);
        assert_eq!(ease_out_quint(1.5), 1.0);
        assert!(ease_out_quint(0.5) > 0.9, "quintic curve settles swiftly");
        assert!(ease_out_quint(0.25) < ease_out_quint(0.5));

        assert_eq!(ease_out_cubic(-0.5), 0.0);
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_out_cubic(1.5), 1.0);
        assert!(ease_out_cubic(0.5) > 0.8);

        assert_eq!(spring_settle(-0.2), 0.0);
        assert_eq!(spring_settle(0.0), 0.0);
        assert!(
            spring_settle(0.5) > 1.0,
            "spring overshoots slightly before settling"
        );
        assert!((spring_settle(1.0) - 1.0).abs() < 0.01);
        assert!((spring_settle(1.5) - 1.0).abs() < 0.01);

        assert_eq!(lerp(10.0, 20.0, -1.0), 10.0);
        assert_eq!(lerp(10.0, 20.0, 0.5), 15.0);
        assert_eq!(lerp(10.0, 20.0, 2.0), 20.0);
    }
}
