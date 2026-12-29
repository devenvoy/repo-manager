//! Two-step project setup modal sheet matching `docs/redesign-app.html`.
//!
//! Uses explicit viewport-bounded `max_h` scrolling (never `flex_1().min_h_0()`
//! inside an indefinite-height parent) so Taffy/GPUI never collapses the body
//! to 0px and small windows keep both header and footer visible.

mod provider;
mod validation;

use validation::{
    FOOTER_HEIGHT, HEADER_HEIGHT, StepOneValidation, compute_body_max_height,
    sanitize_tree_folder_name, validate_endpoint, validate_step_one,
};

use crate::components::icons::{alert_circle_icon, check_icon, close_icon};
use crate::components::motion_button::Button;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use crate::workspace::{AuthModeChoice, BrowserAuth, ProviderChoice, SavedAccountInfo};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, black, div, px,
    white,
};
use release_desk_core::project::DiskLayout;

const SHEET_WIDTH: f32 = 540.;

pub struct ProjectSetupProps<'a> {
    pub editing: bool,
    pub step: usize,
    pub provider: ProviderChoice,
    pub browser_auth_available: bool,
    pub supported_providers: Vec<ProviderChoice>,
    pub disk_layout: DiskLayout,
    pub name: &'a Entity<InputState>,
    pub directory: &'a Entity<InputState>,
    pub custom_host: &'a Entity<InputState>,
    pub token: &'a Entity<InputState>,
    pub system_credential: Option<(String, String)>,
    pub saved_accounts: Vec<SavedAccountInfo>,
    pub selected_saved_account: Option<String>,
    pub auth_mode: AuthModeChoice,
    pub auth_status_message: Option<String>,
    pub has_existing_credential: bool,
    pub device_user_code: Option<String>,
}

#[derive(Clone, Copy)]
pub struct ProjectSetupActions<T> {
    pub on_provider: fn(&mut T, ProviderChoice, &mut Window, &mut Context<T>),
    pub on_layout: fn(&mut T, DiskLayout, &mut Context<T>),
    pub on_next: fn(&mut T, &mut Context<T>),
    pub on_back: fn(&mut T, &mut Context<T>),
    pub on_browse: fn(&mut T, &mut Window, &mut Context<T>),
    pub on_connect_system_credential: fn(&mut T, &mut Window, &mut Context<T>),
    pub on_find_system_credential: fn(&mut T, &mut Context<T>),
    pub on_disconnect_credential: fn(&mut T, &mut Window, &mut Context<T>),
    pub on_select_account: fn(&mut T, String, &mut Window, &mut Context<T>),
    pub on_select_auth_tab: fn(&mut T, AuthModeChoice, &mut Context<T>),
    pub on_auth_browser: fn(&mut T, &mut Window, &mut Context<T>),
    pub on_cancel_browser_auth: fn(&mut T, &mut Context<T>),
    pub on_copy_code: fn(&mut T, String, &mut Context<T>),
    pub on_auth_webview: fn(&mut T, &mut Window, &mut Context<T>),
    pub on_save_token: fn(&mut T, &mut Window, &mut Context<T>),
    pub on_open_token_url: fn(&mut T, &mut Window, &mut Context<T>),
}

/// Pure local UI state kept across frames while the wizard sheet stays open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SetupUiState {
    pub attempted_step0: bool,
    pub attempted_step1: bool,
    pub alt_auth_expanded: bool,
    pub last_provider: Option<ProviderChoice>,
}

impl SetupUiState {
    fn reset(&mut self) {
        *self = Self::default();
    }
}

pub(super) fn chrome_divider_color(is_dark: bool) -> gpui_kit::Hsla {
    if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.09)
    }
}

pub(super) fn inset_well_color(is_dark: bool) -> gpui_kit::Hsla {
    if is_dark {
        black().opacity(0.28)
    } else {
        black().opacity(0.045)
    }
}

pub(super) fn field_error_row(message: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .text_size(px(11.))
        .text_color(cx.theme().danger)
        .child(
            alert_circle_icon()
                .w(px(12.))
                .h(px(12.))
                .text_color(cx.theme().danger),
        )
        .child(message.into())
}

pub(super) fn input_with_validation(
    input: &Entity<InputState>,
    has_error: bool,
    mono: bool,
    cx: &App,
) -> impl IntoElement {
    let mut wrapper = div().w_full().rounded(px(metrics::RADIUS_CONTROL));
    if mono {
        wrapper = wrapper.font_family(cx.theme().mono_font_family.clone());
    }
    if has_error {
        wrapper = wrapper
            .border_1()
            .border_color(cx.theme().danger.opacity(0.75))
            .bg(cx.theme().danger.opacity(0.04));
    }
    wrapper.child(Input::new(input))
}

