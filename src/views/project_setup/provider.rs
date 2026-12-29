//! Provider selection and connection controls for project setup.

mod auth;

use super::*;
use crate::components::icons::refresh_icon;
use crate::components::provider_icon::provider_icon;
use gpui_kit::component::tooltip::Tooltip;

pub(super) struct ProviderStepView<T: 'static> {
    pub app: Entity<T>,
    pub provider: ProviderChoice,
    pub browser_auth_available: bool,
    pub supported_providers: Vec<ProviderChoice>,
    pub custom_host: Entity<InputState>,
    pub token: Entity<InputState>,
    pub system_credential: Option<(String, String)>,
    pub saved_accounts: Vec<SavedAccountInfo>,
    pub selected_saved_account: Option<String>,
    pub auth_mode: AuthModeChoice,
    pub auth_status_message: Option<String>,
    pub has_existing_credential: bool,
    pub device_user_code: Option<String>,
    pub endpoint_error: Option<&'static str>,
    pub alt_auth_expanded: bool,
    pub ui_state: Entity<SetupUiState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AuthStatusTone {
    Error,
    Warning,
    Success,
    Info,
}

/// Classifies auth controller status strings so errors never masquerade as success.
pub(super) fn classify_auth_status(message: &str) -> AuthStatusTone {
    let lower = message.to_ascii_lowercase();
    if lower.contains("could not")
        || lower.contains("error")
        || lower.contains("denied")
        || lower.contains("not valid")
        || lower.contains("not available")
        || lower.contains("not configured")
    {
        AuthStatusTone::Error
    } else if lower.contains("expired")
        || lower.contains("no existing")
        || lower.contains("enter a valid")
        || lower.contains("enter a clean")
    {
        AuthStatusTone::Warning
    } else if lower.starts_with("connected")
        || lower.starts_with("successfully authorized")
        || lower.starts_with("using validated")
        || lower.starts_with("found an existing")
    {
        AuthStatusTone::Success
    } else {
        AuthStatusTone::Info
    }
}

/// Suppresses redundant success banners when the connected card already displays the account.
pub(super) fn should_show_status_banner(is_connected: bool, message: &str) -> bool {
    if !is_connected {
        return true;
    }
    let tone = classify_auth_status(message);
    !matches!(tone, AuthStatusTone::Success)
}

fn render_status_banner(message: &str, is_dark: bool, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let tone = classify_auth_status(message);
    let accent = match tone {
        AuthStatusTone::Error => theme.danger,
        AuthStatusTone::Warning => theme.warning,
        AuthStatusTone::Success => theme.success,
        AuthStatusTone::Info => theme.primary,
    };
    let icon = match tone {
        AuthStatusTone::Error | AuthStatusTone::Warning => alert_circle_icon()
            .w(px(13.))
            .h(px(13.))
            .text_color(accent)
            .into_any_element(),
        AuthStatusTone::Success => check_icon()
            .w(px(13.))
            .h(px(13.))
            .text_color(accent)
            .into_any_element(),
        AuthStatusTone::Info => refresh_icon()
            .w(px(13.))
            .h(px(13.))
            .text_color(accent)
            .into_any_element(),
    };

    div()
        .px_3()
        .py_2()
        .rounded(px(7.))
        .bg(accent.opacity(if is_dark { 0.11 } else { 0.085 }))
        .border_1()
        .border_color(accent.opacity(0.30))
        .flex()
        .items_start()
        .gap_2()
        .child(div().pt(px(1.)).flex_shrink_0().child(icon))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(11.5))
                .text_color(if tone == AuthStatusTone::Info {
                    theme.foreground
                } else {
                    accent
                })
                .child(message.to_string()),
        )
}

