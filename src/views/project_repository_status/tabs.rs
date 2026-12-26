//! Inspector tab strip, action-only notice strip, History table, Details & Languages, and Manage.

use super::types::{
    ActionCb, InspectorSnapshot, InspectorTabCb, LanguageBreakdownState, OpenInEditorCb,
    RepoActionCb, RepoInspectorTab, RepoKeyCb, RepositoryAction, build_language_bar_segments,
    format_age_minutes, is_stale_lock, language_color, status_text,
};
use crate::components::motion_button::Button;
use crate::controllers::job_registry::RepoClonePhase;
use crate::styles::theme::is_dark_theme;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClipboardItem, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, black, div, px, transparent_black, white,
};
use release_desk_git::CloneStatus;

/// Underline tab strip separating History, Details & Languages, and Manage (with isolated Danger Zone).
pub(super) fn render_inspector_tabs(
    active: RepoInspectorTab,
    has_lock_warning: bool,
    cx: &App,
    on_select: InspectorTabCb,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let accent = cx.theme().primary;
    let danger = cx.theme().danger;

    let tabs = [
        (RepoInspectorTab::History, "History", "repo-tab-history"),
        (
            RepoInspectorTab::Details,
            "Details & Languages",
            "repo-tab-details",
        ),
        (RepoInspectorTab::Manage, "Manage", "repo-tab-manage"),
    ];

    let mut bar = div()
        .w_full()
        .px_5()
        .border_b_1()
        .border_color(divider)
        .flex()
        .items_center()
        .gap_5()
        .flex_shrink_0();

    for (tab, label, id) in tabs {
        let is_sel = active == tab;
        let on_sel = on_select.clone();
        let show_dot = tab == RepoInspectorTab::Manage && has_lock_warning;
        bar = bar.child(
            div()
                .id(id)
                .cursor_pointer()
                .py_2()
                .border_b_2()
                .border_color(if is_sel { accent } else { transparent_black() })
                .flex()
                .items_center()
                .gap_1p5()
                .text_size(px(12.))
                .font_medium()
                .whitespace_nowrap()
                .text_color(if is_sel { fg } else { muted })
                .hover(move |s| s.text_color(fg))
                .on_click(move |_, window, cx| on_sel(tab, window, cx))
                .child(label)
                .when(show_dot, |d| {
                    d.child(div().w(px(6.)).h(px(6.)).rounded_full().bg(danger))
                }),
        );
    }

    bar
}

