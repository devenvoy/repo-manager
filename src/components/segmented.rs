//! Tactile inset segmented control with elevated active thumb, keyboard focus ring,
//! and animated selection.

use crate::components::motion_button::focus_ring_shadow;
use crate::styles::motion::{HOVER_MS, ease_out_quint, lerp};
use crate::styles::theme::is_dark_theme;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    Animation, AnimationExt as _, App, BoxShadow, ClickEvent, ElementId, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, black, div, point, px, white,
};
use std::rc::Rc;
use std::time::Duration;

type SegmentClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Container track for mutually exclusive options.
pub fn segmented_track<T: 'static>(cx: &gpui_kit::Context<T>) -> gpui_kit::Div {
    let is_dark = is_dark_theme(cx.theme());
    let track_bg = if is_dark {
        black().opacity(0.32)
    } else {
        cx.theme().muted
    };
    let track_border = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.075)
    };

    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap_0p5()
        .p(px(2.))
        .rounded(px(7.))
        .bg(track_bg)
        .border_1()
        .border_color(track_border)
}

#[derive(IntoElement)]
struct SegmentItem {
    id: ElementId,
    label: SharedString,
    active: bool,
    on_click: SegmentClickHandler,
}

impl RenderOnce for SegmentItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id_tag = format!("{:?}", self.id);
        let focus_handle = window
            .use_keyed_state(format!("seg-focus-{id_tag}"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();

        let theme = cx.theme();
        let is_dark = is_dark_theme(theme);
        let focus_ring = focus_ring_shadow(theme);
        let active_bg = if is_dark {
            white().opacity(0.13)
        } else {
            theme.secondary
        };
        let active_border = if is_dark {
            white().opacity(0.11)
        } else {
            black().opacity(0.09)
        };
        let hover_bg = if is_dark {
            white().opacity(0.065)
        } else {
            black().opacity(0.05)
        };
        let thumb_shadows = vec![
            BoxShadow {
                color: black().opacity(if is_dark { 0.42 } else { 0.11 }),
                offset: point(px(0.), px(1.)),
                blur_radius: px(2.),
                spread_radius: px(0.),
                inset: false,
            },
            BoxShadow {
                color: white().opacity(if is_dark { 0.08 } else { 0.55 }),
                offset: point(px(0.), px(1.)),
                blur_radius: px(0.),
                spread_radius: px(0.),
                inset: true,
            },
        ];
        let on_click = self.on_click;

        let item = div()
            .id(self.id)
            .relative()
            .track_focus(&focus_handle)
            .tab_stop(true)
            .focus_visible(move |s| s.shadow(vec![focus_ring]))
            .h(px(22.))
            .px_2p5()
            .rounded(px(5.))
            .border_1()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(11.5))
            .whitespace_nowrap()
            .flex_shrink_0()
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                // Reserve focus ring for keyboard navigation (`:focus-visible`).
                window.prevent_default();
            })
            .on_click(move |event, window, cx| on_click(event, window, cx));

        if self.active {
            let anim_id: SharedString = format!("seg-active-{id_tag}").into();
            item.cursor_default()
                .bg(active_bg)
                .border_color(active_border)
                .shadow(thumb_shadows)
                .font_semibold()
                .text_color(theme.foreground)
                .child(self.label)
                .with_animation(
                    ElementId::Name(anim_id),
                    Animation::new(Duration::from_millis(HOVER_MS)).with_easing(ease_out_quint),
                    |el, t| el.opacity(lerp(0.68, 1.0, t)).top(px(lerp(1.0, 0.0, t))),
                )
                .into_any_element()
        } else {
            let fg = theme.foreground;
            item.cursor_pointer()
                .border_color(theme.transparent)
                .font_medium()
                .text_color(theme.muted_foreground)
                .hover(move |s| s.bg(hover_bg).text_color(fg))
                .active(|s| s.top(px(1.)))
                .child(self.label)
                .into_any_element()
        }
    }
}

/// One segment item rendered inside [`segmented_track`] with crisp hover/press,
/// keyboard focus-visible ring, and settle animation.
///
/// Both active and inactive segments reserve a 1px border so selection never shifts sibling width.
pub fn segment_item<T: 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    _cx: &gpui_kit::Context<T>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    SegmentItem {
        id: id.into(),
        label: label.into(),
        active,
        on_click: Rc::new(on_click),
    }
}
