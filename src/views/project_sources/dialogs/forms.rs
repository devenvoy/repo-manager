//! Compact modal forms: `Add Source` input dialog and `Remove Source` NSAlert confirmation.

use super::super::SourceDialog;
use super::super::avatar::{profile_image_sized, provider_choice, provider_plate_chip};
use super::chrome::{
    dialog_footer_bar, dialog_sheet_shell, dialog_titlebar, modal_scrim, safety_banner,
    subtle_divider,
};
use super::model::provider_display_name;
use crate::components::badge::tabular_nums;
use crate::components::icons::{alert_circle_icon, trash_icon};
use crate::components::motion_button::Button;
use crate::styles::theme::{is_dark_theme, metrics};
use crate::workspace_sources::WorkspaceSource;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{AnyElement, Context, Entity, ParentElement as _, Styled as _, Window, div, px};

const DELETE_DEBOUNCE_MS: u64 = 500;

pub(super) fn render_add_source_dialog<T: 'static>(
    input: &Entity<InputState>,
    busy: bool,
    cx: &Context<T>,
    on_add: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    on_dialog: impl Fn(SourceDialog, &mut T, &mut Context<T>) + Copy + 'static,
) -> AnyElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let has_input = !input.read(cx).value().trim().is_empty();
    let host_close = cx.entity().clone();

    let hint = if busy {
        "Discovering repositories…".to_string()
    } else {
        "Repositories are listed first. Nothing is cloned until you review disk paths.".to_string()
    };

    let sheet = dialog_sheet_shell(420., theme.border, theme)
        .child(dialog_titlebar(
            "Add Source",
            theme,
            "close-add-source",
            move |_, cx| {
                host_close.update(cx, |this, cx| on_dialog(SourceDialog::Closed, this, cx));
            },
        ))
        .child(
            div()
                .p_4()
                .flex()
                .flex_col()
                .gap_2p5()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_semibold()
                                .text_color(theme.foreground)
                                .child("User, organization, or URL"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.muted_foreground)
                                .child("Enter a handle (e.g. storytold) or paste a profile or repository URL."),
                        ),
                )
                .child(Input::new(input))
                .child(safety_banner(hint, theme)),
        )
        .child(
            dialog_footer_bar(theme)
                .justify_end()
                .gap_2()
                .child(
                    Button::new("cancel-add-source")
                        .label("Cancel")
                        .compact()
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_dialog(SourceDialog::Closed, this, cx)
                        })),
                )
                .child(
                    Button::new("confirm-add-source")
                        .label(if busy { "Finding…" } else { "Add" })
                        .compact()
                        .primary()
                        .loading(busy)
                        .disabled(busy || !has_input)
                        .on_click(
                            cx.listener(move |this, _, window, cx| on_add(this, window, cx)),
                        ),
                ),
        );

    modal_scrim(is_dark, "source-dialog-add", sheet)
}

pub(super) fn render_confirm_delete_dialog<T: 'static>(
    source_index: usize,
    source: &WorkspaceSource,
    cx: &Context<T>,
    on_remove: impl Fn(usize, &mut T, &mut Context<T>) + Copy + 'static,
    on_dialog: impl Fn(SourceDialog, &mut T, &mut Context<T>) + Copy + 'static,
) -> AnyElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let total = source.repositories.len();
    let selected = source.repositories.iter().filter(|r| r.selected).count();
    let provider_label = provider_display_name(&source.provider);
    let choice = provider_choice(&source.provider);

    let tracked_summary = if total == 0 {
        format!("No repositories discovered yet · {provider_label}")
    } else {
        format!("{selected} selected of {total} repositories · {provider_label}")
    };

    let identity_card = div()
        .px_3()
        .py_2()
        .rounded(px(metrics::RADIUS_CONTROL))
        .border_1()
        .border_color(subtle_divider(theme))
        .bg(theme.background)
        .flex()
        .items_center()
        .gap_2p5()
        .child(profile_image_sized(source, 26., cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(
                    div()
                        .text_size(px(12.))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .truncate()
                        .child(format!("@{}", source.handle)),
                )
                .child(
                    div()
                        .font_features(tabular_nums())
                        .text_size(px(11.))
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(tracked_summary),
                ),
        )
        .child(provider_plate_chip(
            &source.provider,
            choice,
            18.,
            11.,
            theme,
        ));

    let sheet = dialog_sheet_shell(400., theme.danger.opacity(0.42), theme)
        .child(
            div()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap_3()
                        .child(
                            div()
                                .w(px(34.))
                                .h(px(34.))
                                .rounded_full()
                                .bg(theme.danger.opacity(0.12))
                                .border_1()
                                .border_color(theme.danger.opacity(0.30))
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .child(
                                    alert_circle_icon()
                                        .w(px(18.))
                                        .h(px(18.))
                                        .text_color(theme.danger),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child(format!("Remove source \"@{}\"?", source.handle)),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .line_height(px(17.))
                                        .text_color(theme.muted_foreground)
                                        .child(
                                            "Stops tracking this profile in Release Desk. Cloned repositories on disk stay completely untouched.",
                                        ),
                                ),
                        ),
                )
                .child(identity_card),
        )
        .child(
            dialog_footer_bar(theme)
                .justify_end()
                .gap_2()
                .child(
                    Button::new("cancel-delete-source")
                        .label("Cancel")
                        .compact()
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_dialog(SourceDialog::Closed, this, cx)
                        })),
                )
                .child(
                    Button::new("confirm-delete-source")
                        .icon(trash_icon().w(px(13.)).h(px(13.)))
                        .label("Remove Source")
                        .compact()
                        .danger()
                        .debounce_ms(DELETE_DEBOUNCE_MS)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_remove(source_index, this, cx)
                        })),
                ),
        );

    modal_scrim(is_dark, "source-dialog-confirm-delete", sheet)
}
