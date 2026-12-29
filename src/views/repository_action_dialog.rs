//! Native `NSAlert`-style confirmation dialog for destructive repository actions.
//!
//! Covers all three destructive repository alert variants:
//! - Permanently deleting a local checkout (optionally stopping tracking)
//! - Moving an incomplete non-repository folder (with bounded, scrollable preview) to macOS Trash
//! - Removing stale `.git` lock files when no Git operation is running
//!
//! Requires an exact repository-name match before enabling the destructive button.

use crate::components::badge::tabular_nums;
use crate::components::icons::alert_circle_icon;
use crate::components::motion_button::Button;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use crate::views::project_repository_status::RepositoryAction;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, RenderOnce, SharedString, Styled as _, Subscription, Window, black, div,
    px, white,
};
use std::rc::Rc;

const DIALOG_WIDTH: f32 = 400.;
const CONFIRM_DEBOUNCE_MS: u64 = 500;
const PREVIEW_ROW_HEIGHT: f32 = 20.;
const PREVIEW_PADDING_Y: f32 = 12.;
const PREVIEW_MIN_SCROLL_H: f32 = 34.;
const PREVIEW_MAX_SCROLL_H: f32 = 180.;
const MAX_PREVIEW_ENTRIES: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReversibilityTone {
    Danger,
    Warning,
}

#[derive(Debug, PartialEq, Eq)]
struct DialogSpec {
    title: String,
    description: String,
    reversibility: &'static str,
    tone: ReversibilityTone,
    confirm_label: &'static str,
    show_preview: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MatchState {
    Mismatch,
    WhitespaceOnlyMismatch,
    ExactMatch,
}

struct PreviewSummary<'a> {
    visible: &'a [String],
    total: usize,
    overflow: usize,
    scroll_height: f32,
}

fn build_dialog_spec(
    repository: &str,
    action: RepositoryAction,
    has_contents_preview: bool,
) -> DialogSpec {
    match action {
        RepositoryAction::RemoveStaleLocks => DialogSpec {
            title: "Remove stale Git locks?".to_string(),
            description: format!(
                "Deletes detected .git lock files (index.lock, FETCH_HEAD.lock, shallow.lock, or refs locks) for \"{repository}\". Repository files and commits stay intact."
            ),
            reversibility: "Only proceed if no Git operation is running",
            tone: ReversibilityTone::Warning,
            confirm_label: "Remove locks",
            show_preview: false,
        },
        RepositoryAction::DeleteFromDisk if has_contents_preview => DialogSpec {
            title: format!("Move \"{repository}\" to Trash?"),
            description: "Moves this incomplete non-repository folder (including any user files inside) to the macOS Trash. The repository stays listed in this project.".to_string(),
            reversibility: "Recoverable from macOS Trash until emptied",
            tone: ReversibilityTone::Warning,
            confirm_label: "Move to Trash",
            show_preview: true,
        },
        RepositoryAction::RemoveAndDelete if has_contents_preview => DialogSpec {
            title: format!("Move \"{repository}\" to Trash?"),
            description: "Removes this repository from the project and moves the non-repository folder (including any user files inside) to the macOS Trash.".to_string(),
            reversibility: "Recoverable from macOS Trash until emptied",
            tone: ReversibilityTone::Warning,
            confirm_label: "Move to Trash",
            show_preview: true,
        },
        RepositoryAction::RemoveAndDelete => DialogSpec {
            title: format!("Remove and delete \"{repository}\"?"),
            description: "Stops tracking this repository in this project and permanently deletes its local checkout from disk.".to_string(),
            reversibility: "Permanent · Cannot be undone",
            tone: ReversibilityTone::Danger,
            confirm_label: "Remove & delete",
            show_preview: false,
        },
        RepositoryAction::DeleteFromDisk
        | RepositoryAction::RemoveFromProject
        | RepositoryAction::RefreshIndex => DialogSpec {
            title: format!("Delete checkout \"{repository}\"?"),
            description: "Permanently deletes local checkout files from disk. The repository stays listed in this project.".to_string(),
            reversibility: "Permanent · Cannot be undone",
            tone: ReversibilityTone::Danger,
            confirm_label: "Delete checkout",
            show_preview: false,
        },
    }
}

fn classify_confirmation(typed: &str, expected: &str) -> MatchState {
    if expected.is_empty() {
        return MatchState::Mismatch;
    }
    if typed == expected {
        MatchState::ExactMatch
    } else if typed.trim() == expected {
        MatchState::WhitespaceOnlyMismatch
    } else {
        MatchState::Mismatch
    }
}

