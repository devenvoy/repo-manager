//! Floating pull queue snackbar and queue detail dialog.

use crate::components::badge::{PillVariant, status_pill, tabular_nums};
use crate::components::icons::close_icon;
use crate::components::motion_button::Button;
use crate::git_update_queue::{GitUpdateJob, GitUpdateStatus};
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, black, deferred, div, point,
    px, white,
};
use std::sync::atomic::Ordering;

/// Stage name during which a fast-forward merge is mutating the working tree.
pub(super) const APPLYING_FAST_FORWARD: &str = "Applying fast-forward";

/// Maximum characters rendered for a single error message inside queue cards.
const MAX_ERROR_CHARS: usize = 320;

pub(crate) struct GitUpdateQueueProps<'a> {
    pub queue: &'a [GitUpdateJob],
    pub open: bool,
    pub scroll_handle: &'a ScrollHandle,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct GitJobCounts {
    pub running: usize,
    pub queued: usize,
    pub complete: usize,
    pub skipped: usize,
    pub failed: usize,
    pub cancelled: usize,
}

impl GitJobCounts {
    pub(super) fn from_jobs(jobs: &[GitUpdateJob]) -> Self {
        let mut counts = Self::default();
        for job in jobs {
            match &job.status {
                GitUpdateStatus::Queued => counts.queued += 1,
                GitUpdateStatus::Running(_) => counts.running += 1,
                GitUpdateStatus::Complete(_) => counts.complete += 1,
                GitUpdateStatus::Skipped(_) => counts.skipped += 1,
                GitUpdateStatus::Failed(_) => counts.failed += 1,
                GitUpdateStatus::Cancelled => counts.cancelled += 1,
            }
        }
        counts
    }

    pub(super) fn active(self) -> usize {
        self.running + self.queued
    }

    pub(super) fn finished(self) -> usize {
        self.complete + self.skipped + self.failed + self.cancelled
    }

    pub(super) fn total(self) -> usize {
        self.active() + self.finished()
    }
}

pub(super) struct GitJobPresentation {
    pub pill_label: &'static str,
    pub pill_variant: PillVariant,
    pub show_check: bool,
    pub detail: String,
    pub is_failed: bool,
    pub is_spinning: bool,
    pub is_cancelling: bool,
    pub is_cancellable: bool,
}

pub(super) fn is_applying_fast_forward(status: &GitUpdateStatus) -> bool {
    matches!(status, GitUpdateStatus::Running(stage) if stage == APPLYING_FAST_FORWARD)
}

pub(super) fn is_git_job_cancelling(job: &GitUpdateJob) -> bool {
    matches!(job.status, GitUpdateStatus::Running(_))
        && !is_applying_fast_forward(&job.status)
        && job.cancel.load(Ordering::Acquire)
}

pub(super) fn is_git_job_cancellable(job: &GitUpdateJob) -> bool {
    job.status.is_active() && !is_applying_fast_forward(&job.status)
}

/// Collapses excessive whitespace/newlines and caps runaway error strings for compact cards.
pub(super) fn format_error_detail(raw: &str) -> String {
    let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return "Unknown error".to_string();
    }
    let mut chars = normalized.chars();
    let prefix: String = chars.by_ref().take(MAX_ERROR_CHARS).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

/// Track background with reliable contrast on both Carbon Dark and Soft Warm Stone Light.
pub(super) fn progress_track_color(is_dark: bool) -> Hsla {
    if is_dark {
        white().opacity(0.10)
    } else {
        black().opacity(0.10)
    }
}

fn clean_skipped_message(message: &str) -> String {
    let trimmed = message.trim();
    if let Some(rest) = trimmed.strip_prefix("Skipped (")
        && let Some(inner) = rest.strip_suffix(')')
    {
        return inner.to_string();
    }
    if let Some(rest) = trimmed.strip_prefix("Skipped · ") {
        return rest.to_string();
    }
    trimmed.to_string()
}

