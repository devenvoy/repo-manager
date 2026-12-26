//! Application preferences rendered in a bounded macOS System Settings grouped layout.
//!
//! Kept aligned with the modeless Settings utility window (`views/settings_window`)
//! by reusing the same card, row, swatch, and live contrast preview primitives.

use crate::components::badge::{PillVariant, status_pill};
use crate::components::icons::shield_icon;
use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::settings::{Appearance, HubViewMode, Settings, StartView};
use crate::styles::AccentPreset;
use crate::styles::theme::{is_dark_theme, metrics};
use crate::views::settings_window::appearance::render_accent_swatches;
use crate::views::settings_window::preview::render_accent_preview_strip;
use crate::views::settings_window::rows::{
    divider_color, setting_info_row, setting_row, settings_card, settings_card_header,
};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, Window, div, px};

#[allow(clippy::too_many_arguments)]
pub fn render_settings<
    T: 'static,
    FTheme: Fn(&mut T, Appearance, &Window, &mut Context<T>) + Copy + 'static,
    FAccent: Fn(&mut T, AccentPreset, &Window, &mut Context<T>) + Copy + 'static,
    FStartView: Fn(&mut T, StartView, &mut Context<T>) + Copy + 'static,
    FLayout: Fn(&mut T, HubViewMode, &mut Context<T>) + Copy + 'static,
    FSave: Fn(&mut T, &mut Context<T>) + Copy + 'static,
>(
    settings: &Settings,
    cx: &Context<T>,
    on_theme: FTheme,
    on_accent: FAccent,
    on_start_view: FStartView,
    on_layout: FLayout,
    on_save: FSave,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider = divider_color(is_dark);
    let custom_hex = match settings.accent {
        AccentPreset::Custom(hex) => Some(hex),
        _ => None,
    };

    let appearance_group = settings_card(cx)
        .child(settings_card_header("Appearance", cx))
        .child(setting_row(
            "Theme",
            "Carbon Dark, Soft Stone Light, or follow macOS.",
            Some(divider),
            segmented_track(cx)
                .child(segment_item(
                    "set-theme-dark",
                    "Carbon",
                    settings.appearance == Appearance::Dark,
                    cx,
                    cx.listener(move |this, _, window, cx| {
                        on_theme(this, Appearance::Dark, window, cx)
                    }),
                ))
                .child(segment_item(
                    "set-theme-light",
                    "Stone",
                    settings.appearance == Appearance::Light,
                    cx,
                    cx.listener(move |this, _, window, cx| {
                        on_theme(this, Appearance::Light, window, cx)
                    }),
                ))
                .child(segment_item(
                    "set-theme-system",
                    "System",
                    settings.appearance == Appearance::System,
                    cx,
                    cx.listener(move |this, _, window, cx| {
                        on_theme(this, Appearance::System, window, cx)
                    }),
                )),
            cx,
        ))
        .child(setting_row(
            "Accent",
            "Pick a swatch or open Settings… (⌘,) for custom hex & tone picker.",
            Some(divider),
            render_accent_swatches(
                "set-swatch",
                settings.accent,
                custom_hex,
                false,
                cx,
                move |this, preset, window, cx| on_accent(this, preset, window, cx),
            ),
            cx,
        ))
        .child(render_accent_preview_strip(settings.accent, cx));

    let defaults_group = settings_card(cx)
        .child(settings_card_header("Defaults", cx))
        .child(setting_row(
            "Startup View",
            "Choose which view opens when launching Release Desk.",
            Some(divider),
            segmented_track(cx)
                .child(segment_item(
                    "start-projects",
                    "Projects",
                    settings.start_view == StartView::ProjectHub,
                    cx,
                    cx.listener(move |this, _, _, cx| {
                        on_start_view(this, StartView::ProjectHub, cx)
                    }),
                ))
                .child(segment_item(
                    "start-store",
                    "App Store",
                    settings.start_view == StartView::AppStore,
                    cx,
                    cx.listener(move |this, _, _, cx| on_start_view(this, StartView::AppStore, cx)),
                )),
            cx,
        ))
        .child(setting_row(
            "Default Disk Layout",
            "Structure used for newly created projects on disk.",
            None,
            segmented_track(cx)
                .child(segment_item(
                    "layout-flat",
                    "Flat",
                    settings.hub_view_mode == HubViewMode::Flat,
                    cx,
                    cx.listener(move |this, _, _, cx| on_layout(this, HubViewMode::Flat, cx)),
                ))
                .child(segment_item(
                    "layout-grouped",
                    "Grouped",
                    settings.hub_view_mode == HubViewMode::Grouped,
                    cx,
                    cx.listener(move |this, _, _, cx| on_layout(this, HubViewMode::Grouped, cx)),
                )),
            cx,
        ));

    let keychain_label = if cfg!(target_os = "macos") {
        "macOS Keychain"
    } else if cfg!(target_os = "windows") {
        "Credential Manager"
    } else {
        "Secret Service"
    };

    let security_group = settings_card(cx)
        .child(
            div()
                .px_3p5()
                .py_2()
                .border_b_1()
                .border_color(divider)
                .bg(theme.muted.opacity(0.55))
                .flex()
                .items_center()
                .gap_1p5()
                .child(shield_icon().w(px(13.)).h(px(13.)))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_semibold()
                        .text_color(theme.muted_foreground)
                        .child("Storage & Security"),
                ),
        )
        .child(setting_info_row(
            "Applications Folder",
            None,
            Some(divider),
            muted_path(&settings.applications_dir, cx),
            cx,
        ))
        .child(setting_info_row(
            "Managed Library",
            None,
            Some(divider),
            muted_path(&settings.library_dir, cx),
            cx,
        ))
        .child(setting_info_row(
            "Credentials",
            None,
            Some(divider),
            status_pill(keychain_label, PillVariant::Success, true, theme),
            cx,
        ))
        .child(setting_info_row(
            "Offline Backup",
            None,
            None,
            muted_path(".release-desk/data.json", cx),
            cx,
        ));

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .size_full()
        .px_6()
        .py_5()
        .pb_10()
        .overflow_y_scrollbar()
        .child(
            div()
                .w_full()
                .max_w(px(metrics::MAX_SETTINGS_W))
                .flex()
                .flex_col()
                .gap_4()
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
                                        .text_size(px(18.))
                                        .font_semibold()
                                        .child("App Settings"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(theme.muted_foreground)
                                        .child(
                                            "Changes save automatically. Use Settings… (⌘,) for custom colors.",
                                        ),
                                ),
                        )
                        .child(
                            Button::new("save-settings-btn")
                                .label("Save")
                                .primary()
                                .on_click(cx.listener(move |this, _, _, cx| on_save(this, cx))),
                        ),
                )
                .child(appearance_group)
                .child(defaults_group)
                .child(security_group),
        )
}

fn muted_path<T: 'static>(value: &str, cx: &Context<T>) -> impl IntoElement {
    div()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .text_size(px(11.5))
        .font_medium()
        .text_color(cx.theme().muted_foreground)
        .child(value.to_string())
}