fn prepare_preview_entries(items: &[String]) -> PreviewSummary<'_> {
    let total = items.len();
    let visible_len = total.min(MAX_PREVIEW_ENTRIES);
    let overflow = total.saturating_sub(visible_len);
    let row_count = visible_len.max(1) + usize::from(overflow > 0);
    let scroll_height = (row_count as f32 * PREVIEW_ROW_HEIGHT + PREVIEW_PADDING_Y)
        .clamp(PREVIEW_MIN_SCROLL_H, PREVIEW_MAX_SCROLL_H);
    PreviewSummary {
        visible: &items[..visible_len],
        total,
        overflow,
        scroll_height,
    }
}

struct ConfirmObserver {
    target_repo: SharedString,
    last_state: MatchState,
    _subscription: Subscription,
}

type ConfirmClickHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
struct ConfirmationFooter {
    input: Entity<InputState>,
    repository: SharedString,
    confirm_label: &'static str,
    on_cancel: ConfirmClickHandler,
    on_confirm: ConfirmClickHandler,
}

impl RenderOnce for ConfirmationFooter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let initial_repo = self.repository.clone();
        let input_for_obs = self.input.clone();
        // `src/app.rs` does not observe `repository_action_confirmation` directly, so observe
        // here and refresh only when the confirmation match state transitions.
        let observer =
            window.use_keyed_state("repo-action-confirm-observer", cx, move |win, cx| {
                let initial_state =
                    classify_confirmation(input_for_obs.read(cx).value().as_ref(), &initial_repo);
                let subscription = cx.observe_in(
                    &input_for_obs,
                    win,
                    |state: &mut ConfirmObserver, input, window, cx| {
                        let next = classify_confirmation(
                            input.read(cx).value().as_ref(),
                            &state.target_repo,
                        );
                        if next != state.last_state {
                            state.last_state = next;
                            window.refresh();
                        }
                    },
                );
                ConfirmObserver {
                    target_repo: initial_repo,
                    last_state: initial_state,
                    _subscription: subscription,
                }
            });

        let typed = self.input.read(cx).value();
        let match_state = classify_confirmation(typed.as_ref(), &self.repository);
        observer.update(cx, |state, _| {
            state.target_repo = self.repository.clone();
            state.last_state = match_state;
        });

        let is_exact = match_state == MatchState::ExactMatch;
        let on_cancel = self.on_cancel;
        let on_confirm = self.on_confirm;
        let theme = cx.theme();

        div()
            .flex()
            .flex_col()
            .child(match_state_hint(match_state, theme))
            .child(
                div()
                    .px_4()
                    .py_3()
                    .border_t_1()
                    .border_color(theme.border)
                    .bg(theme.muted)
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-repository-delete")
                            .label("Cancel")
                            .outline()
                            .on_click(move |_, window, cx| on_cancel(window, cx)),
                    )
                    .child(
                        Button::new("confirm-repository-delete")
                            .label(self.confirm_label)
                            .danger()
                            .disabled(!is_exact)
                            .debounce_ms(CONFIRM_DEBOUNCE_MS)
                            .on_click(move |_, window, cx| on_confirm(window, cx)),
                    ),
            )
    }
}

fn match_state_hint(
    match_state: MatchState,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    let message = (match_state == MatchState::WhitespaceOnlyMismatch)
        .then_some("Remove leading or trailing spaces to match the exact repository name.");
    div().when_some(message, |el, text| {
        el.px_5()
            .pb_3()
            .text_size(px(11.))
            .text_color(theme.warning)
            .child(text)
    })
}

fn render_reversibility_badge(
    text: &'static str,
    tone: ReversibilityTone,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    let (fg, bg_alpha, border_alpha) = match tone {
        ReversibilityTone::Danger => (theme.danger, 0.10, 0.24),
        ReversibilityTone::Warning => (theme.warning, 0.11, 0.26),
    };
    div()
        .self_start()
        .mt_1()
        .px_2()
        .py(px(2.))
        .rounded(px(metrics::RADIUS_CHIP))
        .border_1()
        .border_color(fg.opacity(border_alpha))
        .bg(fg.opacity(bg_alpha))
        .text_size(px(11.))
        .font_medium()
        .text_color(fg)
        .child(text)
}

