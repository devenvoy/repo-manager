//! Inspector body: action-only notice strip, compact History commit table, Details & Languages, and Manage danger zone.

use super::types::{LanguageBreakdownState, RepositoryAction, language_color};
use crate::components::motion_button::Button;
use crate::repository_git::{GitCommit, RepositoryStatus};
use crate::styles::theme::is_dark_theme;
use crate::workspace_sources::RepoKey;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::{
    AnyElement, Context, IntoElement, ParentElement as _, Styled as _, Window, black, div, px,
    white,
};
use release_desk_git::CloneStatus;
use std::path::PathBuf;

/// Renders a quiet action-only notice banner strictly when user attention is required.
pub(super) fn render_action_notice<
    T: 'static,
    FRemoveIncomplete: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FRepositoryAction: Fn(RepoKey, RepositoryAction, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
>(
    key: &RepoKey,
    status: Option<&RepositoryStatus>,
    busy: bool,
    cx: &Context<T>,
    on_remove_incomplete: FRemoveIncomplete,
    on_repository_action: FRepositoryAction,
) -> Option<AnyElement> {
    let status = status?;
    match &status.state {
        Err(err) => Some(
            div()
                .w_full()
                .px_3()
                .py_2p5()
                .rounded(px(6.))
                .border_1()
                .border_color(cx.theme().danger.opacity(0.35))
                .bg(cx.theme().danger.opacity(0.10))
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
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
                                .text_color(cx.theme().foreground)
                                .child("Repository check failed"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(cx.theme().foreground.opacity(0.82))
                                .truncate()
                                .child(err.clone()),
                        ),
                )
                .child({
                    let k = key.clone();
                    Button::new("notice-rm-incomplete")
                        .label("Remove incomplete…")
                        .outline()
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_remove_incomplete(k.clone(), this, window, cx)
                        }))
                })
                .into_any_element(),
        ),
        Ok(state) => {
            let msg = state.message.as_deref().unwrap_or("");
            let is_lock = msg.to_ascii_lowercase().contains("lock");
            match state.status {
                CloneStatus::Error if is_lock => Some(
                    div()
                        .w_full()
                        .px_3()
                        .py_2p5()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(cx.theme().danger.opacity(0.35))
                        .bg(cx.theme().danger.opacity(0.10))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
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
                                        .child("Stale Git lock blocking operations"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(msg.to_string()),
                                ),
                        )
                        .child({
                            let k = key.clone();
                            Button::new("notice-remove-locks")
                                .label("Remove lock…")
                                .danger()
                                .disabled(busy)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_repository_action(
                                        k.clone(),
                                        RepositoryAction::RemoveStaleLocks,
                                        this,
                                        window,
                                        cx,
                                    )
                                }))
                        })
                        .into_any_element(),
                ),
                CloneStatus::Dirty | CloneStatus::Diverged | CloneStatus::Detached => Some(
                    div()
                        .w_full()
                        .px_3()
                        .py_2p5()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(cx.theme().warning.opacity(0.35))
                        .bg(cx.theme().warning.opacity(0.10))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(div().text_size(px(12.)).font_semibold().child(
                                    match state.status {
                                        CloneStatus::Dirty => "Uncommitted local changes",
                                        CloneStatus::Diverged => "Branches have diverged",
                                        _ => "Detached HEAD",
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(if msg.is_empty() {
                                            "Resolve in Git before pulling updates.".to_string()
                                        } else {
                                            msg.to_string()
                                        }),
                                ),
                        )
                        .into_any_element(),
                ),
                _ => None,
            }
        }
    }
}

/// Fixed-column compact Git commit history table.
pub(super) fn render_history_section<
    T: 'static,
    FToggleCommits: Fn(&mut T, &mut Context<T>) + Copy + 'static,