pub(super) fn classify_git_job(job: &GitUpdateJob) -> GitJobPresentation {
    let cancelling = is_git_job_cancelling(job);
    let cancellable = is_git_job_cancellable(job);
    match &job.status {
        GitUpdateStatus::Queued => GitJobPresentation {
            pill_label: "Queued",
            pill_variant: PillVariant::Neutral,
            show_check: false,
            detail: "Waiting in queue…".to_string(),
            is_failed: false,
            is_spinning: false,
            is_cancelling: false,
            is_cancellable: cancellable,
        },
        GitUpdateStatus::Running(_) if cancelling => GitJobPresentation {
            pill_label: "Stopping…",
            pill_variant: PillVariant::Neutral,
            show_check: false,
            detail: "Stopping after current step…".to_string(),
            is_failed: false,
            is_spinning: true,
            is_cancelling: true,
            is_cancellable: true,
        },
        GitUpdateStatus::Running(stage) => {
            let detail = if stage == APPLYING_FAST_FORWARD {
                "Applying fast-forward · finishing".to_string()
            } else {
                stage.clone()
            };
            GitJobPresentation {
                pill_label: "Running",
                pill_variant: PillVariant::Warning,
                show_check: false,
                detail,
                is_failed: false,
                is_spinning: true,
                is_cancelling: false,
                is_cancellable: cancellable,
            }
        }
        GitUpdateStatus::Complete(msg) => GitJobPresentation {
            pill_label: "Done",
            pill_variant: PillVariant::Success,
            show_check: true,
            detail: msg.clone(),
            is_failed: false,
            is_spinning: false,
            is_cancelling: false,
            is_cancellable: false,
        },
        GitUpdateStatus::Skipped(msg) => GitJobPresentation {
            pill_label: "Skipped",
            pill_variant: PillVariant::Neutral,
            show_check: false,
            detail: clean_skipped_message(msg),
            is_failed: false,
            is_spinning: false,
            is_cancelling: false,
            is_cancellable: false,
        },
        GitUpdateStatus::Failed(err) => GitJobPresentation {
            pill_label: "Failed",
            pill_variant: PillVariant::Danger,
            show_check: false,
            detail: format_error_detail(err),
            is_failed: true,
            is_spinning: false,
            is_cancelling: false,
            is_cancellable: false,
        },
        GitUpdateStatus::Cancelled => GitJobPresentation {
            pill_label: "Cancelled",
            pill_variant: PillVariant::Neutral,
            show_check: false,
            detail: "Cancelled by user".to_string(),
            is_failed: false,
            is_spinning: false,
            is_cancelling: false,
            is_cancellable: false,
        },
    }
}

fn format_git_snackbar_label(counts: GitJobCounts) -> String {
    let total = counts.total();
    let finished = counts.finished();
    if counts.active() > 0 {
        let mut parts = Vec::with_capacity(3);
        if counts.running > 0 {
            parts.push(format!("{} running", counts.running));
        }
        if counts.queued > 0 {
            parts.push(format!("{} queued", counts.queued));
        }
        parts.push(format!("{finished}/{total} done"));
        format!("Git updates · {}", parts.join(" · "))
    } else if counts.failed > 0 {
        format!(
            "Updates finished · {} failed · {finished}/{total}",
            counts.failed
        )
    } else {
        format!("Updates finished · {finished}/{total}")
    }
}

fn format_git_summary(counts: GitJobCounts) -> String {
    if counts.total() == 0 {
        return "Queue is empty".to_string();
    }
    let mut parts = Vec::with_capacity(6);
    if counts.running > 0 {
        parts.push(format!("{} running", counts.running));
    }
    if counts.queued > 0 {
        parts.push(format!("{} queued", counts.queued));
    }
    if counts.complete > 0 {
        parts.push(format!("{} done", counts.complete));
    }
    if counts.skipped > 0 {
        parts.push(format!("{} skipped", counts.skipped));
    }
    if counts.failed > 0 {
        parts.push(format!("{} failed", counts.failed));
    }
    if counts.cancelled > 0 {
        parts.push(format!("{} cancelled", counts.cancelled));
    }
    parts.join(" · ")
}

