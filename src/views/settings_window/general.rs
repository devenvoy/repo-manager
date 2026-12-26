//! General preferences tab: startup view and default on-disk layout.

use super::rows::{divider_color, setting_row, settings_card};
use crate::ReleaseDesk;
use crate::components::{segment_item, segmented_track};
use crate::settings::{HubViewMode, Settings, StartView};
use crate::styles::theme::is_dark_theme;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{Context, Entity, IntoElement, ParentElement as _};

/// Renders the General preferences card backed directly by `ReleaseDesk`'s saved settings.
pub(super) fn render_general_tab<T: 'static>(
    settings: &Settings,
    app_handle: &Entity<ReleaseDesk>,
    cx: &Context<T>,
) -> impl IntoElement {
    let divider = divider_color(is_dark_theme(cx.theme()));
    let app_hub = app_handle.clone();
    let app_store = app_handle.clone();
    let app_flat = app_handle.clone();
    let app_grouped = app_handle.clone();

    settings_card(cx)
        .child(setting_row(
            "Startup View",
            "Initial workspace shown when Release Desk opens.",
            Some(divider),
            segmented_track(cx)
                .child(segment_item(
                    "win-start-hub",
                    "Projects",
                    settings.start_view == StartView::ProjectHub,
                    cx,
                    move |_, _, cx| {
                        app_hub.update(cx, |app, cx| {
                            app.settings.start_view = StartView::ProjectHub;
                            let _ = crate::settings::save(&app.settings);
                            cx.notify();
                        });
                    },
                ))
                .child(segment_item(
                    "win-start-store",
                    "App Store",
                    settings.start_view == StartView::AppStore,
                    cx,
                    move |_, _, cx| {
                        app_store.update(cx, |app, cx| {
                            app.settings.start_view = StartView::AppStore;
                            let _ = crate::settings::save(&app.settings);
                            cx.notify();
                        });
                    },
                )),
            cx,
        ))
        .child(setting_row(
            "Default Disk Layout",
            "Folder structure used when creating new projects.",
            None,
            segmented_track(cx)
                .child(segment_item(
                    "win-layout-flat",
                    "Flat",
                    settings.hub_view_mode == HubViewMode::Flat,
                    cx,
                    move |_, _, cx| {
                        app_flat.update(cx, |app, cx| {
                            app.settings.hub_view_mode = HubViewMode::Flat;
                            let _ = crate::settings::save(&app.settings);
                            cx.notify();
                        });
                    },
                ))
                .child(segment_item(
                    "win-layout-grouped",
                    "Grouped",
                    settings.hub_view_mode == HubViewMode::Grouped,
                    cx,
                    move |_, _, cx| {
                        app_grouped.update(cx, |app, cx| {
                            app.settings.hub_view_mode = HubViewMode::Grouped;
                            let _ = crate::settings::save(&app.settings);
                            cx.notify();
                        });
                    },
                )),
            cx,
        ))
}
