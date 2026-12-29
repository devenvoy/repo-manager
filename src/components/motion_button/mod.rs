//! Tactile native desktop button component aligned with the Carbon & Paper palette.
//!
//! Splits click debounce (`state.rs`) and variant styling (`style.rs`) away from
//! element composition here.

mod state;
mod style;
#[cfg(test)]
mod tests;

use crate::styles::motion::{HOVER_MS, SPRING_MS, ease_out_quint, lerp, spring_settle};
use crate::styles::theme::{is_dark_theme, metrics};
use gpui_kit::base::{Disableable, StyledExt as _};
use gpui_kit::component::button::{ButtonVariant, ButtonVariants};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::{
    Animation, AnimationExt as _, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, RenderOnce, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, black, div, px, white,
};
use state::VisualState;
use std::rc::Rc;
use std::time::{Duration, Instant};
pub(crate) use style::focus_ring_shadow;
use style::{StyleContext, resolve_button_style};

type ButtonClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Option<SharedString>,
    icon: Option<gpui_kit::AnyElement>,
    tooltip: Option<SharedString>,
    loading: bool,
    variant: ButtonVariant,
    is_outline: bool,
    compact: bool,
    disabled: bool,
    debounce: Duration,
    on_click: Option<ButtonClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            icon: None,
            tooltip: None,
            loading: false,
            variant: ButtonVariant::Default,
            is_outline: false,
            compact: false,
            disabled: false,
            debounce: Duration::from_millis(300),
            on_click: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    /// Renders a lighter transparent-rest bordered button when using the default variant.
    pub fn outline(mut self) -> Self {
        self.is_outline = true;
        self
    }

    /// Uses the compact `.btn-sm` desktop metrics (`26px` height, `11.5px` font, `9px` x-padding).
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn debounce(mut self, duration: Duration) -> Self {
        self.debounce = duration;
        self
    }

    pub fn debounce_ms(mut self, millis: u64) -> Self {
        self.debounce = Duration::from_millis(millis);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl ButtonVariants for Button {
    fn with_variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }
}

impl Disableable for Button {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id_tag = format!("{:?}", self.id);
        let visual = window.use_keyed_state(format!("button-visual-{id_tag}"), cx, |_, _| {
            VisualState::default()
        });
        let focus_handle = window
            .use_keyed_state(format!("button-focus-{id_tag}"), cx, |_, cx| {
                cx.focus_handle()
            })
            .read(cx)
            .clone();
        let state = visual.read(cx);
        let is_disabled = self.disabled || self.loading;
        let hovered = state.hovered && !is_disabled;
        let pressed = state.pressed && !is_disabled;
        let hover_seq = state.hover_seq;
        let presses = state.presses;

        let theme = cx.theme();
        let is_dark = is_dark_theme(theme);
        let focus_ring = focus_ring_shadow(theme);
        let look = resolve_button_style(
            StyleContext {
                variant: self.variant,
                is_outline: self.is_outline,
                is_dark,
                hovered,
                pressed,
            },
            theme,
        );

        let press_y = if pressed { px(1.) } else { px(0.) };
        let surface_id: SharedString = format!("btn-surf-{id_tag}").into();
        let has_label = self.label.is_some();

        let mut surface = div()
            .id(ElementId::Name(surface_id))
            .relative()
            .top(press_y)
            .track_focus(&focus_handle)
            .tab_stop(!is_disabled)
            .focus_visible(move |s| s.shadow(vec![focus_ring]))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .min_h(px(if self.compact { 26. } else { 28. }))
            .min_w(px(if self.compact { 26. } else { 28. }))
            .rounded(px(metrics::RADIUS_CONTROL))
            .border_1()
            .border_color(look.border)
            .bg(look.bg)
            .shadow(look.shadows);
        if self.compact {
            surface = surface.h(px(26.));
        }

        surface = if self.loading {
            surface.opacity(0.78).cursor_default()
        } else if is_disabled {
            surface.opacity(0.42).cursor_not_allowed()
        } else {
            surface.cursor_pointer()
        };

        if hovered && look.show_hover_sheen {
            surface = surface.child(hover_sheen(&id_tag, hover_seq, is_dark));
        }

