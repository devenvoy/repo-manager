//! Available authentication methods with progressive disclosure so users see
//! one clear path up front instead of a wall of three auth forms.

use super::*;
use crate::components::icons::{
    chevron_down_icon, chevron_right_icon, copy_icon, external_link_icon,
};
use gpui_kit::BoxShadow;
use gpui_kit::point;

fn is_auth_in_progress<T: 'static>(view: &ProviderStepView<T>) -> bool {
    view.device_user_code.is_some()
        || view.auth_status_message.as_deref().is_some_and(|message| {
            message.contains("secure callback") || message.contains("Waiting for authorization")
        })
}

fn auth_method_segment(
    id: &'static str,
    label: &'static str,
    active: bool,
    is_dark: bool,
    cx: &App,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let theme = cx.theme();
    let active_bg = if is_dark {
        white().opacity(0.13)
    } else {
        theme.secondary
    };
    let active_border = if is_dark {
        white().opacity(0.11)
    } else {
        black().opacity(0.09)
    };
    let hover_bg = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.05)
    };
    let item = div()
        .id(id)
        .h(px(22.))
        .px_2p5()
        .rounded(px(5.))
        .border_1()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.5))
        .whitespace_nowrap()
        .flex_shrink_0()
        .on_click(move |_, _, cx| on_click(cx))
        .child(label);

    if active {
        let thumb_shadows = vec![
            BoxShadow {
                color: black().opacity(if is_dark { 0.42 } else { 0.11 }),
                offset: point(px(0.), px(1.)),
                blur_radius: px(2.),
                spread_radius: px(0.),
                inset: false,
            },
            BoxShadow {
                color: white().opacity(if is_dark { 0.08 } else { 0.55 }),
                offset: point(px(0.), px(1.)),
                blur_radius: px(0.),
                spread_radius: px(0.),
                inset: true,
            },
        ];
        item.cursor_default()
            .bg(active_bg)
            .border_color(active_border)
            .shadow(thumb_shadows)
            .font_semibold()
            .text_color(theme.foreground)
    } else {
        let fg = theme.foreground;
        item.cursor_pointer()
            .border_color(theme.transparent)
            .font_medium()
            .text_color(theme.muted_foreground)
            .hover(move |s| s.bg(hover_bg).text_color(fg))
            .active(|s| s.top(px(1.)))
    }
}

fn render_disclosure_toggle(
    id: &'static str,
    label: SharedString,
    expanded: bool,
    ui_state: Entity<SetupUiState>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let chevron = if expanded {
        chevron_down_icon()
            .w(px(12.))
            .h(px(12.))
            .text_color(theme.muted_foreground)
            .into_any_element()
    } else {
        chevron_right_icon()
            .w(px(12.))
            .h(px(12.))
            .text_color(theme.muted_foreground)
            .into_any_element()
    };

    div()
        .id(id)
        .cursor_pointer()
        .self_start()
        .px_1p5()
        .py_1()
        .rounded(px(5.))
        .flex()
        .items_center()
        .gap_1()
        .text_size(px(11.5))
        .font_medium()
        .text_color(theme.muted_foreground)
        .hover(|s| s.text_color(theme.foreground))
        .on_click(move |_, _, cx| {
            ui_state.update(cx, |state, cx| {
                state.alt_auth_expanded = !state.alt_auth_expanded;
                cx.notify();
            });
        })
        .child(chevron)
        .child(label)
}

struct DeviceCodeBoxProps<T: 'static> {
    title: &'static str,
    subtitle: &'static str,
    code: String,
    cancel_id: &'static str,
    copy_id: &'static str,
    is_dark: bool,
    app: Entity<T>,
    on_cancel: fn(&mut T, &mut Context<T>),
    on_copy: fn(&mut T, String, &mut Context<T>),
}