struct LayoutCardProps {
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    lines: [String; 3],
    selected: bool,
}

fn layout_tree_card<T: 'static>(
    props: LayoutCardProps,
    app: Entity<T>,
    on_click: impl Fn(&mut T, &mut Context<T>) + 'static,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let border_color = if props.selected {
        theme.primary
    } else {
        theme.border
    };
    let bg_color = if props.selected {
        theme.primary.opacity(if is_dark { 0.10 } else { 0.07 })
    } else if is_dark {
        white().opacity(0.025)
    } else {
        theme.background.opacity(0.55)
    };
    let hover_bg = if props.selected {
        bg_color
    } else if is_dark {
        white().opacity(0.05)
    } else {
        black().opacity(0.035)
    };
    let hover_border = if props.selected {
        theme.primary
    } else if is_dark {
        white().opacity(0.18)
    } else {
        black().opacity(0.18)
    };
    let indicator = if props.selected {
        div()
            .w(px(15.))
            .h(px(15.))
            .rounded_full()
            .bg(theme.primary)
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .child(
                check_icon()
                    .w(px(10.))
                    .h(px(10.))
                    .text_color(theme.primary_foreground),
            )
            .into_any_element()
    } else {
        div()
            .w(px(15.))
            .h(px(15.))
            .rounded_full()
            .border_1()
            .border_color(theme.border)
            .flex_shrink_0()
            .into_any_element()
    };

    div()
        .id(props.id)
        .cursor_pointer()
        .flex_1()
        .min_w_0()
        .p(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(border_color)
        .bg(bg_color)
        .flex()
        .flex_col()
        .gap_2()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .active(|s| s.top(px(1.)))
        .on_click(move |_, _, cx| {
            app.update(cx, |this, cx| on_click(this, cx));
        })
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_semibold()
                                .text_color(theme.foreground)
                                .child(props.title),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme.muted_foreground)
                                .child(props.subtitle),
                        ),
                )
                .child(indicator),
        )
        .child(
            div()
                .px(px(10.))
                .py(px(8.))
                .rounded(px(6.))
                .bg(inset_well_color(is_dark))
                .border_1()
                .border_color(chrome_divider_color(is_dark))
                .font_family(theme.mono_font_family.clone())
                .flex()
                .flex_col()
                .gap(px(2.))
                .text_size(px(11.))
                .text_color(if props.selected {
                    theme.foreground.opacity(0.88)
                } else {
                    theme.muted_foreground
                })
                .child(div().truncate().child(props.lines[0].clone()))
                .child(div().truncate().child(props.lines[1].clone()))
                .child(div().truncate().child(props.lines[2].clone())),
        )
}

#[derive(IntoElement)]
struct ProjectSetupSheet<T: 'static> {
    app: Entity<T>,
    editing: bool,
    step: usize,
    provider: ProviderChoice,
    browser_auth_available: bool,
    supported_providers: Vec<ProviderChoice>,
    disk_layout: DiskLayout,
    name: Entity<InputState>,
    directory: Entity<InputState>,
    custom_host: Entity<InputState>,
    token: Entity<InputState>,
    system_credential: Option<(String, String)>,
    saved_accounts: Vec<SavedAccountInfo>,
    selected_saved_account: Option<String>,
    auth_mode: AuthModeChoice,
    auth_status_message: Option<String>,
    has_existing_credential: bool,
    device_user_code: Option<String>,
    actions: ProjectSetupActions<T>,
}

