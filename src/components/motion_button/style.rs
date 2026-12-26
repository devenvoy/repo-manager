//! Variant palette and shadow resolution for [`super::Button`].

use crate::colors::rgb;
use crate::styles::theme::contrasting_ink;
use gpui_kit::component::Theme;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::{BoxShadow, Hsla, black, point, px, white};

pub(super) struct ButtonStyle {
    pub(super) bg: Hsla,
    pub(super) border: Hsla,
    pub(super) fg: Hsla,
    pub(super) shadows: Vec<BoxShadow>,
    pub(super) show_hover_sheen: bool,
}

pub(super) struct StyleContext {
    pub(super) variant: ButtonVariant,
    pub(super) is_outline: bool,
    pub(super) is_dark: bool,
    pub(super) hovered: bool,
    pub(super) pressed: bool,
}

pub(super) fn hsla_to_hex(color: Hsla) -> u32 {
    let c = color.to_rgb();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (byte(c.r) << 16) | (byte(c.g) << 8) | byte(c.b)
}

pub(super) fn focus_ring_color(theme: &Theme) -> Hsla {
    if crate::styles::theme::is_dark_theme(theme) {
        theme.primary.opacity(0.55)
    } else {
        theme.primary.opacity(0.45)
    }
}

/// Zero-shift 2px keyboard focus ring matching `docs/redesign-app.html`'s `:focus-visible`.
pub(crate) fn focus_ring_shadow(theme: &Theme) -> BoxShadow {
    BoxShadow {
        color: focus_ring_color(theme),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(2.),
        inset: false,
    }
}

pub(super) fn resolve_button_style(ctx: StyleContext, theme: &Theme) -> ButtonStyle {
    match ctx.variant {
        ButtonVariant::Ghost => ghost_style(ctx, theme),
        ButtonVariant::Primary => primary_style(ctx, theme),
        ButtonVariant::Danger if ctx.is_outline => danger_outline_style(ctx, theme),
        ButtonVariant::Danger => danger_style(ctx, theme),
        _ if ctx.is_outline => outline_style(ctx, theme),
        _ => secondary_style(ctx, theme),
    }
}

fn ghost_style(ctx: StyleContext, theme: &Theme) -> ButtonStyle {
    let bg = if ctx.pressed {
        if ctx.is_dark {
            white().opacity(0.11)
        } else {
            black().opacity(0.09)
        }
    } else if ctx.hovered {
        if ctx.is_dark {
            white().opacity(0.07)
        } else {
            black().opacity(0.055)
        }
    } else {
        theme.transparent
    };
    let fg = if ctx.hovered || ctx.pressed {
        theme.foreground
    } else {
        theme.foreground.opacity(0.80)
    };
    ButtonStyle {
        bg,
        border: theme.transparent,
        fg,
        shadows: vec![],
        show_hover_sheen: false,
    }
}

fn primary_style(ctx: StyleContext, theme: &Theme) -> ButtonStyle {
    let bg = if ctx.pressed {
        theme.button_primary_active
    } else if ctx.hovered {
        theme.button_primary_hover
    } else {
        theme.button_primary
    };
    let border = if ctx.is_dark {
        white().opacity(0.14)
    } else {
        black().opacity(0.14)
    };
    let (drop_alpha, drop_y, drop_blur) = if ctx.pressed {
        (0.08, 0., 1.)
    } else if ctx.hovered {
        (0.28, 2., 6.)
    } else {
        (0.18, 1., 2.)
    };
    ButtonStyle {
        bg,
        border,
        fg: theme.button_primary_foreground,
        shadows: vec![
            drop_shadow(black().opacity(drop_alpha), drop_y, drop_blur),
            top_bevel(white().opacity(if ctx.is_dark { 0.30 } else { 0.18 })),
        ],
        show_hover_sheen: true,
    }
}

