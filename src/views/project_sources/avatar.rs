//! Circular source profile avatar with `ObjectFit::Cover` and inset ring.

use crate::components::avatar::source_initials_circle;
use crate::components::provider_icon::provider_icon;
use crate::styles::theme::{icon_ring_color, is_dark_theme};
use crate::workspace::ProviderChoice;
use crate::workspace_sources::WorkspaceSource;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, Context, IntoElement, ObjectFit, ParentElement as _, Styled as _, StyledImage as _,
    div, img, px,
};

pub(super) fn provider_choice(provider: &str) -> ProviderChoice {
    ProviderChoice::from_source_provider(provider)
}

/// Renders a crisp circular avatar (34px directory default) with a tiny provider badge.
pub(crate) fn profile_image<T: 'static>(source: &WorkspaceSource, cx: &Context<T>) -> AnyElement {
    profile_image_sized(source, 34., cx)
}

pub(crate) fn profile_image_sized<T: 'static>(
    source: &WorkspaceSource,
    size: f32,
    cx: &Context<T>,
) -> AnyElement {
    let ring = icon_ring_color(is_dark_theme(cx.theme()));
    let choice = provider_choice(&source.provider);
    let badge_size = (size * 0.41).clamp(13., 18.);
    let icon_size = (badge_size * 0.62).round();

    let avatar_core = if let Some((_, path)) = source.avatar_cache_request() {
        let crisp_path = crate::modules::icon_thumbnails::resolve_crisp_icon_path(&path, size);
        let fallback_name = source
            .display_name
            .clone()
            .unwrap_or_else(|| source.handle.clone());
        div()
            .w(px(size))
            .h(px(size))
            .rounded_full()
            .border_1()
            .border_color(ring)
            .overflow_hidden()
            .child(
                img(crisp_path)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded_full()
                    .with_fallback(move || {
                        source_initials_circle(&fallback_name, size).into_any_element()
                    }),
            )
            .into_any_element()
    } else {
        let name = source.display_name.as_deref().unwrap_or(&source.handle);
        div()
            .w(px(size))
            .h(px(size))
            .rounded_full()
            .border_1()
            .border_color(ring)
            .overflow_hidden()
            .child(source_initials_circle(name, size))
            .into_any_element()
    };

    div()
        .relative()
        .flex_shrink_0()
        .w(px(size))
        .h(px(size))
        .child(avatar_core)
        .child(
            div()
                .absolute()
                .bottom(px(-2.))
                .right(px(-2.))
                .w(px(badge_size))
                .h(px(badge_size))
                .rounded_full()
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().border)
                .flex()
                .items_center()
                .justify_center()
                .child(provider_icon(choice).w(px(icon_size)).h(px(icon_size))),
        )
        .into_any_element()
}
