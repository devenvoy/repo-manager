//! Application preferences rendered in a bounded macOS System Settings grouped layout.

use crate::components::icons::shield_icon;
use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::settings::{Appearance, HubViewMode, Settings, StartView};
use crate::styles::{AccentPreset, metrics};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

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

    let appearance_group = div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .overflow_hidden()
        .child(group_head("Appearance", cx))
        .child(setting_row(
            "Theme",
            "Carbon Dark, Soft Stone Light, or follow macOS.",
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
            "Choose a swatch color or open Settings… (⌘,) for custom hex & preview.",
            {
                let dark = crate::styles::theme::is_dark_theme(theme);
                let mut row = div().flex().items_center().gap_1p5();
                for preset in AccentPreset::BUILTINS {
                    let hex = preset.swatch_hex(dark);
                    let sel = settings.accent == preset;
                    row = row.child(
                        div()
                            .id(format!("set-swatch-{}", preset.label()))
                            .cursor_pointer()
                            .w(px(22.))
                            .h(px(22.))
                            .rounded_full()
                            .p(px(2.))
                            .border_2()
                            .border_color(if sel {
                                theme.foreground
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                on_accent(this, preset, window, cx)
                            }))
                            .child(div().size_full().rounded_full().bg(crate::colors::rgb(hex))),
                    );
                }
                row
            },
            cx,
        ));

    let defaults_group = div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .overflow_hidden()
        .child(group_head("Defaults", cx))
        .child(setting_row(
            "Startup View",
            "Choose which view opens when launching Release Desk.",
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

    let security_group = div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .overflow_hidden()
        .child(
            div()
                .px_3p5()
                .py_2()
                .border_b_1()
                .border_color(theme.border.opacity(0.7))
                .bg(theme.muted.opacity(0.5))
                .flex()
                .items_center()
                .gap_1p5()
                .child(shield_icon().w(px(13.)).h(px(13.)))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_semibold()
                        .text_color(theme.muted_foreground)
                        .child("Security & Local Paths"),
                ),
        )
        .child(setting_info(
            "Applications Directory",
            &settings.applications_dir,
            cx,
        ))
        .child(setting_info("Managed Library", &settings.library_dir, cx))
        .child(setting_info(
            "Credential Store",
            "macOS Keychain (per project)",
            cx,
        ))
        .child(setting_info(
            "Offline Backup",
            ".release-desk/data.json",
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
                                            "Appearance, defaults, and local security preferences.",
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

fn group_head<T: 'static>(title: &str, cx: &Context<T>) -> impl IntoElement {
    div()
        .px_3p5()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.7))
        .bg(cx.theme().muted.opacity(0.5))
        .text_size(px(11.5))
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(title.to_string())
}

fn setting_row<T: 'static>(
    label: &str,
    desc: &str,
    control: impl IntoElement,
    cx: &Context<T>,
) -> impl IntoElement {
    div()
        .px_3p5()
        .py_3()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.65))
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_medium()
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(cx.theme().muted_foreground)
                        .child(desc.to_string()),
                ),
        )
        .child(control)
}

fn setting_info<T: 'static>(label: &str, value: &str, cx: &Context<T>) -> impl IntoElement {
    div()
        .px_3p5()
        .py_2p5()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.65))
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .flex_shrink_0()
                .child(label.to_string()),
        )
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_size(px(11.5))
                .font_medium()
                .text_color(cx.theme().foreground)
                .child(value.to_string()),
        )
}
