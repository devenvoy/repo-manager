//! First-run library initialization view (`440px` fixed standalone window).

use crate::components::motion_button::Button;
use crate::views::onboarding::{trust_badge_strip, welcome_brand_header, welcome_window_shell};
use gpui_kit::base::Disableable as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::form::{Field, Form};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{Context, Entity, IntoElement, ParentElement as _, Styled as _, div, px};

/// Renders the compact standalone first-run library setup window (`440px` fixed).
pub fn render_welcome<T: 'static>(
    library_input: &Entity<InputState>,
    path_input: &Entity<InputState>,
    cx: &Context<T>,
    on_create: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let theme = cx.theme();
    let can_create = !library_input.read(cx).value().trim().is_empty()
        && !path_input.read(cx).value().trim().is_empty();

    let body = div()
        .flex()
        .flex_col()
        .gap_4()
        .child(welcome_brand_header(
            "Set Up Release Desk",
            "Choose where to store your managed library. Your existing project stays untouched.",
            theme,
        ))
        .child(trust_badge_strip(theme))
        .child(
            Form::new()
                .child(
                    Field::new().label("Library Parent Folder").child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Input::new(library_input))
                            .child(field_hint(
                                "Release Desk creates its managed library inside this folder.",
                                theme,
                            )),
                    ),
                )
                .child(
                    Field::new().label("Project Snapshot Path").child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(Input::new(path_input))
                            .child(field_hint(
                                "Linked read-only — files in this folder are never modified.",
                                theme,
                            )),
                    ),
                ),
        );

    let mut create_btn = Button::new("create-library")
        .primary()
        .label("Create Library")
        .disabled(!can_create)
        .on_click(cx.listener(move |this, _, _, cx| on_create(this, cx)));

    if !can_create {
        create_btn = create_btn.tooltip("Enter both folder paths to continue.");
    }

    let footer = div().flex().items_center().justify_end().child(create_btn);

    welcome_window_shell("welcome-window-sheet", body, footer, theme)
}

fn field_hint(text: &str, theme: &gpui_kit::component::Theme) -> impl IntoElement {
    div()
        .text_size(px(11.))
        .text_color(theme.muted_foreground)
        .child(text.to_string())
}
