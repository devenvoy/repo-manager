//! Separate modeless native Settings utility window (`540×580`, macOS icon toolbar tabs).

mod appearance;

use crate::ReleaseDesk;
use crate::components::icons::{palette_icon, settings_icon, shield_icon};
use crate::components::{segment_item, segmented_track};
use crate::settings::{HubViewMode, StartView};
use crate::styles::theme::{AccentPreset, format_hex_color, is_dark_theme, parse_hex_color};
use appearance::render_appearance_tab;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, WindowBounds,
    WindowOptions, black, div, px, size, white,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    #[default]
    Appearance,
    Security,
}

/// Independent modeless `Settings` utility window sharing state with `ReleaseDesk`.
pub struct SettingsWindowView {
    app: Entity<ReleaseDesk>,
    tab: SettingsTab,
    custom_hex_input: Entity<InputState>,
    focus_handle: gpui_kit::FocusHandle,
}

impl SettingsWindowView {
    pub fn new(app: Entity<ReleaseDesk>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial_accent = app.read(cx).settings.accent;
        let initial_hex = match initial_accent {
            AccentPreset::Custom(h) => format_hex_color(h),
            other => format_hex_color(other.swatch_hex(true)),
        };
        let custom_hex_input = cx.new(|cx| InputState::new(window, cx).placeholder("#D97745"));
        custom_hex_input.update(cx, |input, cx| {
            input.set_value(initial_hex, window, cx);
        });
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        Self {
            app,
            tab: SettingsTab::Appearance,
            custom_hex_input,
            focus_handle,
        }
    }

    fn close_window(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| {
            app.settings_window_handle = None;
            cx.notify();
        });
        window.remove_window();
    }

    pub fn open(app: Entity<ReleaseDesk>, cx: &mut gpui_kit::App) {
        let bounds = Bounds::centered(None, size(px(540.), px(590.)), cx);
        let _ = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                is_resizable: true,
                ..Default::default()
            },
            cx,
            move |window, cx| cx.new(|cx| Self::new(app.clone(), window, cx)),
        );
    }

    fn tab_button(
        &self,
        id: &'static str,
        label: &'static str,
        tab: SettingsTab,
        icon: gpui_kit::AnyElement,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let active = self.tab == tab;
        let is_dark = is_dark_theme(cx.theme());
        let active_bg = if is_dark {
            white().opacity(0.10)
        } else {
            black().opacity(0.08)
        };
        let hover_bg = if is_dark {
            white().opacity(0.05)
        } else {
            black().opacity(0.04)
        };

        div()
            .id(id)
            .cursor_pointer()
            .min_w(px(82.))
            .px_3()
            .py_1p5()
            .rounded(px(7.))
            .bg(if active {
                active_bg
            } else {
                gpui_kit::transparent_black()
            })
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .text_size(px(11.))
            .font_medium()
            .text_color(if active {
                cx.theme().foreground
            } else {
                cx.theme().muted_foreground
            })
            .hover(move |s| {
                s.bg(if active { active_bg } else { hover_bg })
                    .text_color(cx.theme().foreground)
            })
            .active(|s| s.top(px(1.)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.tab = tab;
                cx.notify();
            }))
            .child(icon)
            .child(label)
    }
}

