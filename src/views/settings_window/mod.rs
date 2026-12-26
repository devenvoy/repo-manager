//! Separate modeless native Settings utility window with macOS icon toolbar tabs.
//!
//! Each tab owns its own module (`general`, `appearance`, `security`) and the window
//! resizes smoothly to match the active tab with zero dead space or clipping.

pub(crate) mod appearance;
mod color_state;
mod general;
pub(crate) mod preview;
pub(crate) mod rows;
mod security;

use crate::ReleaseDesk;
use crate::components::icons::{palette_icon, settings_icon, shield_icon};
use crate::settings::Appearance;
use crate::styles::theme::{AccentPreset, format_hex_color, is_dark_theme};
use appearance::{AppearanceTabActions, AppearanceTabState, render_appearance_tab};
use color_state::{DEFAULT_CUSTOM_HEX, HexValidation, validate_hex_input};
use general::render_general_tab;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription,
    TitlebarOptions, Window, WindowBounds, WindowOptions, black, div, px, size, white,
};
use preview::{PreviewCallbacks, PreviewState};
use rows::divider_color;
use security::render_security_tab;

const SETTINGS_WINDOW_WIDTH: f32 = 540.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    #[default]
    Appearance,
    Security,
}

impl SettingsTab {
    fn window_title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Security => "Storage & Security",
        }
    }

    fn content_height(self) -> f32 {
        match self {
            Self::General => 232.,
            Self::Appearance => 596.,
            Self::Security => 348.,
        }
    }
}

/// Independent modeless `Settings` utility window kept live-synced with `ReleaseDesk`.
pub struct SettingsWindowView {
    app: Entity<ReleaseDesk>,
    tab: SettingsTab,
    custom_hex_input: Entity<InputState>,
    last_custom_hex: u32,
    hex_validation: HexValidation,
    show_hex_error: bool,
    syncing_hex_input: bool,
    last_synced_accent: AccentPreset,
    last_synced_dark: bool,
    preview_state: PreviewState,
    focus_handle: gpui_kit::FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl SettingsWindowView {
    pub fn new(app: Entity<ReleaseDesk>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial_accent = app.read(cx).settings.accent;
        let is_dark = is_dark_theme(cx.theme());
        let initial_hex = initial_accent.swatch_hex(is_dark);
        let last_custom_hex = match initial_accent {
            AccentPreset::Custom(h) => h,
            _ => DEFAULT_CUSTOM_HEX,
        };

        let custom_hex_input = cx.new(|cx| InputState::new(window, cx).placeholder("#D97745"));
        custom_hex_input.update(cx, |input, cx| {
            input.set_value(format_hex_color(initial_hex), window, cx);
        });

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let app_observer = cx.observe_in(&app, window, |this, app, window, cx| {
            let accent = app.read(cx).settings.accent;
            let dark = is_dark_theme(cx.theme());
            if this.last_synced_accent != accent || this.last_synced_dark != dark {
                this.last_synced_accent = accent;
                this.last_synced_dark = dark;
                if let AccentPreset::Custom(h) = accent {
                    this.last_custom_hex = h;
                }
                let formatted = format_hex_color(accent.swatch_hex(dark));
                this.set_hex_input_text(formatted, window, cx);
            }
            cx.notify();
        });

        let input_sub = cx.subscribe_in(
            &custom_hex_input,
            window,
            |this, input, event, window, cx| {
                if this.syncing_hex_input {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        let raw = input.read(cx).value().to_string();
                        this.handle_hex_typing(&raw, window, cx);
                    }
                    InputEvent::PressEnter { .. } => {
                        this.apply_custom_hex(window, cx);
                    }
                    InputEvent::Focus | InputEvent::Blur => {}
                }
            },
        );

        Self {
            app,
            tab: SettingsTab::Appearance,
            custom_hex_input,
            last_custom_hex,
            hex_validation: HexValidation::ValidFull(initial_hex),
            show_hex_error: false,
            syncing_hex_input: false,
            last_synced_accent: initial_accent,
            last_synced_dark: is_dark,
            preview_state: PreviewState::default(),
            focus_handle,
            _subscriptions: vec![app_observer, input_sub],
        }
    }