fn danger_outline_style(ctx: StyleContext, theme: &Theme) -> ButtonStyle {
    let bg = if ctx.pressed {
        theme.danger.opacity(0.16)
    } else if ctx.hovered {
        theme.danger.opacity(0.10)
    } else {
        theme.transparent
    };
    let border = if ctx.pressed {
        theme.danger.opacity(0.45)
    } else if ctx.hovered {
        theme.danger.opacity(0.36)
    } else {
        theme.danger.opacity(0.28)
    };
    ButtonStyle {
        bg,
        border,
        fg: theme.danger,
        shadows: vec![],
        show_hover_sheen: false,
    }
}

fn danger_style(ctx: StyleContext, theme: &Theme) -> ButtonStyle {
    let bg = if ctx.pressed {
        theme.danger.opacity(0.82)
    } else if ctx.hovered {
        theme.danger
    } else {
        theme.danger.opacity(0.92)
    };
    // Pick WCAG-safe ink so Carbon Dark `#F87171` uses dark ink instead of low-contrast white.
    let fg = rgb(contrasting_ink(hsla_to_hex(theme.danger))).into();
    let (drop_alpha, drop_y, drop_blur) = if ctx.pressed {
        (0.08, 0., 2.)
    } else if ctx.hovered {
        (0.28, 1.5, 6.)
    } else {
        (0.18, 1.5, 2.)
    };
    ButtonStyle {
        bg,
        border: theme.danger.opacity(0.95),
        fg,
        shadows: vec![drop_shadow(black().opacity(drop_alpha), drop_y, drop_blur)],
        show_hover_sheen: true,
    }
}

fn outline_style(ctx: StyleContext, theme: &Theme) -> ButtonStyle {
    let bg = if ctx.pressed {
        if ctx.is_dark {
            white().opacity(0.085)
        } else {
            black().opacity(0.075)
        }
    } else if ctx.hovered {
        if ctx.is_dark {
            white().opacity(0.045)
        } else {
            black().opacity(0.035)
        }
    } else {
        theme.transparent
    };
    let border = if ctx.pressed {
        theme.foreground.opacity(0.32)
    } else if ctx.hovered {
        theme.foreground.opacity(0.24)
    } else {
        theme.border
    };
    ButtonStyle {
        bg,
        border,
        fg: theme.foreground,
        shadows: vec![],
        show_hover_sheen: false,
    }
}

fn secondary_style(ctx: StyleContext, theme: &Theme) -> ButtonStyle {
    let bg = if ctx.pressed {
        if ctx.is_dark {
            white().opacity(0.06)
        } else {
            black().opacity(0.06)
        }
    } else if ctx.hovered {
        theme.muted
    } else {
        theme.secondary
    };
    let border = if ctx.pressed {
        theme.foreground.opacity(0.28)
    } else if ctx.hovered {
        theme.foreground.opacity(0.24)
    } else {
        theme.border
    };
    let shadows = if ctx.pressed {
        vec![BoxShadow {
            color: black().opacity(if ctx.is_dark { 0.35 } else { 0.08 }),
            offset: point(px(0.), px(1.)),
            blur_radius: px(2.),
            spread_radius: px(0.),
            inset: true,
        }]
    } else {
        let drop_alpha = match (ctx.is_dark, ctx.hovered) {
            (true, true) => 0.34,
            (true, false) => 0.22,
            (false, true) => 0.10,
            (false, false) => 0.05,
        };
        let bevel_alpha = if ctx.is_dark {
            if ctx.hovered { 0.10 } else { 0.06 }
        } else {
            0.85
        };
        vec![
            drop_shadow(
                black().opacity(drop_alpha),
                if ctx.hovered { 2. } else { 1. },
                if ctx.hovered { 5. } else { 2. },
            ),
            top_bevel(white().opacity(bevel_alpha)),
        ]
    };
    ButtonStyle {
        bg,
        border,
        fg: theme.foreground,
        shadows,
        show_hover_sheen: true,
    }
}

fn drop_shadow(color: Hsla, offset_y: f32, blur_radius: f32) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.), px(offset_y)),
        blur_radius: px(blur_radius),
        spread_radius: px(0.),
        inset: false,
    }
}

fn top_bevel(color: Hsla) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.), px(1.)),
        blur_radius: px(0.),
        spread_radius: px(0.),
        inset: true,
    }
}