impl<T: 'static> ProjectSetupSheet<T> {
    fn render_step_indicator(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let active_color = theme.primary;
        let inactive_color = theme.border;
        let step_bar = |filled: bool| {
            div().w(px(16.)).h(px(3.)).rounded_full().bg(if filled {
                active_color
            } else {
                inactive_color
            })
        };

        div()
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .child(step_bar(true))
            .child(step_bar(self.step >= 1))
    }

    fn render_step_one(
        &self,
        validation: &StepOneValidation,
        show_errors: bool,
        name_preview: &str,
        cx: &App,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let on_layout = self.actions.on_layout;
        let on_browse = self.actions.on_browse;
        let app_for_browse = self.app.clone();
        let app_for_flat = self.app.clone();
        let app_for_grouped = self.app.clone();
        let name_err = if show_errors {
            validation.name_error.as_deref()
        } else {
            None
        };
        let dir_err = if show_errors {
            validation.directory_error
        } else {
            None
        };
        let root_line = format!("{name_preview}/");

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child("Project name"),
                    )
                    .child(input_with_validation(
                        &self.name,
                        name_err.is_some(),
                        false,
                        cx,
                    ))
                    .when_some(name_err, |el, message| {
                        el.child(field_error_row(message.to_string(), cx))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child("Folder on disk"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().min_w_0().child(input_with_validation(
                                &self.directory,
                                dir_err.is_some(),
                                true,
                                cx,
                            )))
                            .child(
                                Button::new("browse-directory")
                                    .label("Choose…")
                                    .outline()
                                    .compact()
                                    .on_click(move |_, window, cx| {
                                        app_for_browse
                                            .update(cx, |this, cx| on_browse(this, window, cx));
                                    }),
                            ),
                    )
                    .map(|el| {
                        if let Some(message) = dir_err {
                            el.child(field_error_row(message, cx))
                        } else {
                            el.child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.muted_foreground)
                                    .child(
                                        "Existing parent folder where repositories will be stored.",
                                    ),
                            )
                        }
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child("Disk layout"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2p5()
                            .child(layout_tree_card(
                                LayoutCardProps {
                                    id: "layout-flat",
                                    title: "Flat",
                                    subtitle: "Repos directly in folder",
                                    lines: [
                                        root_line.clone(),
                                        "├── figcraft/".to_string(),
                                        "└── wordcraft/".to_string(),
                                    ],
                                    selected: self.disk_layout == DiskLayout::Flat,
                                },
                                app_for_flat,
                                move |this, cx| on_layout(this, DiskLayout::Flat, cx),
                                cx,
                            ))
                            .child(layout_tree_card(
                                LayoutCardProps {
                                    id: "layout-grouped",
                                    title: "Grouped",
                                    subtitle: "Organized by owner or org",
                                    lines: [
                                        root_line,
                                        "└── storytold/".to_string(),
                                        "    └── figcraft/".to_string(),
                                    ],
                                    selected: self.disk_layout == DiskLayout::Grouped,
                                },
                                app_for_grouped,
                                move |this, cx| on_layout(this, DiskLayout::Grouped, cx),
                                cx,
                            )),
                    ),
            )
    }
}

