//! Storage & Security preferences tab showing local paths and keychain status.

use super::rows::{divider_color, setting_info_row, settings_card};
use crate::components::badge::{PillVariant, status_pill};
use crate::settings::Settings;
use crate::styles::theme::is_dark_theme;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

fn path_value<T: 'static>(id: &'static str, path: &str, cx: &Context<T>) -> impl IntoElement {
    let display = path.to_string();
    let tip: SharedString = path.to_string().into();
    div()
        .id(id)
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .text_size(px(11.5))
        .text_color(cx.theme().muted_foreground)
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .child(display)
}

/// Renders the Storage & Security preferences card matching `docs/redesign-app.html`.
pub(super) fn render_security_tab<T: 'static>(
    settings: &Settings,
    cx: &Context<T>,
) -> impl IntoElement {
    let divider = divider_color(is_dark_theme(cx.theme()));
    let keychain_label = if cfg!(target_os = "macos") {
        "macOS Keychain"
    } else if cfg!(target_os = "windows") {
        "Credential Manager"
    } else {
        "Secret Service"
    };

    settings_card(cx)
        .child(setting_info_row(
            "Applications Folder",
            Some("Where downloaded apps are installed."),
            Some(divider),
            path_value("sec-apps-dir", &settings.applications_dir, cx),
            cx,
        ))
        .child(setting_info_row(
            "Managed Library",
            Some("Local catalog, icon cache, and settings."),
            Some(divider),
            path_value("sec-lib-dir", &settings.library_dir, cx),
            cx,
        ))
        .child(setting_info_row(
            "Credentials",
            Some("Tokens are stored outside project files."),
            Some(divider),
            status_pill(keychain_label, PillVariant::Success, true, cx.theme()),
            cx,
        ))
        .child(setting_info_row(
            "Offline Backup",
            Some("Project metadata remains local-first."),
            None,
            path_value("sec-backup-path", ".release-desk/data.json", cx),
            cx,
        ))
}