/// Renders a quiet action-only notice banner strictly when user attention is required.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_action_notice(
    repo: &InspectorSnapshot,
    busy: bool,
    editor_id: &str,
    editor_short: &str,
    cx: &App,
    on_remove_incomplete: RepoKeyCb,
    on_retry_clone: RepoKeyCb,
    on_open_in_editor: OpenInEditorCb,
    on_repository_action: RepoActionCb,
) -> Option<AnyElement> {
    if let Some(RepoClonePhase::Failed(err)) = &repo.clone_phase {
        let k = repo.key.clone();
        return Some(
            notice_box(
                cx,
                NoticeTone::Danger,
                "Clone failed",
                err.clone(),
                Some(
                    Button::new("notice-retry-clone")
                        .label("Retry clone")
                        .compact()
                        .outline()
                        .disabled(busy)
                        .on_click(move |_, window, cx| on_retry_clone(k.clone(), window, cx))
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        );
    }

    if is_stale_lock(repo.status.as_ref(), &repo.stale_locks) {
        let detail = if !repo.stale_locks.is_empty() {
            format!(
                "{} — confirm no Git process is running before removing.",
                repo.stale_locks.join(", ")
            )
        } else {
            repo.status
                .as_ref()
                .and_then(|s| s.state.as_ref().ok())
                .and_then(|st| st.message.clone())
                .unwrap_or_else(|| ".git/index.lock is blocking operations.".to_string())
        };
        let k = repo.key.clone();
        return Some(
            notice_box(
                cx,
                NoticeTone::Danger,
                "Stale Git lock blocking operations",
                detail,
                Some(
                    Button::new("notice-remove-locks")
                        .label("Remove lock…")
                        .compact()
                        .danger()
                        .disabled(busy)
                        .on_click(move |_, window, cx| {
                            on_repository_action(
                                k.clone(),
                                RepositoryAction::RemoveStaleLocks,
                                window,
                                cx,
                            )
                        })
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        );
    }

    if let Some(status) = &repo.status {
        match &status.state {
            Err(err) => {
                let k = repo.key.clone();
                return Some(
                    notice_box(
                        cx,
                        NoticeTone::Danger,
                        "Repository check failed",
                        err.clone(),
                        Some(
                            Button::new("notice-rm-incomplete")
                                .label("Remove incomplete…")
                                .compact()
                                .outline()
                                .disabled(busy)
                                .on_click(move |_, window, cx| {
                                    on_remove_incomplete(k.clone(), window, cx)
                                })
                                .into_any_element(),
                        ),
                    )
                    .into_any_element(),
                );
            }
            Ok(state) => match state.status {
                CloneStatus::Dirty | CloneStatus::Diverged | CloneStatus::Detached => {
                    let title = match state.status {
                        CloneStatus::Dirty => match (repo.dirty_tracked, repo.has_untracked) {
                            (Some(true), Some(true)) => "Tracked and untracked local changes",
                            (Some(true), _) => "Uncommitted local changes",
                            (Some(false), Some(true)) => "Untracked local files",
                            _ => "Uncommitted local changes",
                        },
                        CloneStatus::Diverged => "Branches have diverged",
                        _ => "Detached HEAD",
                    };
                    let msg = state
                        .message
                        .clone()
                        .filter(|m| !m.is_empty())
                        .unwrap_or_else(|| "Resolve in Git before pulling updates.".to_string());
                    let action = if repo.present {
                        let open_path = repo.local_path.clone();
                        let open_ed = editor_id.to_string();
                        Some(
                            Button::new("notice-open-editor")
                                .label(format!("Open in {editor_short}"))
                                .compact()
                                .outline()
                                .on_click(move |_, window, cx| {
                                    on_open_in_editor(
                                        open_path.clone(),
                                        open_ed.clone(),
                                        window,
                                        cx,
                                    )
                                })
                                .into_any_element(),
                        )
                    } else {
                        None
                    };
                    return Some(
                        notice_box(cx, NoticeTone::Warning, title, msg, action).into_any_element(),
                    );
                }
                _ => {}
            },
        }
    }

    if repo.stale_index_suspected && repo.present {
        let k = repo.key.clone();
        return Some(
            notice_box(
                cx,
                NoticeTone::Warning,
                "Git index may be stale",
                "Refresh the local index if file status looks outdated.".to_string(),
                Some(
                    Button::new("notice-refresh-index")
                        .label("Refresh index")
                        .compact()
                        .outline()
                        .disabled(busy)
                        .on_click(move |_, window, cx| {
                            on_repository_action(
                                k.clone(),
                                RepositoryAction::RefreshIndex,
                                window,
                                cx,
                            )
                        })
                        .into_any_element(),
                ),
            )
            .into_any_element(),
        );
    }

    None
}

enum NoticeTone {
    Warning,
    Danger,
}

fn notice_box(
    cx: &App,
    tone: NoticeTone,
    title: &'static str,
    detail: String,
    action: Option<AnyElement>,
) -> impl IntoElement {
    let base = match tone {
        NoticeTone::Warning => cx.theme().warning,
        NoticeTone::Danger => cx.theme().danger,
    };
    let mut row = div()
        .w_full()
        .px_3()
        .py_2p5()
        .rounded(px(6.))
        .border_1()
        .border_color(base.opacity(0.35))
        .bg(base.opacity(0.10))
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_3()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(160.))
                .gap_0p5()
                .child(
                    div()
                        .text_size(px(12.))
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(cx.theme().foreground.opacity(0.78))
                        .truncate()
                        .child(detail),
                ),
        );
    if let Some(el) = action {
        row = row.child(el);
    }
    row
}

/// Fixed-column compact Git commit history table with click-to-copy SHA.
pub(super) fn render_history_section(
    repo: &InspectorSnapshot,
    collapsed: bool,
    cx: &App,
    on_toggle_commits: ActionCb,
) -> impl IntoElement {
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
    let fg = cx.theme().foreground;

    let mut card = div()
        .w_full()
        .rounded(px(9.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .flex()
        .flex_col();

    let count_label = if repo.present && !repo.commits.is_empty() {
        format!("{} recent", repo.commits.len())
    } else {
        String::new()
    };

    let header = div()
        .w_full()
        .px_3()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().muted.opacity(0.6))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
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
                .child(div().w(px(74.)).flex_shrink_0().child("COMMIT"))
                .child(div().flex_1().min_w_0().child("MESSAGE"))
                .child(div().w(px(104.)).flex_shrink_0().child("AUTHOR"))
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
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_shrink_0()
                .when(!count_label.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(cx.theme().muted_foreground)
                            .child(count_label),
                    )
                })
                .child(
                    Button::new("toggle-commits-collapse")
                        .label(if collapsed { "Show" } else { "Hide" })
                        .compact()
                        .ghost()
                        .on_click(move |_, window, cx| on_toggle_commits(window, cx)),
                ),
        );

    card = card.child(header);

    if collapsed {
        return card;
    }

    if !repo.present {
        return card.child(
            div()
                .p_4()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child("Clone this repository to inspect local Git history."),
        );
    }

    if repo.commits.is_empty() {
        return card.child(
            div()
                .p_4()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child("No local commits found yet."),
        );
    }

    for (idx, commit) in repo.commits.iter().enumerate() {
        let copy_hash = commit.hash.clone();
        let mut row = div()
            .id(format!("repo-commit-row-{idx}"))
            .w_full()
            .px_3()
            .py(px(7.))
            .flex()
            .items_center()
            .gap_3()
            .text_size(px(12.))
            .hover(move |s| s.bg(hover_bg))
            .child(
                div()
                    .id(format!("repo-commit-sha-{idx}"))
                    .w(px(74.))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .text_size(px(11.))
                    .text_color(cx.theme().muted_foreground)
                    .hover(move |s| s.text_color(fg))
                    .truncate()
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_hash.clone()));
                    })
                    .child(commit.short_hash.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(fg)
                    .truncate()
                    .child(commit.message.clone()),
            )
            .child(
                div()
                    .w(px(104.))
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
        if idx + 1 < repo.commits.len() {
            row = row.border_b_1().border_color(divider);
        }
        card = card.child(row);
    }

    card
}

