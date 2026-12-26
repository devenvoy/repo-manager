//! Native modal sheets & NSAlert confirmation dialogs for Project Sources.

use super::avatar::{profile_image_sized, provider_choice};
use super::{SourceDialog, SourceFilter, matches_repository};
use crate::components::badge::{PillVariant, checkbox, status_pill};
use crate::components::icons::{refresh_icon, trash_icon};
use crate::components::motion_button::Button;
use crate::components::provider_icon::provider_icon;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, modal_scrim_color};
use crate::workspace_sources::{RepoKey, WorkspaceSource};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, black, div, px,
    white,
};
use release_desk_core::project::DiskLayout;
use release_desk_git::DestinationKind;
use std::collections::HashMap;
use std::path::Path;

fn modal_scrim<E: IntoElement + crate::styles::motion::StyledExtMarker>(
    cx_theme_bg_dark: bool,
    content: E,
) -> AnyElement {
    div()
        .occlude()
        .absolute()
        .inset_0()
        .bg(modal_scrim_color(cx_theme_bg_dark))
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(animate_sheet_enter("source-modal-sheet", content))
        .into_any_element()
}

fn dialog_titlebar<T: 'static>(
    title: impl Into<String>,
    cx: &Context<T>,
    on_close: impl Fn(&mut T, &mut Context<T>) + 'static,
    id: impl Into<gpui_kit::ElementId>,
) -> impl IntoElement {
    div()
        .h(px(36.))
        .px_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().muted)
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(12.))
                .font_semibold()
                .text_color(cx.theme().foreground)
                .child(title.into()),
        )
        .child(
            Button::new(id.into())
                .label("Close")
                .ghost()
                .on_click(cx.listener(move |this, _, _, cx| on_close(this, cx))),
        )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_source_dialog<
    T: 'static,
    FAdd: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FRemove: Fn(usize, &mut T, &mut Context<T>) + Copy + 'static,
    FRefresh: Fn(usize, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FToggle: Fn(usize, usize, &mut T, &mut Context<T>) + Copy + 'static,
    FReview: Fn(usize, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FDialog: Fn(SourceDialog, &mut T, &mut Context<T>) + Copy + 'static,
    FOpen: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
>(
    sources: &[WorkspaceSource],
    project_directory: &Path,
    disk_layout: DiskLayout,
    input: &Entity<InputState>,
    search: &Entity<InputState>,
    dialog: SourceDialog,
    busy: bool,
    destinations: &HashMap<RepoKey, DestinationKind>,
    destinations_pending: bool,
    cx: &Context<T>,
    on_add: FAdd,
    on_remove: FRemove,
    on_refresh: FRefresh,
    on_toggle: FToggle,
    on_review: FReview,
    on_dialog: FDialog,
    on_open: FOpen,
) -> AnyElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let hover_bg = if is_dark {
        white().opacity(0.04)
    } else {
        black().opacity(0.03)
    };

    match dialog {
        SourceDialog::Closed => div().into_any_element(),
        SourceDialog::ConfirmDelete(source_index) => {
            let Some(source) = sources.get(source_index) else {
                return div().into_any_element();
            };
            let sheet = div()
                .occlude()
                .relative()
                .w(px(390.))
                .max_w_full()
                .rounded(px(11.))
                .border_1()
                .border_color(cx.theme().danger.opacity(0.35))
                .bg(cx.theme().secondary)
                .shadow_lg()
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .p_5()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_semibold()
                                .child(format!("Remove source \"@{}\"?", source.handle)),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child("Stops tracking this profile. Cloned repositories on disk stay untouched."),
                        ),
                )
                .child(
                    div()
                        .px_4()
                        .py_2p5()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().muted)
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("cancel-delete-source")
                                .label("Cancel")
                                .outline()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_dialog(SourceDialog::Closed, this, cx)
                                })),
                        )
                        .child(
                            Button::new("confirm-delete-source")
                                .icon(trash_icon())
                                .label("Remove")
                                .danger()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_remove(source_index, this, cx)
                                })),
                        ),
                );
            modal_scrim(is_dark, sheet)
        }
        SourceDialog::Add => {
            let sheet = div()
                .occlude()
                .relative()
                .w(px(420.))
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
                .child(dialog_titlebar(
                    "Add Source",
                    cx,
                    move |this, cx| on_dialog(SourceDialog::Closed, this, cx),
                    "close-add-source",
                ))
                .child(
                    div()
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_semibold()
                                .child("User or organization handle"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(cx.theme().muted_foreground)
                                .child("Enter a handle (e.g. storytold) or paste a profile URL."),
                        )
                        .child(Input::new(input)),
                )
                .child(
                    div()
                        .px_4()
                        .py_2p5()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().muted)
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("cancel-add-source")
                                .label("Cancel")
                                .outline()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_dialog(SourceDialog::Closed, this, cx)
                                })),
                        )
                        .child(
                            Button::new("confirm-add-source")
                                .label(if busy { "Finding…" } else { "Add" })
                                .primary()
                                .disabled(busy)
                                .on_click(
                                    cx.listener(move |this, _, window, cx| {
                                        on_add(this, window, cx)
                                    }),
                                ),
                        ),
                );
            modal_scrim(is_dark, sheet)
        }
        SourceDialog::Select(_) if busy => modal_scrim(
            is_dark,
            div()
                .occlude()
                .w(px(360.))
                .p_5()
                .rounded(px(11.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(cx.theme().muted_foreground)
                        .child("Fetching repository list…"),
                )
                .child(
                    Button::new("cancel-fetching-repositories")
                        .label("Cancel")
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_dialog(SourceDialog::Closed, this, cx)
                        })),
                ),
        ),
        SourceDialog::Select(_) | SourceDialog::Review(_) if destinations_pending => modal_scrim(
            is_dark,
            div()
                .occlude()
                .w(px(360.))
                .p_5()
                .rounded(px(11.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(cx.theme().muted_foreground)
                        .child("Checking repository destinations…"),
                )
                .child(
                    Button::new("cancel-checking-destinations")
                        .label("Cancel")
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_dialog(SourceDialog::Closed, this, cx)
                        })),
                ),
        ),
        SourceDialog::Select(source_index) => {
            let Some(source) = sources.get(source_index) else {
                return div().into_any_element();
            };
            let query = search.read(cx).value().to_string();
            let mut rows = div()
                .rounded(px(9.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .overflow_hidden()
                .flex()
                .flex_col();
            let mut visible = 0;
            let mut already_managed = 0;
            let mut actionable = 0;
            for (repo_index, repo) in source.repositories.iter().enumerate() {
                let selected = repo.selected;
                let key = RepoKey::from_source_repo(source, repo);
                let dest_kind = destinations
                    .get(&key)
                    .cloned()
                    .unwrap_or(DestinationKind::Missing);
                let already_cloned = dest_kind.is_git_repo();
                let clonable = dest_kind.is_clonable();
                if selected && clonable {
                    actionable += 1;
                }
                if already_cloned {
                    already_managed += 1;
                }
                if !matches_repository(repo, &query, SourceFilter::All) {
                    continue;
                }
                visible += 1;
                let (badge_label, badge_variant) = if already_cloned {
                    ("Cloned", PillVariant::Success)
                } else if dest_kind == DestinationKind::EmptyDir {
                    ("Empty dir", PillVariant::Warning)
                } else if !clonable {
                    ("Conflict", PillVariant::Danger)
                } else if selected {
                    ("Ready", PillVariant::Primary)
                } else {
                    ("Remote", PillVariant::Neutral)
                };
                let lang = repo.primary_language.as_deref().unwrap_or("");
                let meta = if lang.is_empty() {
                    repo.default_branch.clone()
                } else {
                    format!("{lang} · {}", repo.default_branch)
                };
                let browser_url = source.repository_browser_url(repo);
                let mut row = div()
                    .id(format!("pick-repo-{source_index}-{repo_index}"))
                    .cursor_pointer()
                    .w_full()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(divider)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_toggle(source_index, repo_index, this, cx)
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_1()
                            .min_w_0()
                            .gap_2p5()
                            .child(checkbox(selected, cx.theme()))
                            .child(
                                div().flex().flex_col().flex_1().min_w_0().child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_semibold()
                                                .truncate()
                                                .child(repo.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(cx.theme().muted_foreground)
                                                .truncate()
                                                .child(meta),
                                        ),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .gap_2()
                            .child(status_pill(badge_label, badge_variant, false, cx.theme())),
                    );
                if let Some(url) = browser_url {
                    row = row.child(
                        Button::new(format!("repo-provider-{source_index}-{repo_index}"))
                            .icon(provider_icon(provider_choice(&source.provider)))
                            .ghost()
                            .tooltip("Open on provider")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                on_open(url.clone(), this, cx);
                            })),
                    );
                }
                rows = rows.child(row);
            }
            if visible == 0 {
                rows = rows.child(
                    div()
                        .p_5()
                        .text_size(px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .child(if source.repositories.is_empty() {
                            "No repositories discovered for this source."
                        } else {
                            "No repositories match your search."
                        }),
                );
            }
            let total_selected = source.repositories.iter().filter(|r| r.selected).count();
            let sheet = div()
                .occlude()
                .relative()
                .w(px(680.))
                .max_w_full()
                .h(px(540.))
                .max_h_full()
                .rounded(px(11.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .shadow_lg()
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(dialog_titlebar(
                    format!("Choose Repositories — @{}", source.handle),
                    cx,
                    move |this, cx| on_dialog(SourceDialog::Closed, this, cx),
                    "close-repository-picker",
                ))
                .child(
                    div()
                        .px_4()
                        .pt_3()
                        .pb_2()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2p5()
                                .child(profile_image_sized(source, 26., cx))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!(
                                            "{} found · {total_selected} selected · {already_managed} cloned",
                                            source.repositories.len()
                                        )),
                                ),
                        )
                        .child(
                            Button::new("refresh-source-modal")
                                .icon(refresh_icon())
                                .outline()
                                .tooltip("Refresh repositories")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_refresh(source_index, this, window, cx)
                                })),
                        ),
                )
                .child(div().px_4().pb_2().child(Input::new(search)))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .px_4()
                        .pb_3()
                        .overflow_y_scrollbar()
                        .child(rows),
                )
                .child(
                    div()
                        .px_4()
                        .py_2p5()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().muted)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(cx.theme().muted_foreground)
                                .child(if actionable > 0 {
                                    format!("{total_selected} selected · {actionable} ready to clone")
                                } else {
                                    format!("{total_selected} selected")
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("cancel-picker")
                                        .label("Done")
                                        .outline()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            on_dialog(SourceDialog::Closed, this, cx)
                                        })),
                                )
                                .child(
                                    Button::new("review-selected-repositories")
                                        .label("Review Destinations…")
                                        .primary()
                                        .disabled(total_selected == 0)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            on_dialog(SourceDialog::Review(source_index), this, cx)
                                        })),
                                ),
                        ),
                );
            modal_scrim(is_dark, sheet)
        }
        SourceDialog::Review(source_index) => {
            let Some(source) = sources.get(source_index) else {
                return div().into_any_element();
            };
            let mut plans = div()
                .rounded(px(9.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .overflow_hidden()
                .flex()
                .flex_col();
            let mut count = 0;
            for repo in &source.repositories {
                if !repo.selected {
                    continue;
                }
                let key = RepoKey::from_source_repo(source, repo);
                let dest_kind = destinations
                    .get(&key)
                    .cloned()
                    .unwrap_or(DestinationKind::Missing);
                if !dest_kind.is_clonable() {
                    continue;
                }
                let target = crate::repository_git::resolve_target_path(
                    project_directory,
                    disk_layout,
                    crate::repository_git::repository_owner(source, repo),
                    &repo.name,
                );
                count += 1;
                plans = plans.child(
                    div()
                        .px_3()
                        .py_2()
                        .border_b_1()
                        .border_color(divider)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_semibold()
                                .flex_shrink_0()
                                .child(repo.name.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(target.display().to_string()),
                        )
                        .child(status_pill(
                            "Ready",
                            PillVariant::Success,
                            false,
                            cx.theme(),
                        )),
                );
            }
            if count == 0 {
                plans = plans.child(
                    div()
                        .p_5()
                        .text_size(px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .child("No new repositories ready to clone."),
                );
            }
            let sheet = div()
                .occlude()
                .relative()
                .w(px(680.))
                .max_w_full()
                .max_h(px(520.))
                .rounded(px(11.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .shadow_lg()
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(dialog_titlebar(
                    "Clone Destination Review",
                    cx,
                    move |this, cx| on_dialog(SourceDialog::Closed, this, cx),
                    "close-clone-review",
                ))
                .child(
                    div()
                        .px_4()
                        .pt_3()
                        .pb_2()
                        .text_size(px(11.5))
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "{count} repositories from @{} will be cloned. Existing folders are never overwritten.",
                            source.handle
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .px_4()
                        .pb_3()
                        .overflow_y_scrollbar()
                        .child(plans),
                )
                .child(
                    div()
                        .px_4()
                        .py_2p5()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().muted)
                        .flex()
                        .justify_between()
                        .gap_2()
                        .child(
                            Button::new("back-to-repositories")
                                .label("← Back")
                                .outline()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_dialog(SourceDialog::Select(source_index), this, cx)
                                })),
                        )
                        .child(
                            Button::new("clone-from-source-dialog")
                                .label(format!("Clone Selected ({count})"))
                                .primary()
                                .disabled(count == 0)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_review(source_index, this, window, cx)
                                })),
                        ),
                );
            modal_scrim(is_dark, sheet)
        }
    }
}