>(
    commits: &[GitCommit],
    present: bool,
    collapsed: bool,
    cx: &Context<T>,
    on_toggle_commits: FToggleCommits,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };

    let mut card = div()
        .w_full()
        .rounded(px(9.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .flex()
        .flex_col();

    let header = div()
        .w_full()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().muted)
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .flex_1()
                .min_w_0()
                .text_size(px(10.5))
                .font_semibold()
                .text_color(cx.theme().muted_foreground)
                .child(div().w(px(72.)).flex_shrink_0().child("COMMIT"))
                .child(div().flex_1().min_w_0().child("MESSAGE"))
                .child(div().w(px(108.)).flex_shrink_0().child("AUTHOR"))
                .child(
                    div()
                        .w(px(78.))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .child("DATE"),
                ),
        )
        .child(
            Button::new("toggle-commits-collapse")
                .label(if collapsed { "Show" } else { "Hide" })
                .ghost()
                .on_click(cx.listener(move |this, _, _, cx| on_toggle_commits(this, cx))),
        );

    card = card.child(header);

    if collapsed {
        return card;
    }

    if !present {
        return card.child(
            div()
                .p_4()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child("Clone this repository to inspect local Git history."),
        );
    }

    if commits.is_empty() {
        return card.child(
            div()
                .p_4()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child("No local commits found yet."),
        );
    }

    for (idx, commit) in commits.iter().enumerate() {
        let mut row = div()
            .w_full()
            .px_3()
            .py(px(7.))
            .flex()
            .items_center()
            .gap_3()
            .text_size(px(12.))
            .child(
                div()
                    .w(px(72.))
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(commit.short_hash.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(cx.theme().foreground)
                    .truncate()
                    .child(commit.message.clone()),
            )
            .child(
                div()
                    .w(px(108.))
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(commit.author_name.clone()),
            )
            .child(
                div()
                    .w(px(78.))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(11.))
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(commit.date.clone()),
            );
        if idx + 1 < commits.len() {
            row = row.border_b_1().border_color(divider);
        }
        card = card.child(row);
    }

    card
}

/// Bounded `660px` Details & Languages card.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_details_section<
    T: 'static,
    FToggleLanguages: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FOpenInEditor: Fn(PathBuf, String, &mut T, &mut Context<T>) + Copy + 'static,
>(
    key: &RepoKey,
    description: &str,
    local_path: PathBuf,
    present: bool,
    primary_language: Option<&str>,
    languages_expanded: bool,
    language_state: Option<&LanguageBreakdownState>,
    cx: &Context<T>,
    on_toggle_languages: FToggleLanguages,
    on_open_in_editor: FOpenInEditor,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let lang_key = key.clone();
    let reveal_path = local_path.clone();

    let mut lang_body = div().flex().flex_col().gap_2();
    if let Some(LanguageBreakdownState::Loaded(usages)) = language_state {
        if !usages.is_empty() {
            let mut bar = div()
                .w_full()
                .h(px(6.))
                .rounded_full()
                .overflow_hidden()
                .bg(cx.theme().muted)
                .flex()
                .gap(px(1.));
            let mut legend = div().flex().flex_wrap().gap_3();
            for usage in usages.iter().take(6) {
                let pct = usage.percentage;
                let ratio = (pct as f32 / 100.0).clamp(0.02, 1.0);
                let col = language_color(&usage.name);
                bar = bar.child(div().h_full().w(gpui_kit::relative(ratio)).bg(col));
                legend = legend.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .text_size(px(11.5))
                        .text_color(cx.theme().foreground.opacity(0.84))
                        .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(col))
                        .child(format!("{} {:.1}%", usage.name, pct)),
                );
            }
            lang_body = lang_body.child(bar).child(legend);
        }
    } else if let Some(LanguageBreakdownState::Loading) = language_state {
        lang_body = lang_body.child(
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().muted_foreground)
                .child("Loading language breakdown…"),
        );
    } else if let Some(LanguageBreakdownState::Error(err)) = language_state {
        lang_body = lang_body.child(
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().danger)
                .child(err.clone()),
        );
    } else if let Some(lang) = primary_language {
        lang_body = lang_body.child(
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().muted_foreground)
                .child(format!("Primary language: {lang}")),
        );
    }

    div()
        .w_full()
        .max_w(px(660.))
        .rounded(px(9.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px_3p5()
                .py_3()
                .border_b_1()
                .border_color(divider)
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_size(px(12.))
                        .font_semibold()
                        .child("Description"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            if description.is_empty() {
                                "No description provided."
                            } else {
                                description
                            }
                            .to_string(),
                        ),
                ),
        )
        .child(
            div()
                .px_3p5()
                .py_3()
                .border_b_1()
                .border_color(divider)
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(div().text_size(px(12.)).font_semibold().child("Local Path"))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(local_path.display().to_string()),
                        ),
                )
                .child(
                    Button::new("repo-reveal-finder")
                        .label("Reveal")
                        .outline()
                        .disabled(!present)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_open_in_editor(reveal_path.clone(), "finder".to_string(), this, cx)
                        })),
                ),
        )
        .child(
            div()
                .px_3p5()
                .py_3()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_size(px(12.)).font_semibold().child("Languages"))
                        .child(
                            Button::new("repo-load-languages")
                                .label(if languages_expanded {
                                    "Hide"
                                } else {
                                    "Analyze"
                                })
                                .ghost()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_toggle_languages(lang_key.clone(), this, window, cx)
                                })),
                        ),
                )
                .child(lang_body),
        )
}