    pub fn open(app: Entity<ReleaseDesk>, cx: &mut gpui_kit::App) {
        let initial_tab = SettingsTab::Appearance;
        let bounds = Bounds::centered(
            None,
            size(px(SETTINGS_WINDOW_WIDTH), px(initial_tab.content_height())),
            cx,
        );
        let _ = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(initial_tab.window_title().into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(SETTINGS_WINDOW_WIDTH), px(220.))),
                is_resizable: false,
                is_minimizable: false,
                ..Default::default()
            },
            cx,
            move |window, cx| cx.new(|cx| Self::new(app.clone(), window, cx)),
        );
    }

    fn set_hex_input_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.syncing_hex_input = true;
        self.custom_hex_input.update(cx, |input, cx| {
            input.set_value(text.clone(), window, cx);
        });
        self.syncing_hex_input = false;
        self.hex_validation = validate_hex_input(&text);
        self.show_hex_error = false;
    }

    fn handle_hex_typing(&mut self, raw: &str, window: &mut Window, cx: &mut Context<Self>) {
        let validation = validate_hex_input(raw);
        self.hex_validation = validation;
        self.show_hex_error = false;

        if let HexValidation::ValidFull(hex) = validation {
            self.last_custom_hex = hex;
            self.last_synced_accent = AccentPreset::Custom(hex);
            self.app.update(cx, |app, cx| {
                app.set_accent(AccentPreset::Custom(hex), window, cx);
            });
        } else if let HexValidation::ValidShort(hex) = validation {
            self.last_custom_hex = hex;
        }
        cx.notify();
    }

    fn apply_theme(&mut self, appearance: Appearance, window: &mut Window, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| {
            app.set_appearance(appearance, window, cx);
        });
        let dark = is_dark_theme(cx.theme());
        let accent = self.app.read(cx).settings.accent;
        self.last_synced_dark = dark;
        self.last_synced_accent = accent;
        self.set_hex_input_text(format_hex_color(accent.swatch_hex(dark)), window, cx);
        cx.notify();
    }

    fn apply_accent(&mut self, accent: AccentPreset, window: &mut Window, cx: &mut Context<Self>) {
        let dark = is_dark_theme(cx.theme());
        if let AccentPreset::Custom(hex) = accent {
            self.last_custom_hex = hex;
        }
        self.last_synced_accent = accent;
        self.last_synced_dark = dark;
        self.set_hex_input_text(format_hex_color(accent.swatch_hex(dark)), window, cx);
        self.app.update(cx, |app, cx| {
            app.set_accent(accent, window, cx);
        });
        cx.notify();
    }

    fn apply_custom_hex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.custom_hex_input.read(cx).value().to_string();
        let validation = validate_hex_input(&raw);
        self.hex_validation = validation;

        if let Some(hex) = validation.parsed_hex() {
            let normalized = format_hex_color(hex);
            self.last_custom_hex = hex;
            self.last_synced_accent = AccentPreset::Custom(hex);
            self.set_hex_input_text(normalized, window, cx);
            self.app.update(cx, |app, cx| {
                app.set_accent(AccentPreset::Custom(hex), window, cx);
            });
        } else {
            self.show_hex_error = true;
        }
        cx.notify();
    }

    fn select_tab(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        window.set_window_title(tab.window_title());
        window.resize(size(px(SETTINGS_WINDOW_WIDTH), px(tab.content_height())));
        cx.notify();
    }

    fn close_window(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| {
            app.settings_window_handle = None;
            cx.notify();
        });
        window.remove_window();
    }

    fn custom_preview_hex(&self) -> u32 {
        self.hex_validation
            .parsed_hex()
            .unwrap_or(self.last_custom_hex)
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
        let active_border = if is_dark {
            white().opacity(0.09)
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
            .min_w(px(86.))
            .px_3()
            .py_1p5()
            .rounded(px(7.))
            .border_1()
            .border_color(if active {
                active_border
            } else {
                gpui_kit::transparent_black()
            })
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
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_tab(tab, window, cx);
            }))
            .child(icon)
            .child(label)
    }
}

impl Render for SettingsWindowView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let divider = divider_color(is_dark_theme(cx.theme()));
        let settings = self.app.read(cx).settings.clone();
        let preview_hex = self.custom_preview_hex();

        let body = match self.tab {
            SettingsTab::General => render_general_tab(&settings, &self.app, cx).into_any_element(),
            SettingsTab::Appearance => render_appearance_tab(
                AppearanceTabState {
                    appearance: settings.appearance,
                    accent: settings.accent,
                    custom_hex_input: &self.custom_hex_input,
                    preview_hex,
                    hex_validation: self.hex_validation,
                    show_hex_error: self.show_hex_error,
                    preview_state: self.preview_state,
                },
                AppearanceTabActions {
                    on_theme: Self::apply_theme,
                    on_accent: Self::apply_accent,
                    on_apply_custom_hex: Self::apply_custom_hex,
                    preview_callbacks: PreviewCallbacks {
                        on_toggle_check: |this: &mut Self, cx| {
                            this.preview_state.checked = !this.preview_state.checked;
                            cx.notify();
                        },
                        on_toggle_switch: |this: &mut Self, cx| {
                            this.preview_state.switch_on = !this.preview_state.switch_on;
                            cx.notify();
                        },
                        on_select_segment: |this: &mut Self, idx, cx| {
                            this.preview_state.segment = idx;
                            cx.notify();
                        },
                    },
                },
                cx,
            )
            .into_any_element(),
            SettingsTab::Security => render_security_tab(&settings, cx).into_any_element(),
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
                    .py_2()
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