fn render_contents_preview(
    items: &[String],
    is_dark: bool,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    let summary = prepare_preview_entries(items);
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let count_label = if summary.total == 1 {
        "1 item".to_string()
    } else {
        format!("{} items", summary.total)
    };

    let list_body: AnyElement = if summary.visible.is_empty() {
        div()
            .px_3()
            .py_2()
            .text_size(px(11.5))
            .text_color(theme.muted_foreground)
            .child("Folder is empty or could not be read.")
            .into_any_element()
    } else {
        let mut rows = div()
            .id("repo-action-preview-scroll")
            .h(px(summary.scroll_height))
            .min_h_0()
            .overflow_y_scrollbar()
            .px_3()
            .py_1p5()
            .flex()
            .flex_col()
            .gap(px(2.))
            .font_family(theme.mono_font_family.clone())
            .children(summary.visible.iter().map(|entry| {
                let is_dir = entry.ends_with('/');
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(11.))
                    .line_height(px(18.))
                    .when(is_dir, |el| el.font_medium())
                    .text_color(if is_dir {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .truncate()
                    .child(entry.clone())
            }));
        if summary.overflow > 0 {
            rows = rows.child(
                div()
                    .pt_1()
                    .font_features(tabular_nums())
                    .text_size(px(11.))
                    .text_color(theme.muted_foreground)
                    .child(format!("… and {} more items", summary.overflow)),
            );
        }
        rows.into_any_element()
    };

    div()
        .w_full()
        .min_w_0()
        .rounded(px(7.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_shrink_0()
                .px_3()
                .py_1p5()
                .border_b_1()
                .border_color(divider)
                .bg(theme.muted.opacity(0.45))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_semibold()
                        .text_color(theme.muted_foreground)
                        .child("FOLDER CONTENTS"),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .font_features(tabular_nums())
                        .text_size(px(10.5))
                        .text_color(theme.muted_foreground)
                        .child(count_label),
                ),
        )
        .child(list_body)
}

pub(crate) fn render<T: 'static>(
    repository: &str,
    action: RepositoryAction,
    contents_preview: Option<&[String]>,
    input: &Entity<InputState>,
    cx: &Context<T>,
    on_cancel: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_confirm: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let spec = build_dialog_spec(repository, action, contents_preview.is_some());
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let repo_shared: SharedString = repository.to_string().into();

    let mut body = div().p_5().pb_4().flex().flex_col().gap_3().child(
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
                            .min_w_0()
                            .font_semibold()
                            .text_size(px(14.))
                            .line_height(px(19.))
                            .text_color(theme.foreground)
                            .child(spec.title),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .text_color(theme.muted_foreground)
                            .child(spec.description),
                    )
                    .child(render_reversibility_badge(
                        spec.reversibility,
                        spec.tone,
                        theme,
                    )),
            ),
    );

    if spec.show_preview
        && let Some(items) = contents_preview
    {
        body = body.child(render_contents_preview(items, is_dark, theme));
    }

    body = body.child(
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .text_size(px(11.5))
                    .text_color(theme.muted_foreground)
                    .child("Type")
                    .child(
                        div()
                            .min_w_0()
                            .px_1p5()
                            .py(px(1.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.background)
                            .font_family(theme.mono_font_family.clone())
                            .text_size(px(11.))
                            .text_color(theme.foreground)
                            .child(repo_shared.clone()),
                    )
                    .child("to confirm:"),
            )
            .child(Input::new(input)),
    );

    let host_cancel = cx.entity().clone();
    let host_confirm = cx.entity().clone();
    let cancel_cb: ConfirmClickHandler = Rc::new(move |_window, cx| {
        host_cancel.update(cx, |this, cx| on_cancel(this, cx));
    });
    let confirm_cb: ConfirmClickHandler = Rc::new(move |window, cx| {
        host_confirm.update(cx, |this, cx| on_confirm(this, window, cx));
    });

    let sheet = div()
        .occlude()
        .relative()
        .w(px(DIALOG_WIDTH))
        .max_w_full()
        .rounded(px(metrics::RADIUS_MODAL))
        .border_1()
        .border_color(theme.danger.opacity(0.42))
        .bg(theme.secondary)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(body)
        .child(ConfirmationFooter {
            input: input.clone(),
            repository: repo_shared,
            confirm_label: spec.confirm_label,
            on_cancel: cancel_cb,
            on_confirm: confirm_cb,
        });

    div()
        .occlude()
        .id("repo-action-alert-backdrop")
        .absolute()
        .inset_0()
        .bg(modal_scrim_color(is_dark))
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(animate_sheet_enter("repo-action-alert-sheet", sheet))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_spec_covers_all_destructive_variants_clearly() {
        let delete = build_dialog_spec("wordcraft", RepositoryAction::DeleteFromDisk, false);
        assert_eq!(delete.title, "Delete checkout \"wordcraft\"?");
        assert!(delete.description.contains("stays listed"));
        assert_eq!(delete.tone, ReversibilityTone::Danger);
        assert_eq!(delete.confirm_label, "Delete checkout");
        assert!(!delete.show_preview);

        let remove_and_delete =
            build_dialog_spec("wordcraft", RepositoryAction::RemoveAndDelete, false);
        assert_eq!(remove_and_delete.title, "Remove and delete \"wordcraft\"?");
        assert!(remove_and_delete.description.contains("Stops tracking"));
        assert_eq!(remove_and_delete.tone, ReversibilityTone::Danger);
        assert_eq!(remove_and_delete.confirm_label, "Remove & delete");
        assert!(!remove_and_delete.show_preview);

        let trash = build_dialog_spec("notes-draft", RepositoryAction::DeleteFromDisk, true);
        assert_eq!(trash.title, "Move \"notes-draft\" to Trash?");
        assert!(trash.description.contains("macOS Trash"));
        assert!(trash.reversibility.contains("Recoverable"));
        assert_eq!(trash.tone, ReversibilityTone::Warning);
        assert_eq!(trash.confirm_label, "Move to Trash");
        assert!(trash.show_preview);

        let trash_remove =
            build_dialog_spec("notes-draft", RepositoryAction::RemoveAndDelete, true);
        assert!(trash_remove.description.contains("Removes this repository"));
        assert!(trash_remove.description.contains("macOS Trash"));
        assert!(trash_remove.show_preview);

        let locks = build_dialog_spec("wordcraft", RepositoryAction::RemoveStaleLocks, true);
        assert_eq!(locks.title, "Remove stale Git locks?");
        assert!(locks.description.contains("index.lock"));
        assert!(locks.reversibility.contains("no Git operation"));
        assert_eq!(locks.tone, ReversibilityTone::Warning);
        assert_eq!(locks.confirm_label, "Remove locks");
        assert!(
            !locks.show_preview,
            "stale lock alert must never render folder trash preview"
        );
    }

    #[test]
    fn confirmation_matching_enforces_exact_non_empty_name() {
        assert_eq!(
            classify_confirmation("wordcraft", "wordcraft"),
            MatchState::ExactMatch
        );
        assert_eq!(
            classify_confirmation(" wordcraft", "wordcraft"),
            MatchState::WhitespaceOnlyMismatch
        );
        assert_eq!(
            classify_confirmation("wordcraft ", "wordcraft"),
            MatchState::WhitespaceOnlyMismatch
        );
        assert_eq!(
            classify_confirmation("Wordcraft", "wordcraft"),
            MatchState::Mismatch
        );
        assert_eq!(classify_confirmation("", "wordcraft"), MatchState::Mismatch);
        assert_eq!(classify_confirmation("", ""), MatchState::Mismatch);
    }

    #[test]
    fn preview_entries_bound_height_and_cap_large_lists() {
        let empty = prepare_preview_entries(&[]);
        assert_eq!(empty.total, 0);
        assert!(empty.visible.is_empty());
        assert_eq!(empty.overflow, 0);
        assert_eq!(empty.scroll_height, PREVIEW_MIN_SCROLL_H);

        let small: Vec<String> = vec!["README.md".into(), "assets/".into(), "notes.txt".into()];
        let small_summary = prepare_preview_entries(&small);
        assert_eq!(small_summary.visible.len(), 3);
        assert_eq!(small_summary.overflow, 0);
        assert!(small_summary.scroll_height > PREVIEW_MIN_SCROLL_H);
        assert!(small_summary.scroll_height < PREVIEW_MAX_SCROLL_H);

        let hundred: Vec<String> = (0..120).map(|i| format!("file-{i:03}.txt")).collect();
        let hundred_summary = prepare_preview_entries(&hundred);
        assert_eq!(hundred_summary.total, 120);
        assert_eq!(hundred_summary.visible.len(), 120);
        assert_eq!(hundred_summary.overflow, 0);
        assert_eq!(hundred_summary.scroll_height, PREVIEW_MAX_SCROLL_H);

        let huge: Vec<String> = (0..250).map(|i| format!("file-{i:03}.txt")).collect();
        let huge_summary = prepare_preview_entries(&huge);
        assert_eq!(huge_summary.total, 250);
        assert_eq!(huge_summary.visible.len(), MAX_PREVIEW_ENTRIES);
        assert_eq!(huge_summary.overflow, 50);
        assert_eq!(huge_summary.scroll_height, PREVIEW_MAX_SCROLL_H);
    }
}