/// Bounded `660px` Details & Languages card.
pub(super) fn render_details_section(
    repo: &InspectorSnapshot,
    cx: &App,
    on_toggle_languages: RepoKeyCb,
    on_open_in_editor: OpenInEditorCb,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let lang_key = repo.key.clone();
    let reveal_path = repo.local_path.clone();
    let copy_path = repo.local_path.display().to_string();
    let (status_label, status_detail, _) = status_text(repo.status.as_ref());

    let mut diag_parts = vec![status_label.to_string()];
    if let Some(ts) = repo.last_checked_at {
        diag_parts.push(format!("checked {}", format_age_minutes(ts)));
    }
    if let Some(ref sha) = repo.local_sha {
        diag_parts.push(format!("HEAD {}", short_sha(sha)));
    }
    if let Some(ref remote) = repo.remote_sha {
        diag_parts.push(format!("origin {}", short_sha(remote)));
    }

    let mut lang_body = div().flex().flex_col().gap_2();
    if let Some(LanguageBreakdownState::Loaded(usages)) = &repo.language_state {
        let segments = build_language_bar_segments(usages, 6);
        if !segments.is_empty() {
            let mut bar = div()
                .w_full()
                .h(px(6.))
                .rounded_full()
                .overflow_hidden()
                .bg(cx.theme().muted)
                .flex();
            let mut legend = div().flex().flex_wrap().gap_3();
            for (usage, ratio) in segments {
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
                        .child(format!("{} {:.1}%", usage.name, usage.percentage)),
                );
            }
            lang_body = lang_body.child(bar).child(legend);
        }
    } else if let Some(LanguageBreakdownState::Loading) = &repo.language_state {
        lang_body = lang_body.child(
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().muted_foreground)
                .child("Loading language breakdown…"),
        );
    } else if let Some(LanguageBreakdownState::Error(err)) = &repo.language_state {
        lang_body = lang_body.child(
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().danger)
                .child(err.clone()),
        );
    } else if let Some(ref lang) = repo.language {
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
                        .child(if repo.description.is_empty() {
                            "No description provided.".to_string()
                        } else {
                            repo.description.clone()
                        }),
                ),
        )
        .child(
            div()
                .px_3p5()
                .py_3()
                .border_b_1()
                .border_color(divider)
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().text_size(px(12.)).font_semibold().child("Status"))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(cx.theme().foreground.opacity(0.84))
                        .child(diag_parts.join(" · ")),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(cx.theme().muted_foreground)
                        .child(status_detail),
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
                                .child(copy_path.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .gap_1p5()
                        .child(
                            Button::new("repo-copy-path")
                                .label("Copy")
                                .compact()
                                .ghost()
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        copy_path.clone(),
                                    ));
                                }),
                        )
                        .child(
                            Button::new("repo-reveal-finder")
                                .label("Reveal")
                                .compact()
                                .outline()
                                .disabled(!repo.present)
                                .on_click(move |_, window, cx| {
                                    on_open_in_editor(
                                        reveal_path.clone(),
                                        "finder".to_string(),
                                        window,
                                        cx,
                                    )
                                }),
                        ),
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
                                .label(if repo.languages_expanded {
                                    "Hide"
                                } else {
                                    "Analyze"
                                })
                                .compact()
                                .ghost()
                                .on_click(move |_, window, cx| {
                                    on_toggle_languages(lang_key.clone(), window, cx)
                                }),
                        ),
                )
                .child(lang_body),
        )
}