/// Bounded `660px` isolated Danger Zone / Manage card.
pub(super) fn render_manage_section<
    T: 'static,
    FRepositoryAction: Fn(RepoKey, RepositoryAction, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
>(
    key: &RepoKey,
    present: bool,
    busy: bool,
    cx: &Context<T>,
    on_repository_action: FRepositoryAction,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let k_remove = key.clone();
    let k_delete = key.clone();
    let k_both = key.clone();
    let k_locks = key.clone();

    div()
        .w_full()
        .max_w(px(660.))
        .rounded(px(9.))
        .border_1()
        .border_color(cx.theme().danger.opacity(0.28))
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .px_3p5()
                .py_3()
                .border_b_1()
                .border_color(divider)
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_semibold()
                                .child("Remove stale Git locks"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(cx.theme().muted_foreground)
                                .child("Clears .git/index.lock when no Git process is running."),
                        ),
                )
                .child(
                    Button::new("manage-rm-locks")
                        .label("Remove locks…")
                        .outline()
                        .disabled(!present || busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_repository_action(
                                k_locks.clone(),
                                RepositoryAction::RemoveStaleLocks,
                                this,
                                window,
                                cx,
                            )
                        })),
                ),
        )
        .child(
            div()
                .px_3p5()
                .py_3()
                .border_b_1()
                .border_color(divider)
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_semibold()
                                .child("Remove from project"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(cx.theme().muted_foreground)
                                .child("Stops tracking. Local files stay untouched on disk."),
                        ),
                )
                .child(
                    Button::new("manage-rm-project")
                        .label("Remove")
                        .outline()
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_repository_action(
                                k_remove.clone(),
                                RepositoryAction::RemoveFromProject,
                                this,
                                window,
                                cx,
                            )
                        })),
                ),
        )
        .child(
            div()
                .px_3p5()
                .py_3()
                .border_b_1()
                .border_color(divider)
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_semibold()
                                .child("Delete local checkout"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(cx.theme().muted_foreground)
                                .child("Deletes local files; keeps repository listed."),
                        ),
                )
                .child(
                    Button::new("manage-del-disk")
                        .label("Delete checkout…")
                        .danger()
                        .disabled(!present || busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_repository_action(
                                k_delete.clone(),
                                RepositoryAction::DeleteFromDisk,
                                this,
                                window,
                                cx,
                            )
                        })),
                ),
        )
        .child(
            div()
                .px_3p5()
                .py_3()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_semibold()
                                .text_color(cx.theme().danger)
                                .child("Remove and delete"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(cx.theme().muted_foreground)
                                .child("Stops tracking and permanently deletes folder."),
                        ),
                )
                .child(
                    Button::new("manage-rm-and-del")
                        .label("Remove & delete…")
                        .danger()
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_repository_action(
                                k_both.clone(),
                                RepositoryAction::RemoveAndDelete,
                                this,
                                window,
                                cx,
                            )
                        })),
                ),
        )
}
