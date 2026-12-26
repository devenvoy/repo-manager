//! Theme-aware image and initials framing with true 1px inset hairline overlays.

use crate::modules::icon_thumbnails::resolve_crisp_icon_path;
use crate::styles::theme::{icon_ring_color, is_dark_theme};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{
    App, IntoElement, ObjectFit, ParentElement as _, RenderOnce, SharedString, Styled as _,
    StyledImage as _, Window, div, img, px,
};
use std::path::{Path, PathBuf};

fn icon_radius(size_px: f32) -> f32 {
    (size_px * 0.22).round().max(4.)
}

fn apply_shape<T: StyledExtShape>(el: T, size_px: f32, circular: bool) -> T {
    if circular {
        el.rounded_full()
    } else {
        el.rounded(px(icon_radius(size_px)))
    }
}

trait StyledExtShape: gpui_kit::Styled + Sized {}
impl<T: gpui_kit::Styled> StyledExtShape for T {}

fn inset_ring(size_px: f32, circular: bool, ring: gpui_kit::Hsla) -> gpui_kit::Div {
    apply_shape(
        div().absolute().inset_0().border_1().border_color(ring),
        size_px,
        circular,
    )
}

pub(super) fn render_initials_surface(
    initials: SharedString,
    size_px: f32,
    circular: bool,
    theme: &Theme,
) -> gpui_kit::Div {
    let ring = icon_ring_color(is_dark_theme(theme));
    let font_size = (size_px * if circular { 0.40 } else { 0.38 })
        .round()
        .max(10.);

    apply_shape(
        div()
            .relative()
            .w(px(size_px))
            .h(px(size_px))
            .flex_shrink_0()
            .bg(theme.muted)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(font_size))
            .font_semibold()
            .text_color(theme.foreground.opacity(0.86))
            .child(initials),
        size_px,
        circular,
    )
    .child(inset_ring(size_px, circular, ring))
}

pub(super) fn render_framed_image(
    path: &Path,
    fallback_initials: SharedString,
    size_px: f32,
    circular: bool,
    theme: &Theme,
) -> gpui_kit::Div {
    let ring = icon_ring_color(is_dark_theme(theme));
    let crisp_path = resolve_crisp_icon_path(path, size_px);

    let image = apply_shape(
        img(crisp_path).size_full().object_fit(ObjectFit::Cover),
        size_px,
        circular,
    )
    .with_fallback(move || {
        InitialsBadge {
            initials: fallback_initials.clone(),
            size_px,
            circular,
        }
        .into_any_element()
    });

    apply_shape(
        div()
            .relative()
            .w(px(size_px))
            .h(px(size_px))
            .flex_shrink_0()
            .overflow_hidden(),
        size_px,
        circular,
    )
    .child(image)
    .child(inset_ring(size_px, circular, ring))
}

#[derive(IntoElement)]
pub(super) struct InitialsBadge {
    pub(super) initials: SharedString,
    pub(super) size_px: f32,
    pub(super) circular: bool,
}

impl RenderOnce for InitialsBadge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        render_initials_surface(self.initials, self.size_px, self.circular, cx.theme())
    }
}

#[derive(IntoElement)]
pub(super) struct FramedIcon {
    pub(super) fallback_initials: SharedString,
    pub(super) size_px: f32,
    pub(super) image_path: PathBuf,
    pub(super) circular: bool,
}

impl RenderOnce for FramedIcon {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        render_framed_image(
            &self.image_path,
            self.fallback_initials,
            self.size_px,
            self.circular,
            cx.theme(),
        )
    }
}