/// Bounded `660px` Manage tab: calm Maintenance card separated from red-bordered Danger Zone.
pub(super) fn render_manage_section(
    repo: &InspectorSnapshot,
    busy: bool,
    cx: &App,
    on_check_selected: RepoKeyCb,
    on_repository_action: RepoActionCb,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let k_check = repo.key.clone();
    let k_refresh = repo.key.clone();
    let k_locks = repo.key.clone();
    let k_remove = repo.key.clone();
    let k_delete = repo.key.clone();
    let k_both = repo.key.clone();
    let on_action_refresh = on_repository_action.clone();
    let on_action_locks = on_repository_action.clone();
    let on_action_rm = on_repository_action.clone();
    let on_action_del = on_repository_action.clone();
    let on_action_both = on_repository_action;

    let maintenance_card = div()
        .w_full()
        .max_w(px(660.))
        .rounded(px(9.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(manage_row(
            "Check remote status",
            "Inspects local state and probes the remote for updates.",
            false,
            Some(divider),
            cx,
            Button::new("manage-check-status")
                .label("Check status")
                .compact()
                .outline()
                .disabled(busy)
                .on_click(move |_, window, cx| on_check_selected(k_check.clone(), window, cx)),
        ))
        .child(manage_row(
            "Refresh Git index",
            "Updates stat cache inside .git/index without changing files.",
            false,
            Some(divider),
            cx,
            Button::new("manage-refresh-index")
                .label("Refresh index")
                .compact()
                .outline()
                .disabled(!repo.present || busy)
                .on_click(move |_, window, cx| {
                    on_action_refresh(
                        k_refresh.clone(),
                        RepositoryAction::RefreshIndex,
                        window,
                        cx,
                    )
                }),
        ))
        .child(manage_row(
            "Remove stale Git locks",
            "Clears .git/index.lock when no Git process is running.",
            false,
            None,
            cx,
            Button::new("manage-rm-locks")
                .label("Remove locks…")
                .compact()
                .outline()
                .disabled(!repo.present || busy)
                .on_click(move |_, window, cx| {
                    on_action_locks(
                        k_locks.clone(),
                        RepositoryAction::RemoveStaleLocks,
                        window,
                        cx,
                    )
                }),
        ));

    let danger_card = div()
        .w_full()
        .max_w(px(660.))
        .rounded(px(9.))
        .border_1()
        .border_color(cx.theme().danger.opacity(0.28))
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(manage_row(
            "Remove from project",
            "Stops tracking. Local files stay untouched on disk.",
            false,
            Some(divider),
            cx,
            Button::new("manage-rm-project")
                .label("Remove")
                .compact()
                .outline()
                .disabled(busy)
                .on_click(move |_, window, cx| {
                    on_action_rm(
                        k_remove.clone(),
                        RepositoryAction::RemoveFromProject,
                        window,
                        cx,
                    )
                }),
        ))
        .child(manage_row(
            "Delete local checkout",
            "Deletes local files; keeps repository listed.",
            false,
            Some(divider),
            cx,
            Button::new("manage-del-disk")
                .label("Delete checkout…")
                .compact()
                .danger()
                .disabled(!repo.present || busy)
                .on_click(move |_, window, cx| {
                    on_action_del(
                        k_delete.clone(),
                        RepositoryAction::DeleteFromDisk,
                        window,
                        cx,
                    )
                }),
        ))
        .child(manage_row(
            "Remove and delete",
            "Stops tracking and permanently deletes folder.",
            true,
            None,
            cx,
            Button::new("manage-rm-and-del")
                .label("Remove & delete…")
                .compact()
                .danger()
                .disabled(busy)
                .on_click(move |_, window, cx| {
                    on_action_both(
                        k_both.clone(),
                        RepositoryAction::RemoveAndDelete,
                        window,
                        cx,
                    )
                }),
        ));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(section_label("Maintenance", cx))
        .child(maintenance_card)
        .child(section_label("Danger Zone", cx))
        .child(danger_card)
}

fn section_label(text: &'static str, cx: &App) -> impl IntoElement {
    div()
        .text_size(px(11.))
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

fn manage_row(
    title: &'static str,
    subtitle: &'static str,
    danger_title: bool,
    bottom_border: Option<gpui_kit::Hsla>,
    cx: &App,
    action: impl IntoElement,
) -> impl IntoElement {
    let mut row = div()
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
                        .text_color(if danger_title {
                            cx.theme().danger
                        } else {
                            cx.theme().foreground
                        })
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(cx.theme().muted_foreground)
                        .child(subtitle),
                ),
        )
        .child(action);
    if let Some(color) = bottom_border {
        row = row.border_b_1().border_color(color);
    }
    row
}

fn short_sha(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}