fn render_device_code_box<T: 'static>(props: DeviceCodeBoxProps<T>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let app_for_cancel = props.app.clone();
    let code_for_copy = props.code.clone();
    let on_cancel = props.on_cancel;
    let on_copy = props.on_copy;

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_semibold()
                                .text_color(theme.foreground)
                                .child(props.title),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.muted_foreground)
                                .child(props.subtitle),
                        ),
                )
                .child(
                    Button::new(props.cancel_id)
                        .label("Cancel")
                        .ghost()
                        .compact()
                        .on_click(move |_, _, cx| {
                            app_for_cancel.update(cx, on_cancel);
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2p5()
                .child(
                    div()
                        .px_4()
                        .py_1p5()
                        .rounded(px(6.))
                        .bg(if props.is_dark {
                            black().opacity(0.32)
                        } else {
                            theme.background
                        })
                        .border_1()
                        .border_color(theme.border)
                        .font_family(theme.mono_font_family.clone())
                        .text_size(px(16.))
                        .font_bold()
                        .text_color(theme.primary)
                        .child(props.code),
                )
                .child(
                    Button::new(props.copy_id)
                        .icon(copy_icon().w(px(13.)).h(px(13.)))
                        .label("Copy Code")
                        .outline()
                        .compact()
                        .on_click(move |_, _, cx| {
                            let c = code_for_copy.clone();
                            props.app.update(cx, |this, cx| on_copy(this, c, cx));
                        }),
                ),
        )
}

fn render_active_method_card<T: 'static>(
    view: &ProviderStepView<T>,
    is_browser: bool,
    is_webview: bool,
    is_dark: bool,
    actions: &ProjectSetupActions<T>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let card = div()
        .p_3p5()
        .rounded(px(8.))
        .bg(inset_well_color(is_dark))
        .border_1()
        .border_color(chrome_divider_color(is_dark))
        .flex()
        .flex_col()
        .gap_3();

    if is_browser && view.provider != ProviderChoice::GitHub {
        let (description, hint) = match view.provider.browser_auth() {
            BrowserAuth::GitLabPkce => (
                "Sign in with GitLab in your default browser.",
                "Uses PKCE and returns to Release Desk automatically.",
            ),
            BrowserAuth::AzureEntra => (
                "Sign in with your work or school Microsoft account.",
                "Uses Entra ID and returns to Release Desk automatically.",
            ),
            BrowserAuth::ForgePkce => (
                "Sign in with your forge account in your default browser.",
                "Uses PKCE and returns to Release Desk automatically.",
            ),
            _ => ("Browser sign-in is not configured for this provider.", ""),
        };
        let waiting = view
            .auth_status_message
            .as_deref()
            .is_some_and(|message| message.contains("secure callback"));
        let app_for_oauth = view.app.clone();
        let on_auth_browser = actions.on_auth_browser;
        let on_cancel = actions.on_cancel_browser_auth;

        let mut btn_row = div().flex().items_center().gap_2().child(
            Button::new("btn-start-provider-oauth")
                .label("Continue in Browser")
                .primary()
                .compact()
                .on_click(move |_, window, cx| {
                    app_for_oauth.update(cx, |this, cx| on_auth_browser(this, window, cx));
                }),
        );
        if waiting {
            let app_for_cancel = view.app.clone();
            btn_row = btn_row.child(
                Button::new("btn-cancel-provider-oauth")
                    .label("Cancel sign-in")
                    .ghost()
                    .compact()
                    .on_click(move |_, _, cx| {
                        app_for_cancel.update(cx, on_cancel);
                    }),
            );
        }

        return card
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_medium()
                            .text_color(theme.foreground)
                            .child(description),
                    )
                    .when(!hint.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme.muted_foreground)
                                .child(hint),
                        )
                    }),
            )
            .child(btn_row);
    }

    if is_browser {
        if let Some(ref code) = view.device_user_code {
            return card.child(render_device_code_box(
                DeviceCodeBoxProps {
                    title: "Enter code on GitHub",
                    subtitle: "Authorize Release Desk in your browser using this one-time code:",
                    code: code.clone(),
                    cancel_id: "btn-cancel-oauth",
                    copy_id: "btn-copy-device-code",
                    is_dark,
                    app: view.app.clone(),
                    on_cancel: actions.on_cancel_browser_auth,
                    on_copy: actions.on_copy_code,
                },
                cx,
            ));
        }

        let app_for_oauth = view.app.clone();
        let on_auth_browser = actions.on_auth_browser;
        return card
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_medium()
                            .text_color(theme.foreground)
                            .child("Sign in with GitHub in your browser"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.muted_foreground)
                            .child("Uses GitHub's device code flow and stores your token in macOS Keychain."),
                    ),
            )
            .child(
                div().flex().child(
                    Button::new("btn-start-browser-oauth")
                        .label("Sign in with Browser")
                        .primary()
                        .compact()
                        .on_click(move |_, window, cx| {
                            app_for_oauth.update(cx, |this, cx| on_auth_browser(this, window, cx));
                        }),
                ),
            );
    }

    if is_webview {
        if let Some(ref code) = view.device_user_code {
            return card.child(render_device_code_box(
                DeviceCodeBoxProps {
                    title: "In-App Webview Active",
                    subtitle: "Enter this one-time code in the opened sign-in window:",
                    code: code.clone(),
                    cancel_id: "btn-cancel-webview-oauth",
                    copy_id: "btn-copy-device-code-wv",
                    is_dark,
                    app: view.app.clone(),
                    on_cancel: actions.on_cancel_browser_auth,
                    on_copy: actions.on_copy_code,
                },
                cx,
            ));
        }

        let app_for_wv = view.app.clone();
        let on_auth_webview = actions.on_auth_webview;
        return card
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_medium()
                            .text_color(theme.foreground)
                            .child("Sign in without leaving Release Desk"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.muted_foreground)
                            .child("Opens a native WebKit sign-in window."),
                    ),
            )
            .child(
                div().flex().child(
                    Button::new("btn-start-webview-oauth")
                        .label("Open Sign-In Window")
                        .primary()
                        .compact()
                        .on_click(move |_, window, cx| {
                            app_for_wv.update(cx, |this, cx| on_auth_webview(this, window, cx));
                        }),
                ),
            );
    }

    // Personal access token flow
    let token_label = if view.provider == ProviderChoice::Bitbucket {
        "Atlassian API token".to_string()
    } else {
        format!("{} access token", view.provider.label())
    };
    let create_url_label = format!("Create token on {}", view.provider.label());
    let app_for_save = view.app.clone();
    let app_for_open = view.app.clone();
    let on_save_token = actions.on_save_token;
    let on_open_token_url = actions.on_open_token_url;

    card.child(
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .text_size(px(11.5))
                    .font_semibold()
                    .text_color(theme.foreground)
                    .child(token_label),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(theme.mono_font_family.clone())
                            .child(Input::new(&view.token)),
                    )
                    .child(
                        Button::new("btn-save-pat")
                            .label("Save Token")
                            .primary()
                            .compact()
                            .on_click(move |_, window, cx| {
                                app_for_save.update(cx, |this, cx| on_save_token(this, window, cx));
                            }),
                    ),
            ),
    )
    .child(
        div().flex().items_center().justify_between().child(
            Button::new("btn-open-token-gen")
                .icon(external_link_icon().w(px(12.)).h(px(12.)))
                .label(create_url_label)
                .ghost()
                .compact()
                .on_click(move |_, window, cx| {
                    app_for_open.update(cx, |this, cx| on_open_token_url(this, window, cx));
                }),
        ),
    )
}