fn provider_chip<T: 'static>(
    provider: ProviderChoice,
    selected: bool,
    supported: bool,
    is_dark: bool,
    app: Entity<T>,
    on_provider: fn(&mut T, ProviderChoice, &mut Window, &mut Context<T>),
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let bg = if selected {
        theme.primary.opacity(if is_dark { 0.13 } else { 0.09 })
    } else if is_dark {
        black().opacity(0.22)
    } else {
        black().opacity(0.03)
    };
    let border = if selected {
        theme.primary.opacity(0.75)
    } else {
        theme.border
    };
    let hover_bg = if selected {
        bg
    } else if is_dark {
        white().opacity(0.06)
    } else {
        black().opacity(0.06)
    };
    let fg = if selected {
        theme.foreground
    } else {
        theme.muted_foreground
    };

    let mut chip = div()
        .id(format!("provider-{provider:?}"))
        .h(px(28.))
        .px_2p5()
        .rounded(px(metrics::RADIUS_CONTROL))
        .border_1()
        .border_color(border)
        .bg(bg)
        .flex()
        .items_center()
        .gap_1p5()
        .flex_shrink_0()
        .text_size(px(11.5))
        .text_color(fg)
        .whitespace_nowrap()
        .child(
            provider_icon(provider)
                .w(px(14.))
                .h(px(14.))
                .flex_shrink_0(),
        )
        .child(provider.label());

    if selected {
        chip = chip.font_semibold();
    } else {
        chip = chip.font_medium();
    }

    if !supported {
        let tip: SharedString = format!("{} is not available yet", provider.label()).into();
        chip.opacity(0.42)
            .cursor_not_allowed()
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
    } else {
        let fg_hover = theme.foreground;
        chip.cursor_pointer()
            .hover(move |s| s.bg(hover_bg).text_color(fg_hover))
            .active(|s| s.top(px(1.)))
            .on_click(move |_, window, cx| {
                app.update(cx, |this, cx| on_provider(this, provider, window, cx));
            })
    }
}