impl Render for SettingsWindowView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = is_dark_theme(cx.theme());
        let divider = if is_dark {
            white().opacity(0.08)
        } else {
            black().opacity(0.09)
        };
        let settings = self.app.read(cx).settings.clone();
        let app_handle = self.app.clone();

        let body = match self.tab {
            SettingsTab::General => {
                let app1 = app_handle.clone();
                let app2 = app_handle.clone();
                let app3 = app_handle.clone();
                let app4 = app_handle.clone();
                div()
                    .rounded(px(9.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .overflow_hidden()
                    .child(row_item(
                        "Startup View",
                        "Initial workspace shown at launch.",
                        divider,
                        segmented_track(cx)
                            .child(segment_item(
                                "win-start-hub",
                                "Projects",
                                settings.start_view == StartView::ProjectHub,
                                cx,
                                move |_, _, cx| {
                                    app1.update(cx, |a, cx| {
                                        a.settings.start_view = StartView::ProjectHub;
                                        let _ = crate::settings::save(&a.settings);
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
                                    app2.update(cx, |a, cx| {
                                        a.settings.start_view = StartView::AppStore;
                                        let _ = crate::settings::save(&a.settings);
                                        cx.notify();
                                    });
                                },
                            )),
                        cx,
                    ))
                    .child(row_item_last(
                        "Default Disk Layout",
                        "Folder structure for newly created projects.",
                        segmented_track(cx)
                            .child(segment_item(
                                "win-layout-flat",
                                "Flat",
                                settings.hub_view_mode == HubViewMode::Flat,
                                cx,
                                move |_, _, cx| {
                                    app3.update(cx, |a, cx| {
                                        a.settings.hub_view_mode = HubViewMode::Flat;
                                        let _ = crate::settings::save(&a.settings);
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
                                    app4.update(cx, |a, cx| {
                                        a.settings.hub_view_mode = HubViewMode::Grouped;
                                        let _ = crate::settings::save(&a.settings);
                                        cx.notify();
                                    });
                                },
                            )),
                        cx,
                    ))
                    .into_any_element()
            }
            SettingsTab::Appearance => render_appearance_tab(
                settings.appearance,
                settings.accent,
                &self.custom_hex_input,
                cx,
                |this, appearance, window, cx| {
                    this.app.update(cx, |a, cx| {
                        a.set_appearance(appearance, window, cx);
                    });
                    cx.notify();
                },
                |this, accent, window, cx| {
                    let dark = is_dark_theme(cx.theme());
                    let hex_str = format_hex_color(accent.swatch_hex(dark));
                    this.custom_hex_input.update(cx, |input, cx| {
                        input.set_value(hex_str, window, cx);
                    });
                    this.app.update(cx, |a, cx| {
                        a.set_accent(accent, window, cx);
                    });
                    cx.notify();
                },
                |this, window, cx| {
                    let raw = this.custom_hex_input.read(cx).value().to_string();
                    if let Some(hex) = parse_hex_color(&raw) {
                        let normalized = format_hex_color(hex);
                        this.custom_hex_input.update(cx, |input, cx| {
                            input.set_value(normalized, window, cx);
                        });
                        this.app.update(cx, |a, cx| {
                            a.set_accent(AccentPreset::Custom(hex), window, cx);
                        });
                        cx.notify();
                    }
                },
            )
            .into_any_element(),
            SettingsTab::Security => div()
                .rounded(px(9.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .overflow_hidden()
                .child(row_item(
                    "Credentials",
                    "Stored securely in your OS keychain.",
                    divider,
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded_full()
                        .border_1()
                        .border_color(cx.theme().success.opacity(0.35))
                        .bg(cx.theme().success.opacity(0.10))
                        .text_size(px(11.))
                        .font_semibold()
                        .text_color(cx.theme().success)
                        .child("macOS Keychain"),
                    cx,
                ))
                .child(row_item_last(
                    "Offline Backup",
                    "Project metadata stays local-first.",
                    div()
                        .text_size(px(11.))
                        .text_color(cx.theme().muted_foreground)
                        .child(".release-desk/data.json"),
                    cx,
                ))
                .into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .track_focus(&self.focus_handle)
            .key_context("SettingsWindow")
            .on_action(
                cx.listener(|this, _: &crate::menu::CloseWindow, window, cx| {
                    this.close_window(window, cx);
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::menu::DismissDialog, window, cx| {
                    this.close_window(window, cx);
                }),
            )
            .child(
                div()
                    .flex()
                    .justify_center()
                    .gap_2()
                    .py_2p5()
                    .px_4()
                    .flex_shrink_0()
                    .bg(cx.theme().secondary)
                    .border_b_1()
                    .border_color(divider)
                    .child(self.tab_button(
                        "prefs-tab-general",
                        "General",
                        SettingsTab::General,
                        settings_icon().w(px(16.)).h(px(16.)).into_any_element(),
                        cx,
                    ))
                    .child(self.tab_button(
                        "prefs-tab-appearance",
                        "Appearance",
                        SettingsTab::Appearance,
                        palette_icon().w(px(16.)).h(px(16.)).into_any_element(),
                        cx,
                    ))
                    .child(self.tab_button(
                        "prefs-tab-security",
                        "Security",
                        SettingsTab::Security,
                        shield_icon().w(px(16.)).h(px(16.)).into_any_element(),
                        cx,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .p_4()
                    .child(body),
            )
    }
}

fn row_item<T: 'static>(
    title: &'static str,
    subtitle: &'static str,
    border: gpui_kit::Hsla,
    control: impl IntoElement,
    cx: &Context<T>,
) -> impl IntoElement {
    div()
        .px_3p5()
        .py_3()
        .border_b_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().text_size(px(12.5)).font_semibold().child(title))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(cx.theme().muted_foreground)
                        .child(subtitle),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}

fn row_item_last<T: 'static>(
    title: &'static str,
    subtitle: &'static str,
    control: impl IntoElement,
    cx: &Context<T>,
) -> impl IntoElement {
    div()
        .px_3p5()
        .py_3()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().text_size(px(12.5)).font_semibold().child(title))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(cx.theme().muted_foreground)
                        .child(subtitle),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}
