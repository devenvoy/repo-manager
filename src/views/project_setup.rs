//! Two-step project setup modal sheet matching `docs/redesign-app.html`.

mod provider;

use crate::components::icons::close_icon;
use crate::components::motion_button::Button;
use crate::components::provider_icon::provider_icon;
use crate::components::toggle_button;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, modal_scrim_color};
use crate::workspace::{AuthModeChoice, BrowserAuth, ProviderChoice, SavedAccountInfo};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::form::{Field, Form};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use release_desk_core::project::DiskLayout;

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

fn layout_tree_card<T: 'static>(
    id: &'static str,
    title: &'static str,
    lines: [&'static str; 3],
    selected: bool,
    cx: &Context<T>,
    on_click: impl Fn(&mut T, &mut Context<T>) + 'static,
) -> impl IntoElement {
    let border_color = if selected {
        cx.theme().primary
    } else {
        cx.theme().border
    };
    let bg_color = if selected {
        cx.theme().primary.opacity(0.08)
    } else {
        cx.theme().background
    };

    div()
        .id(id)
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
        .gap_1p5()
        .active(|s| s.top(px(1.)))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(
            div()
                .text_size(px(12.))
                .font_semibold()
                .text_color(cx.theme().foreground)
                .child(title),
        )
        .child(
            div()
                .p_2()
                .rounded(px(6.))
                .bg(cx.theme().muted.opacity(0.55))
                .border_1()
                .border_color(cx.theme().border.opacity(0.7))
                .flex()
                .flex_col()
                .gap(px(1.))
                .text_size(px(11.))
                .text_color(cx.theme().muted_foreground)
                .child(lines[0])
                .child(lines[1])
                .child(lines[2]),
        )
}

pub fn render_project_setup<T: 'static>(
    props: ProjectSetupProps<'_>,
    cx: &Context<T>,
    actions: ProjectSetupActions<T>,
) -> impl IntoElement {
    let ProjectSetupActions {
        on_layout,
        on_next,
        on_back,
        on_browse,
        ..
    } = actions;
    let is_dark = is_dark_theme(cx.theme());

    let title = format!(
        "{} · Step {} of 2",
        if props.editing {
            "Edit Project"
        } else {
            "New Project"
        },
        props.step + 1
    );

    let body = match props.step {
        0 => div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_semibold()
                            .child("Project name"),
                    )
                    .child(Input::new(props.name)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_semibold()
                            .child("Folder on disk"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().flex_1().min_w_0().child(Input::new(props.directory)))
                            .child(
                                Button::new("browse-directory")
                                    .label("Choose…")
                                    .outline()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        on_browse(this, window, cx)
                                    })),
                            ),
                    ),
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
                            .child("Disk layout"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2p5()
                            .child(layout_tree_card(
                                "layout-flat",
                                "Flat",
                                ["Project/", "├── figcraft/", "└── wordcraft/"],
                                props.disk_layout == DiskLayout::Flat,
                                cx,
                                move |this, cx| on_layout(this, DiskLayout::Flat, cx),
                            ))
                            .child(layout_tree_card(
                                "layout-grouped",
                                "Grouped",
                                ["Project/", "└── storytold/", "    └── figcraft/"],
                                props.disk_layout == DiskLayout::Grouped,
                                cx,
                                move |this, cx| on_layout(this, DiskLayout::Grouped, cx),
                            )),
                    ),
            )
            .into_any_element(),
        _ => provider::render_provider_step(&props, cx, &actions).into_any_element(),
    };

    let sheet = div()
        .occlude()
        .relative()
        .w(px(540.))
        .max_w_full()
        .rounded(px(11.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .h(px(40.))
                .px_4()
                .flex_shrink_0()
                .border_b_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().muted)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child(title),
                )
                .child(
                    Button::new("setup-close-x")
                        .icon(close_icon().w(px(13.)).h(px(13.)))
                        .ghost()
                        .tooltip("Close")
                        .on_click(cx.listener(move |this, _, _, cx| on_back(this, cx))),
                ),
        )
        .child(
            // Use explicit max_h instead of flex_1().min_h_0() so Taffy never collapses body to 0px!
            div()
                .w_full()
                .max_h(px(460.))
                .p_4()
                .overflow_y_scrollbar()
                .child(body),
        )
        .child(
            div()
                .px_4()
                .py_3()
                .flex_shrink_0()
                .border_t_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().muted)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    Button::new("setup-back")
                        .label(if props.step == 0 {
                            "Cancel"
                        } else {
                            "← Back"
                        })
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| on_back(this, cx))),
                )
                .child(
                    Button::new("setup-next")
                        .label(if props.step == 1 {
                            if props.editing {
                                "Save"
                            } else {
                                "Create Project"
                            }
                        } else {
                            "Continue…"
                        })
                        .primary()
                        .on_click(cx.listener(move |this, _, _, cx| on_next(this, cx))),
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
        .child(animate_sheet_enter("project-setup-sheet", sheet))
}