pub(crate) fn render<T: 'static>(
    props: GitUpdateQueueProps<'_>,
    window: &Window,
    cx: &Context<T>,
    on_toggle: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_cancel: impl Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    on_cancel_all: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_clear_completed: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let GitUpdateQueueProps {
        queue,
        open,
        scroll_handle,
    } = props;
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.09)
    };
    let counts = GitJobCounts::from_jobs(queue);
    let total = counts.total();
    let finished = counts.finished();
    let cancellable_remaining = queue
        .iter()
        .filter(|job| is_git_job_cancellable(job) && !is_git_job_cancelling(job))
        .count();
    let ratio = if total == 0 {
        0.0
    } else {
        (finished as f32 / total as f32).clamp(0.0, 1.0)
    };

    // Lift the snackbar above the 36px Repositories footer bar (`Auto-fetch / Pull / Check`).
    let mut root = div()
        .absolute()
        .bottom(px(52.))
        .right(px(20.))
        .flex()
        .flex_col()
        .items_end()
        .gap_2();
    if total > 0 && !open {
        let mut snackbar = Button::new("git-update-queue-snackbar")
            .label(format_git_snackbar_label(counts))
            .compact();
        snackbar = if counts.active() > 0 {
            snackbar.primary()
        } else {
            snackbar.outline()
        };
        root = root.child(
            div()
                .font_features(tabular_nums())
                .shadow_md()
                .rounded(px(metrics::RADIUS_CONTROL))
                .child(snackbar.on_click(cx.listener(move |this, _, _, cx| on_toggle(this, cx)))),
        );
    }

    if open {
        let viewport = window.viewport_size();
        let max_dialog_h = (viewport.height - px(32.)).min(px(560.)).max(px(220.));
        // Header (40px) + summary/progress block (~56px) + viewport padding/slack.
        let reserved_chrome = px(152.);
        let available_list_h = (max_dialog_h - reserved_chrome).max(px(80.));

        let mut rows = div()
            .id("git-update-queue-rows")
            .w_full()
            .max_h(available_list_h)
            .flex()
            .flex_col()
            .gap_2()
            .pb_2()
            .overflow_y_scroll()
            .track_scroll(scroll_handle);

        if queue.is_empty() {
            rows = rows.child(
                div()
                    .w_full()
                    .py_8()
                    .px_4()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_medium()
                            .text_color(cx.theme().foreground)
                            .child("No repository updates"),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(cx.theme().muted_foreground)
                            .child("Queued and completed pulls appear here."),
                    ),
            );
        } else {
            for job in queue {
                let key = job.key.clone();
                let info = classify_git_job(job);
                let mut detail_row = div().w_full().min_w_0().flex().items_center().gap_1p5();
                if info.is_spinning {
                    detail_row = detail_row
                        .child(Spinner::new().xsmall().color(cx.theme().muted_foreground));
                }
                detail_row = detail_row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(11.))
                        .text_color(if info.is_failed {
                            cx.theme().danger
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(info.detail),
                );

                let row = div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .rounded(px(metrics::RADIUS_CARD))
                    .border_1()
                    .border_color(if info.is_failed {
                        cx.theme().danger.opacity(0.32)
                    } else {
                        cx.theme().border
                    })
                    .bg(cx.theme().background)
                    .px_3()
                    .py_2p5()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_semibold()
                                    .text_size(px(12.5))
                                    .text_color(cx.theme().foreground)
                                    .truncate()
                                    .child(job.repository.clone()),
                            )
                            .child(if info.is_cancellable {
                                Button::new(format!("cancel-git-update-{}", job.key))
                                    .label(if info.is_cancelling {
                                        "Stopping…"
                                    } else {
                                        "Cancel"
                                    })
                                    .compact()
                                    .outline()
                                    .disabled(info.is_cancelling)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        on_cancel(key.clone(), this, cx)
                                    }))
                                    .into_any_element()
                            } else {
                                status_pill(
                                    info.pill_label,
                                    info.pill_variant,
                                    info.show_check,
                                    cx.theme(),
                                )
                                .into_any_element()
                            }),
                    )
                    .child(detail_row);
                rows = rows.child(row);
            }
        }

        let mut summary_row = div()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(11.5))
                    .font_features(tabular_nums())
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(format_git_summary(counts)),
            );
        if cancellable_remaining > 0 || finished > 0 {
            let mut actions = div().flex().items_center().gap_1p5().flex_shrink_0();
            if finished > 0 {
                actions = actions.child(
                    Button::new("clear-completed-git-updates")
                        .label("Clear completed")
                        .compact()
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| on_clear_completed(this, cx))),
                );
            }
            if cancellable_remaining > 0 {
                actions = actions.child(
                    Button::new("cancel-all-git-updates")
                        .label("Cancel remaining")
                        .compact()
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| on_cancel_all(this, cx))),
                );
            }
            summary_row = summary_row.child(actions);
        }

        let mut dialog_body = div()
            .px_4()
            .pt_3()
            .pb_2()
            .border_b_1()
            .border_color(divider)
            .flex()
            .flex_col()
            .gap_2()
            .child(summary_row);
        if total > 0 {
            dialog_body = dialog_body.child(
                div()
                    .h(px(4.))
                    .w_full()
                    .rounded_full()
                    .overflow_hidden()
                    .bg(progress_track_color(is_dark))
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .bg(cx.theme().primary)
                            .w(gpui_kit::relative(ratio)),
                    ),
            );
        }

        root = root.child(
            deferred(
                anchored()
                    .position(point(px(0.), px(0.)))
                    .snap_to_window()
                    .child(
                        div()
                            .id("git-update-queue-backdrop")
                            .debug_selector(|| "git-update-queue-backdrop".into())
                            .occlude()
                            .absolute()
                            .top_0()
                            .left_0()
                            .w(viewport.width)
                            .h(viewport.height)
                            .p_4()
                            .bg(modal_scrim_color(is_dark))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, _, cx| on_toggle(this, cx)))
                            .child(
                                div()
                                    .id("git-update-queue-dialog")
                                    .debug_selector(|| "git-update-queue-dialog".into())
                                    .occlude()
                                    .w_full()
                                    .max_w(px(520.))
                                    .max_h(max_dialog_h)
                                    .overflow_hidden()
                                    .flex()
                                    .flex_col()
                                    .rounded(px(metrics::RADIUS_MODAL))
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .bg(cx.theme().secondary)
                                    .shadow_lg()
                                    .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                                    .on_click(|_, _, cx| cx.stop_propagation())
                                    .child(
                                        div()
                                            .h(px(40.))
                                            .px_4()
                                            .border_b_1()
                                            .border_color(divider)
                                            .bg(cx.theme().muted)
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .text_size(px(12.5))
                                                            .font_semibold()
                                                            .text_color(cx.theme().foreground)
                                                            .child("Repository update queue"),
                                                    )
                                                    .when_some(
                                                        (total > 0).then(|| {
                                                            format!(
                                                                "{total} {}",
                                                                if total == 1 {
                                                                    "repo"
                                                                } else {
                                                                    "repos"
                                                                }
                                                            )
                                                        }),
                                                        |el, count_label| {
                                                            el.child(
                                                                div()
                                                                    .text_size(px(11.))
                                                                    .font_features(tabular_nums())
                                                                    .text_color(
                                                                        cx.theme().muted_foreground,
                                                                    )
                                                                    .child(count_label),
                                                            )
                                                        },
                                                    ),
                                            )
                                            .child(
                                                Button::new("close-git-update-queue")
                                                    .icon(close_icon().w(px(12.)).h(px(12.)))
                                                    .compact()
                                                    .ghost()
                                                    .tooltip("Close queue")
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| on_toggle(this, cx),
                                                    )),
                                            ),
                                    )
                                    .child(dialog_body)
                                    .child(
                                        div()
                                            .relative()
                                            .w_full()
                                            .min_h(px(64.))
                                            .max_h(available_list_h)
                                            .p_3()
                                            .flex()
                                            .flex_col()
                                            .min_h_0()
                                            .debug_selector(|| {
                                                "git-update-queue-rows-viewport".into()
                                            })
                                            .child(rows)
                                            .vertical_scrollbar(scroll_handle),
                                    ),
                            ),
                    ),
            )
            .priority(100),
        );
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::AtomicBool};

    fn make_job(key: &str, status: GitUpdateStatus, cancelled_flag: bool) -> GitUpdateJob {
        GitUpdateJob {
            key: key.to_string(),
            repository: format!("repo-{key}"),
            status,
            cancel: Arc::new(AtomicBool::new(cancelled_flag)),
        }
    }

    #[test]
    fn counts_and_labels_reflect_mixed_states_honestly() {
        let empty = GitJobCounts::default();
        assert_eq!(format_git_summary(empty), "Queue is empty");

        let mixed = vec![
            make_job("1", GitUpdateStatus::Running("Fetching".into()), false),
            make_job("2", GitUpdateStatus::Queued, false),
            make_job("3", GitUpdateStatus::Complete("Updated".into()), false),
            make_job("4", GitUpdateStatus::Failed("locked".into()), false),
        ];
        let counts = GitJobCounts::from_jobs(&mixed);
        assert_eq!(counts.active(), 2);
        assert_eq!(counts.finished(), 2);
        assert_eq!(
            format_git_snackbar_label(counts),
            "Git updates · 1 running · 1 queued · 2/4 done"
        );
        assert_eq!(
            format_git_summary(counts),
            "1 running · 1 queued · 1 done · 1 failed"
        );

        let done_with_failure = GitJobCounts {
            complete: 2,
            failed: 1,
            ..Default::default()
        };
        assert_eq!(
            format_git_snackbar_label(done_with_failure),
            "Updates finished · 1 failed · 3/3"
        );
    }

    #[test]
    fn classify_handles_cancelling_fast_forward_skipped_and_long_errors() {
        let stopping = make_job("1", GitUpdateStatus::Running("Fetching".into()), true);
        let stopping_ui = classify_git_job(&stopping);
        assert_eq!(stopping_ui.pill_label, "Stopping…");
        assert!(stopping_ui.is_cancelling);
        assert!(stopping_ui.is_spinning);

        let ff = make_job(
            "2",
            GitUpdateStatus::Running(APPLYING_FAST_FORWARD.into()),
            true,
        );
        let ff_ui = classify_git_job(&ff);
        assert_eq!(ff_ui.pill_label, "Running");
        assert!(!ff_ui.is_cancellable);
        assert!(!ff_ui.is_cancelling);

        let skipped = make_job(
            "3",
            GitUpdateStatus::Skipped("Skipped (Dirty)".into()),
            false,
        );
        assert_eq!(classify_git_job(&skipped).detail, "Dirty");

        let huge_error = format!("err:\n\t{}\n", "x".repeat(400));
        let formatted = format_error_detail(&huge_error);
        assert!(formatted.ends_with('…'));
        assert!(!formatted.contains('\n'));
        assert!(formatted.chars().count() <= MAX_ERROR_CHARS + 1);
        assert_eq!(format_error_detail("   \n  "), "Unknown error");
    }
}