pub(super) fn render_auth_methods<T: 'static>(
    view: &ProviderStepView<T>,
    has_recommended_account: bool,
    is_dark: bool,
    actions: &ProjectSetupActions<T>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let has_browser = view.browser_auth_available;
    let has_webview = view.provider == ProviderChoice::GitHub;
    let method_count = usize::from(has_browser) + usize::from(has_webview) + 1;
    let has_multiple_methods = method_count > 1;
    let auth_in_progress = is_auth_in_progress(view);

    let is_browser = has_browser && view.auth_mode == AuthModeChoice::OAuthBrowser;
    let is_webview = has_webview && view.auth_mode == AuthModeChoice::OAuthWebview;
    let show_switcher = has_multiple_methods && (view.alt_auth_expanded || auth_in_progress);
    let hide_card_behind_disclosure =
        has_recommended_account && !view.alt_auth_expanded && !auth_in_progress;

    let mut content = div().flex().flex_col().gap_2p5();

    if hide_card_behind_disclosure {
        return content.child(render_disclosure_toggle(
            "auth-disclosure-toggle",
            "Use a different sign-in method…".into(),
            false,
            view.ui_state.clone(),
            cx,
        ));
    }

    if show_switcher {
        let on_select_auth_tab = actions.on_select_auth_tab;
        let track_bg = if is_dark {
            black().opacity(0.32)
        } else {
            theme.muted
        };
        let track_border = if is_dark {
            white().opacity(0.065)
        } else {
            black().opacity(0.075)
        };
        let mut tab_bar = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_0p5()
            .p(px(2.))
            .rounded(px(7.))
            .bg(track_bg)
            .border_1()
            .border_color(track_border);

        if has_browser {
            let app = view.app.clone();
            tab_bar = tab_bar.child(auth_method_segment(
                "auth-tab-browser",
                "Browser",
                is_browser,
                is_dark,
                cx,
                move |cx| {
                    app.update(cx, |this, cx| {
                        on_select_auth_tab(this, AuthModeChoice::OAuthBrowser, cx)
                    });
                },
            ));
        }
        if has_webview {
            let app = view.app.clone();
            tab_bar = tab_bar.child(auth_method_segment(
                "auth-tab-webview",
                "Webview",
                is_webview,
                is_dark,
                cx,
                move |cx| {
                    app.update(cx, |this, cx| {
                        on_select_auth_tab(this, AuthModeChoice::OAuthWebview, cx)
                    });
                },
            ));
        }
        let token_label = if view.provider == ProviderChoice::Bitbucket {
            "API Token"
        } else {
            "Token"
        };
        let app_tok = view.app.clone();
        let is_token = !is_browser && !is_webview;
        tab_bar = tab_bar.child(auth_method_segment(
            "auth-tab-token",
            token_label,
            is_token,
            is_dark,
            cx,
            move |cx| {
                app_tok.update(cx, |this, cx| {
                    on_select_auth_tab(this, AuthModeChoice::Token, cx)
                });
            },
        ));

        let mut header_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .flex_wrap()
            .child(tab_bar);

        if !auth_in_progress {
            header_row = header_row.child(render_disclosure_toggle(
                "auth-disclosure-toggle",
                "Hide options".into(),
                true,
                view.ui_state.clone(),
                cx,
            ));
        }
        content = content.child(header_row);
    }

    content = content.child(render_active_method_card(
        view, is_browser, is_webview, is_dark, actions, cx,
    ));

    // Secondary row: disclosure link for other auth methods + Keychain check.
    let mut utility_row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .flex_wrap();

    if has_multiple_methods && !show_switcher {
        utility_row = utility_row.child(render_disclosure_toggle(
            "auth-disclosure-toggle",
            "Use another sign-in method…".into(),
            false,
            view.ui_state.clone(),
            cx,
        ));
    } else if has_recommended_account && !auth_in_progress && !has_multiple_methods {
        utility_row = utility_row.child(render_disclosure_toggle(
            "auth-disclosure-toggle",
            "Hide token form".into(),
            true,
            view.ui_state.clone(),
            cx,
        ));
    } else {
        utility_row = utility_row.child(div());
    }

    if view.system_credential.is_none() && !auth_in_progress {
        let app_for_find = view.app.clone();
        let on_find = actions.on_find_system_credential;
        utility_row = utility_row.child(
            Button::new("btn-find-system-git-credential")
                .label("Check Keychain")
                .ghost()
                .compact()
                .on_click(move |_, _, cx| {
                    app_for_find.update(cx, on_find);
                }),
        );
    }

    content = content.child(utility_row);

    if !has_browser {
        content = content.child(
            div()
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .child(format!(
                    "Browser sign-in isn't configured for {}. Use a token or Keychain account.",
                    view.provider.label()
                )),
        );
    }

    content
}