impl<T: 'static> RenderOnce for ProjectSetupSheet<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ui_state =
            window.use_keyed_state("project-setup-ui-state", cx, |_, _| SetupUiState::default());

        // Reset step-2 local disclosure/errors whenever the user switches providers.
        let last_provider = ui_state.read(cx).last_provider;
        if last_provider != Some(self.provider) {
            let new_provider = self.provider;
            ui_state.update(cx, |state, _| {
                if state.last_provider.is_some() {
                    state.attempted_step1 = false;
                    state.alt_auth_expanded = false;
                }
                state.last_provider = Some(new_provider);
            });
        }

        let current_ui = ui_state.read(cx).clone();
        let name_raw = self.name.read(cx).value().to_string();
        let dir_raw = self.directory.read(cx).value().to_string();
        let endpoint_raw = self.custom_host.read(cx).value().to_string();

        let step_one_validation = validate_step_one(&name_raw, &dir_raw);
        let endpoint_error = validate_endpoint(self.provider, &endpoint_raw);
        let name_preview = sanitize_tree_folder_name(&name_raw);

        let is_dark = is_dark_theme(cx.theme());
        let divider = chrome_divider_color(is_dark);
        let body_max_h = compute_body_max_height(f32::from(window.viewport_size().height));

        let heading = if self.editing {
            "Edit Project"
        } else {
            "New Project"
        };
        let step_label = format!("Step {} of 2", self.step + 1);

        let on_back = self.actions.on_back;
        let on_next = self.actions.on_next;
        let current_step = self.step;
        let step_one_valid = step_one_validation.is_valid();
        let step_two_endpoint_invalid = self.step == 1 && endpoint_error.is_some();

        let app_for_close = self.app.clone();
        let ui_for_close = ui_state.clone();
        let app_for_back = self.app.clone();
        let ui_for_back = ui_state.clone();
        let app_for_next = self.app.clone();
        let ui_for_next = ui_state.clone();

        let body = match self.step {
            0 => self
                .render_step_one(
                    &step_one_validation,
                    current_ui.attempted_step0,
                    &name_preview,
                    cx,
                )
                .into_any_element(),
            _ => provider::render_provider_step(
                provider::ProviderStepView {
                    app: self.app.clone(),
                    provider: self.provider,
                    browser_auth_available: self.browser_auth_available,
                    supported_providers: self.supported_providers.clone(),
                    custom_host: self.custom_host.clone(),
                    token: self.token.clone(),
                    system_credential: self.system_credential.clone(),
                    saved_accounts: self.saved_accounts.clone(),
                    selected_saved_account: self.selected_saved_account.clone(),
                    auth_mode: self.auth_mode,
                    auth_status_message: self.auth_status_message.clone(),
                    has_existing_credential: self.has_existing_credential,
                    device_user_code: self.device_user_code.clone(),
                    endpoint_error: current_ui
                        .attempted_step1
                        .then_some(endpoint_error)
                        .flatten(),
                    alt_auth_expanded: current_ui.alt_auth_expanded,
                    ui_state: ui_state.clone(),
                },
                &self.actions,
                cx,
            )
            .into_any_element(),
        };

        let sheet = div()
            .occlude()
            .relative()
            .w(px(SHEET_WIDTH))
            .max_w_full()
            .rounded(px(metrics::RADIUS_MODAL))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .h(px(HEADER_HEIGHT))
                    .px_4()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(divider)
                    .bg(cx.theme().muted)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(self.render_step_indicator(cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_semibold()
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(heading),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(cx.theme().muted_foreground)
                                    .child("·"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(cx.theme().muted_foreground)
                                    .whitespace_nowrap()
                                    .child(step_label),
                            ),
                    )
                    .child(
                        Button::new("setup-close-x")
                            .icon(close_icon().w(px(13.)).h(px(13.)))
                            .ghost()
                            .compact()
                            .tooltip("Close")
                            .on_click(move |_, _, cx| {
                                ui_for_close.update(cx, |state, _| state.reset());
                                app_for_close.update(cx, |this, cx| {
                                    // `on_back` steps back on Step 2; invoke twice to close cleanly.
                                    if current_step >= 1 {
                                        on_back(this, cx);
                                    }
                                    on_back(this, cx);
                                });
                            }),
                    ),
            )
            .child(
                // Explicit viewport-clamped max_h (never flex_1().min_h_0() on an indefinite parent).
                div()
                    .w_full()
                    .max_h(px(body_max_h))
                    .overflow_y_scrollbar()
                    .child(div().w_full().p_4().child(body)),
            )
            .child(
                div()
                    .h(px(FOOTER_HEIGHT))
                    .px_4()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(divider)
                    .bg(cx.theme().muted)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        Button::new("setup-back")
                            .label(if current_step == 0 {
                                "Cancel"
                            } else {
                                "← Back"
                            })
                            .outline()
                            .compact()
                            .on_click(move |_, _, cx| {
                                ui_for_back.update(cx, |state, _| {
                                    if current_step == 0 {
                                        state.reset();
                                    } else {
                                        state.attempted_step1 = false;
                                    }
                                });
                                app_for_back.update(cx, on_back);
                            }),
                    )
                    .child(
                        Button::new("setup-next")
                            .label(if current_step == 1 {
                                if self.editing {
                                    "Save"
                                } else {
                                    "Create Project"
                                }
                            } else {
                                "Continue…"
                            })
                            .primary()
                            .compact()
                            .on_click(move |_, _, cx| {
                                if current_step == 0 && !step_one_valid {
                                    ui_for_next.update(cx, |state, cx| {
                                        state.attempted_step0 = true;
                                        cx.notify();
                                    });
                                    return;
                                }
                                if step_two_endpoint_invalid {
                                    ui_for_next.update(cx, |state, cx| {
                                        state.attempted_step1 = true;
                                        cx.notify();
                                    });
                                    return;
                                }
                                if current_step == 1 {
                                    ui_for_next.update(cx, |state, _| state.reset());
                                }
                                app_for_next.update(cx, on_next);
                            }),
                    ),
            );

        div()
            .occlude()
            .absolute()
            .inset_0()
            .bg(modal_scrim_color(is_dark))
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(animate_sheet_enter("project-setup-sheet", sheet))
    }
}

pub fn render_project_setup<T: 'static>(
    props: ProjectSetupProps<'_>,
    cx: &Context<T>,
    actions: ProjectSetupActions<T>,
) -> impl IntoElement {
    ProjectSetupSheet {
        app: cx.entity(),
        editing: props.editing,
        step: props.step,
        provider: props.provider,
        browser_auth_available: props.browser_auth_available,
        supported_providers: props.supported_providers,
        disk_layout: props.disk_layout,
        name: props.name.clone(),
        directory: props.directory.clone(),
        custom_host: props.custom_host.clone(),
        token: props.token.clone(),
        system_credential: props.system_credential,
        saved_accounts: props.saved_accounts,
        selected_saved_account: props.selected_saved_account,
        auth_mode: props.auth_mode,
        auth_status_message: props.auth_status_message,
        has_existing_credential: props.has_existing_credential,
        device_user_code: props.device_user_code,
        actions,
    }
}

#[cfg(test)]
mod tests;