pub(super) fn render_provider_step<T: 'static>(
    view: ProviderStepView<T>,
    actions: &ProjectSetupActions<T>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider = chrome_divider_color(is_dark);

    let on_provider = actions.on_provider;
    let on_connect_system_credential = actions.on_connect_system_credential;
    let on_disconnect_credential = actions.on_disconnect_credential;
    let on_select_account = actions.on_select_account;

    let mut content = div().flex().flex_col().gap_3p5();

    content = content.child(
        div()
            .text_size(px(12.))
            .text_color(theme.muted_foreground)
            .child("Select a Git provider. You can connect an account now or add one later."),
    );

    // Compact provider chip switcher (14px icons instead of oversized 25px).
    let mut providers = div().flex().flex_wrap().gap_1p5();
    for provider in ProviderChoice::ALL {
        let selected = view.provider == provider;
        let supported = view.supported_providers.contains(&provider);
        providers = providers.child(provider_chip(
            provider,
            selected,
            supported,
            is_dark,
            view.app.clone(),
            on_provider,
            cx,
        ));
    }
    content = content.child(providers);

    // Conditional endpoint field with inline validation.
    if view.provider.requires_endpoint() {
        let has_err = view.endpoint_error.is_some();
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child(view.provider.endpoint_label()),
                )
                .child(input_with_validation(&view.custom_host, has_err, true, cx))
                .when_some(view.endpoint_error, |el, message| {
                    el.child(field_error_row(message, cx))
                }),
        );
    }

    let uses_aws_credentials = view.provider == ProviderChoice::AwsCodeCommit;
    let is_connected = !uses_aws_credentials
        && (view.selected_saved_account.is_some() || view.has_existing_credential);

    if let Some(ref status_msg) = view.auth_status_message
        && should_show_status_banner(is_connected, status_msg)
    {
        content = content.child(render_status_banner(status_msg, is_dark, cx));
    }

    if is_connected {
        let current_user = view
            .selected_saved_account
            .clone()
            .unwrap_or_else(|| "Saved Account".into());
        let handle_text = if current_user.starts_with("Saved ") {
            format!("Connected · {current_user}")
        } else {
            format!("Connected as @{current_user}")
        };
        let app_for_disc = view.app.clone();
        content = content.child(
            div()
                .p_3()
                .rounded(px(8.))
                .bg(theme.success.opacity(if is_dark { 0.10 } else { 0.08 }))
                .border_1()
                .border_color(theme.success.opacity(0.28))
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .min_w_0()
                        .child(
                            div()
                                .w(px(22.))
                                .h(px(22.))
                                .rounded_full()
                                .bg(theme.success.opacity(0.16))
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .child(
                                    check_icon().w(px(12.)).h(px(12.)).text_color(theme.success),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(1.))
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .truncate()
                                        .child(handle_text),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(theme.muted_foreground)
                                        .child("Stored in macOS Keychain."),
                                ),
                        ),
                )
                .child(
                    Button::new("btn-disconnect-cred")
                        .label("Disconnect")
                        .outline()
                        .compact()
                        .on_click(move |_, window, cx| {
                            app_for_disc
                                .update(cx, |this, cx| on_disconnect_credential(this, window, cx));
                        }),
                ),
        );
    } else if uses_aws_credentials {
        content = content.child(
            div()
                .p_3()
                .rounded(px(8.))
                .bg(inset_well_color(is_dark))
                .border_1()
                .border_color(divider)
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(12.))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child("Uses AWS CLI credentials"),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.muted_foreground)
                        .child(
                            "CodeCommit uses your configured AWS profile and IAM credentials. Enter a region above, then add the source ‘all’ after creating the project.",
                        ),
                ),
        );
    } else {
        // Surface instant Keychain & saved account options before other auth methods.
        if let Some((ref username, _)) = view.system_credential {
            let user_label = username.clone();
            let app_for_conn = view.app.clone();
            content = content.child(
                div()
                    .p_3()
                    .rounded(px(8.))
                    .bg(inset_well_color(is_dark))
                    .border_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .truncate()
                                    .child(format!("Detected @{user_label} in Keychain")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.muted_foreground)
                                    .child(
                                        "Instant connection using your existing Git credential.",
                                    ),
                            ),
                    )
                    .child(
                        Button::new("btn-connect-system-cred")
                            .label("Connect")
                            .primary()
                            .compact()
                            .on_click(move |_, window, cx| {
                                app_for_conn.update(cx, |this, cx| {
                                    on_connect_system_credential(this, window, cx)
                                });
                            }),
                    ),
            );
        }

        if !view.saved_accounts.is_empty() {
            let mut saved_row = div().flex().items_center().gap_1p5().flex_wrap().child(
                div()
                    .text_size(px(11.))
                    .font_medium()
                    .text_color(theme.muted_foreground)
                    .child("Saved accounts:"),
            );
            for acc in &view.saved_accounts {
                let handle = acc.handle.clone();
                let app_for_acc = view.app.clone();
                saved_row = saved_row.child(
                    Button::new(format!("btn-use-saved-{}", acc.handle))
                        .label(format!("@{handle}"))
                        .outline()
                        .compact()
                        .on_click(move |_, window, cx| {
                            let h = handle.clone();
                            app_for_acc
                                .update(cx, |this, cx| on_select_account(this, h, window, cx));
                        }),
                );
            }
            content = content.child(saved_row);
        }

        let has_recommended_account =
            view.system_credential.is_some() || !view.saved_accounts.is_empty();
        content = content.child(auth::render_auth_methods(
            &view,
            has_recommended_account,
            is_dark,
            actions,
            cx,
        ));
    }

    content.child(
        div()
            .text_size(px(11.))
            .text_color(theme.muted_foreground)
            .child("Authentication is optional — you can connect or update credentials later."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_auth_status_distinguishes_errors_warnings_and_success() {
        assert_eq!(
            classify_auth_status("Could not connect to GitHub: 401 Unauthorized"),
            AuthStatusTone::Error
        );
        assert_eq!(
            classify_auth_status("OAuth error: invalid_client"),
            AuthStatusTone::Error
        );
        assert_eq!(
            classify_auth_status("No existing Git credential was found for this host."),
            AuthStatusTone::Warning
        );
        assert_eq!(
            classify_auth_status("Connected to GitHub as @devenvoy."),
            AuthStatusTone::Success
        );
        assert_eq!(
            classify_auth_status("Checking GitHub token…"),
            AuthStatusTone::Info
        );
    }

    #[test]
    fn status_banner_hides_duplicate_success_when_connected() {
        assert!(!should_show_status_banner(
            true,
            "Connected to GitHub as @devenvoy."
        ));
        assert!(!should_show_status_banner(
            true,
            "Using validated Keychain credentials for @devenvoy."
        ));
        assert!(should_show_status_banner(
            true,
            "Could not connect to GitHub: rate limit exceeded"
        ));
        assert!(should_show_status_banner(
            false,
            "Found an existing Git credential. Use the account shown below to connect."
        ));
    }
}