        let mut content = div()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(if self.compact { 5. } else { 6. }))
            .text_color(look.fg)
            .font_medium()
            .text_size(px(if self.compact { 11.5 } else { 12. }))
            .whitespace_nowrap();
        content = if self.compact {
            content.py_0()
        } else {
            content.py_1()
        };
        content = if has_label {
            if self.compact {
                content.px(px(9.))
            } else {
                content.px_2p5()
            }
        } else {
            content.px_1p5()
        };

        if self.loading {
            content = content.child(Spinner::new().xsmall().color(look.fg));
        } else if let Some(icon) = self.icon {
            content = content.child(icon);
        }
        if let Some(label) = self.label {
            content = content.child(label);
        }

        let animated_content = if presses > 0 && !pressed {
            div()
                .flex()
                .items_center()
                .justify_center()
                .child(content)
                .with_animation(
                    ElementId::Name(format!("btn-spring-{id_tag}-{presses}").into()),
                    Animation::new(Duration::from_millis(SPRING_MS)),
                    |el, t| {
                        let offset = (1.0 - spring_settle(t)) * 1.5;
                        el.relative().top(px(offset))
                    },
                )
                .into_any_element()
        } else {
            content.into_any_element()
        };

        surface = surface.child(animated_content);

        if let Some(tooltip_text) = self.tooltip {
            surface = surface
                .tooltip(move |window, cx| Tooltip::new(tooltip_text.clone()).build(window, cx));
        }

        bind_interactions(surface, visual, is_disabled, self.debounce, self.on_click)
            .into_any_element()
    }
}

fn hover_sheen(id_tag: &str, hover_seq: u64, is_dark: bool) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .rounded(px(metrics::RADIUS_CONTROL))
        .bg(if is_dark {
            white().opacity(0.04)
        } else {
            black().opacity(0.025)
        })
        .with_animation(
            ElementId::Name(format!("btn-sheen-{id_tag}-{hover_seq}").into()),
            Animation::new(Duration::from_millis(HOVER_MS)).with_easing(ease_out_quint),
            |el, t| el.opacity(lerp(0.0, 1.0, t)),
        )
}

fn bind_interactions(
    surface: gpui_kit::Stateful<gpui_kit::Div>,
    visual: gpui_kit::Entity<VisualState>,
    is_disabled: bool,
    debounce: Duration,
    click_handler: Option<ButtonClickHandler>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    surface
        .on_hover({
            let visual = visual.clone();
            move |is_hovered, _, cx| {
                visual.update(cx, |state, cx| {
                    if state.hovered != *is_hovered {
                        state.hovered = *is_hovered;
                        if *is_hovered {
                            state.hover_seq = state.hover_seq.wrapping_add(1);
                        } else {
                            state.pressed = false;
                        }
                        cx.notify();
                    }
                });
            }
        })
        .on_mouse_down(MouseButton::Left, {
            let visual = visual.clone();
            move |_, window, cx| {
                if is_disabled {
                    return;
                }
                // Keep focus ring reserved for keyboard navigation (`:focus-visible`).
                window.prevent_default();
                visual.update(cx, |state, cx| {
                    state.pressed = true;
                    cx.notify();
                });
            }
        })
        .on_mouse_up(MouseButton::Left, {
            let visual = visual.clone();
            move |_, _, cx| release_press(&visual, cx)
        })
        .on_mouse_up_out(MouseButton::Left, {
            let visual = visual.clone();
            move |_, _, cx| release_press(&visual, cx)
        })
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            if is_disabled {
                return;
            }
            let now = Instant::now();
            let should_fire = visual.update(cx, |state, cx| {
                let accepted = state.try_accept_click(now, debounce);
                if accepted {
                    cx.notify();
                }
                accepted
            });
            if should_fire && let Some(handler) = &click_handler {
                handler(event, window, cx);
            }
        })
}

fn release_press(visual: &gpui_kit::Entity<VisualState>, cx: &mut App) {
    visual.update(cx, |state, cx| {
        if state.pressed {
            state.pressed = false;
            cx.notify();
        }
    });
}
