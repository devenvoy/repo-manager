//! Unified modeless Activity / Transfers utility panel (`360px`, zero dimming scrim).
//!
//! Combines `Git Updates` and `Downloads` into one floating tool window matching
//! `docs/redesign-app.html` so the user keeps working underneath.

use super::git_update_queue::{
    GitJobCounts, classify_git_job, format_error_detail, progress_track_color,
};
use crate::components::badge::{PillVariant, status_pill, tabular_nums};
use crate::components::icons::{close_icon, download_icon, refresh_icon};
use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::git_update_queue::GitUpdateJob;
use crate::menu::shortcuts;
use crate::release_queue::{DownloadJob, DownloadStatus};
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, metrics};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, black, div, px, white,
};

/// Active tab inside the unified Activity utility panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivityTab {
    #[default]
    GitUpdates,
    Downloads,
}

pub(crate) struct ActivityPanelProps<'a> {
    pub tab: ActivityTab,
    pub git_jobs: &'a [GitUpdateJob],
    pub download_jobs: &'a [DownloadJob],
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct DownloadCounts {
    running: usize,
    queued: usize,
    complete: usize,
    failed: usize,
    cancelled: usize,
}

impl DownloadCounts {
    fn from_jobs(jobs: &[DownloadJob]) -> Self {
        let mut counts = Self::default();
        for job in jobs {
            match &job.status {
                DownloadStatus::Queued => counts.queued += 1,
                DownloadStatus::Downloading | DownloadStatus::Cancelling => counts.running += 1,
                DownloadStatus::Complete => counts.complete += 1,
                DownloadStatus::Failed(_) => counts.failed += 1,
                DownloadStatus::Cancelled => counts.cancelled += 1,
            }
        }
        counts
    }

    fn active(self) -> usize {
        self.running + self.queued
    }

    fn finished(self) -> usize {
        self.complete + self.failed + self.cancelled
    }
}

fn fmt_bytes(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1_000_000_000.0)
    } else if bytes >= 1_000_000 {
        format!("{} MB", bytes / 1_000_000)
    } else if bytes >= 1_000 {
        format!("{} KB", bytes / 1_000)
    } else {
        format!("{bytes} B")
    }
}

fn format_panel_title(running: usize, queued: usize) -> String {
    if running > 0 && queued > 0 {
        format!("Activity · {running} running · {queued} queued")
    } else if running > 0 {
        format!("Activity · {running} running")
    } else if queued > 0 {
        format!("Activity · {queued} queued")
    } else {
        "Activity".to_string()
    }
}

fn format_tab_label(base: &str, active: usize) -> String {
    if active > 0 {
        format!("{base} · {active}")
    } else {
        base.to_string()
    }
}

fn format_footer_summary(running: usize, queued: usize, failed: usize, finished: usize) -> String {
    let mut parts = Vec::with_capacity(3);
    if running > 0 {
        parts.push(format!("{running} active"));
    }
    if queued > 0 {
        parts.push(format!("{queued} queued"));
    }
    if failed > 0 {
        parts.push(format!("{failed} failed"));
    }
    if !parts.is_empty() {
        parts.join(" · ")
    } else if finished > 0 {
        format!(
            "{finished} finished {}",
            if finished == 1 { "job" } else { "jobs" }
        )
    } else {
        "All quiet".to_string()
    }
}

fn format_download_status_text(job: &DownloadJob) -> String {
    match &job.status {
        DownloadStatus::Queued => "Waiting in queue…".to_string(),
        DownloadStatus::Downloading => {
            let total_text = job
                .total
                .filter(|t| *t > 0)
                .map_or("Unknown size".to_string(), fmt_bytes);
            match job.progress() {
                Some(p) => format!(
                    "{}% · {} / {total_text}",
                    (p * 100.0).round() as u32,
                    fmt_bytes(job.received)
                ),
                None => format!("Downloading · {} / {total_text}", fmt_bytes(job.received)),
            }
        }
        DownloadStatus::Cancelling => "Stopping download…".to_string(),
        DownloadStatus::Complete => {
            let size = job.total.filter(|t| *t > 0).unwrap_or(job.received);
            format!("Saved · {}", fmt_bytes(size))
        }
        DownloadStatus::Failed(err) => format_error_detail(err),
        DownloadStatus::Cancelled => "Cancelled by user".to_string(),
    }
}

fn render_empty_state(
    icon: impl IntoElement,
    title: &'static str,
    subtitle: &'static str,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    div()
        .w_full()
        .py_8()
        .px_4()
        .flex()
        .flex_col()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .w(px(30.))
                .h(px(30.))
                .rounded_full()
                .bg(theme.muted)
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme.muted_foreground)
                .child(icon),
        )
        .child(
            div()
                .text_size(px(12.))
                .font_medium()
                .text_color(theme.foreground)
                .child(title),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .child(subtitle),
        )
}

pub(crate) fn render_activity_panel<T: 'static>(
    props: ActivityPanelProps<'_>,
    cx: &Context<T>,
    on_tab: impl Fn(ActivityTab, &mut T, &mut Context<T>) + Copy + 'static,
    on_close: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_cancel_git: impl Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    on_cancel_download: impl Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    on_clear_finished: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.09)
    };
    let track_bg = progress_track_color(is_dark);

    let git_counts = GitJobCounts::from_jobs(props.git_jobs);
    let dl_counts = DownloadCounts::from_jobs(props.download_jobs);
    let total_running = git_counts.running + dl_counts.running;
    let total_queued = git_counts.queued + dl_counts.queued;
    let total_failed = git_counts.failed + dl_counts.failed;
    let total_finished = git_counts.finished() + dl_counts.finished();

    let body = match props.tab {
        ActivityTab::GitUpdates => {
            if props.git_jobs.is_empty() {
                render_empty_state(
                    refresh_icon().w(px(14.)).h(px(14.)),
                    "No Git updates",
                    "Queued and completed pulls appear here.",
                    cx.theme(),
                )
                .into_any_element()
            } else {
                let mut list = div().w_full().min_w_0().flex().flex_col().gap_2();
                for job in props.git_jobs {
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

                    let card = div()
                        .w_full()
                        .min_w_0()
                        .rounded(px(metrics::RADIUS_CARD))
                        .border_1()
                        .border_color(if info.is_failed {
                            cx.theme().danger.opacity(0.32)
                        } else {
                            cx.theme().border
                        })
                        .bg(cx.theme().background)
                        .px_3()
                        .py_2()
                        .flex()
                        .flex_col()
                        .gap_1()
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
                                        .text_size(px(12.))
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(job.repository.clone()),
                                )
                                .child(if info.is_cancellable {
                                    Button::new(format!("act-cancel-git-{}", job.key))
                                        .label(if info.is_cancelling {
                                            "Stopping…"
                                        } else {
                                            "Cancel"
                                        })
                                        .compact()
                                        .outline()
                                        .disabled(info.is_cancelling)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            on_cancel_git(key.clone(), this, cx)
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
                    list = list.child(card);
                }
                list.into_any_element()
            }
        }
        ActivityTab::Downloads => {
            if props.download_jobs.is_empty() {
                render_empty_state(
                    download_icon().w(px(14.)).h(px(14.)),
                    "No downloads",
                    "Release installer downloads appear here.",
                    cx.theme(),
                )
                .into_any_element()
            } else {
                let mut list = div().w_full().min_w_0().flex().flex_col().gap_2();
                for job in props.download_jobs {
                    let key = job.key.clone();
                    let is_failed = matches!(job.status, DownloadStatus::Failed(_));
                    let is_cancelling = matches!(job.status, DownloadStatus::Cancelling);
                    let is_indeterminate = is_cancelling
                        || (matches!(job.status, DownloadStatus::Downloading)
                            && job.progress().is_none());
                    let status_text = format_download_status_text(job);

                    let mut status_row = div().w_full().min_w_0().flex().items_center().gap_1p5();
                    if is_indeterminate {
                        status_row = status_row
                            .child(Spinner::new().xsmall().color(cx.theme().muted_foreground));
                    }
                    status_row = status_row.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(10.5))
                            .font_features(tabular_nums())
                            .text_color(if is_failed {
                                cx.theme().danger
                            } else {
                                cx.theme().muted_foreground
                            })
                            .child(status_text),
                    );

                    let mut card = div()
                        .w_full()
                        .min_w_0()
                        .rounded(px(metrics::RADIUS_CARD))
                        .border_1()
                        .border_color(if is_failed {
                            cx.theme().danger.opacity(0.32)
                        } else {
                            cx.theme().border
                        })
                        .bg(cx.theme().background)
                        .px_3()
                        .py_2()
                        .flex()
                        .flex_col()
                        .gap_1()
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
                                        .text_size(px(12.))
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(job.repository.clone()),
                                )
                                .child(if job.is_active() {
                                    Button::new(format!("act-cancel-dl-{}", job.key))
                                        .label(if is_cancelling {
                                            "Stopping…"
                                        } else {
                                            "Cancel"
                                        })
                                        .compact()
                                        .outline()
                                        .disabled(is_cancelling)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            on_cancel_download(key.clone(), this, cx)
                                        }))
                                        .into_any_element()
                                } else {
                                    let (label, variant, show_check) = match job.status {
                                        DownloadStatus::Complete => {
                                            ("Done", PillVariant::Success, true)
                                        }
                                        DownloadStatus::Failed(_) => {
                                            ("Failed", PillVariant::Danger, false)
                                        }
                                        _ => ("Cancelled", PillVariant::Neutral, false),
                                    };
                                    status_pill(label, variant, show_check, cx.theme())
                                        .into_any_element()
                                }),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .text_size(px(10.5))
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(job.asset.clone()),
                        )
                        .child(status_row);

                    if job.is_active()
                        && let Some(progress) = job.progress()
                    {
                        let fill_color = if is_cancelling {
                            cx.theme().muted_foreground.opacity(0.45)
                        } else {
                            cx.theme().primary
                        };
                        card = card.child(
                            div()
                                .h(px(3.))
                                .w_full()
                                .rounded_full()
                                .bg(track_bg)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .bg(fill_color)
                                        .w(gpui_kit::relative(progress)),
                                ),
                        );
                    }
                    list = list.child(card);
                }
                list.into_any_element()
            }
        }
    };

    let title = format_panel_title(total_running, total_queued);
    let footer_summary =
        format_footer_summary(total_running, total_queued, total_failed, total_finished);
    let scroll_id = match props.tab {
        ActivityTab::GitUpdates => "activity-scroll-git",
        ActivityTab::Downloads => "activity-scroll-downloads",
    };

    let panel = div()
        .id("activity-panel")
        .debug_selector(|| "activity-panel".into())
        .occlude()
        .relative()
        .w(px(360.))
        .rounded(px(metrics::RADIUS_MODAL))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .h(px(36.))
                .px_3()
                .border_b_1()
                .border_color(divider)
                .bg(cx.theme().muted)
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.))
                        .font_semibold()
                        .font_features(tabular_nums())
                        .text_color(cx.theme().foreground)
                        .truncate()
                        .child(title),
                )
                .child(
                    Button::new("close-activity-panel")
                        .icon(close_icon().w(px(12.)).h(px(12.)))
                        .compact()
                        .ghost()
                        .tooltip(format!("Close Activity ({})", shortcuts::ACTIVITY))
                        .on_click(cx.listener(move |this, _, _, cx| on_close(this, cx))),
                ),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(divider)
                .flex()
                .justify_center()
                .child(
                    segmented_track(cx)
                        .child(segment_item(
                            "act-tab-git",
                            format_tab_label("Git Updates", git_counts.active()),
                            props.tab == ActivityTab::GitUpdates,
                            cx,
                            cx.listener(move |this, _, _, cx| {
                                on_tab(ActivityTab::GitUpdates, this, cx)
                            }),
                        ))
                        .child(segment_item(
                            "act-tab-downloads",
                            format_tab_label("Downloads", dl_counts.active()),
                            props.tab == ActivityTab::Downloads,
                            cx,
                            cx.listener(move |this, _, _, cx| {
                                on_tab(ActivityTab::Downloads, this, cx)
                            }),
                        )),
                ),
        )
        .child(
            div()
                .id(scroll_id)
                .w_full()
                .min_h_0()
                .max_h(px(280.))
                .overflow_y_scrollbar()
                .child(div().w_full().min_w_0().p_3().child(body)),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .border_t_1()
                .border_color(divider)
                .bg(cx.theme().muted.opacity(0.65))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(10.5))
                        .font_features(tabular_nums())
                        .text_color(cx.theme().muted_foreground)
                        .truncate()
                        .child(footer_summary),
                )
                .child(
                    Button::new("act-clear-finished")
                        .label("Clear finished")
                        .compact()
                        .ghost()
                        .disabled(total_finished == 0)
                        .on_click(cx.listener(move |this, _, _, cx| on_clear_finished(this, cx))),
                ),
        );

    // Zero dimming scrim! Anchored bottom-right so user can click repos underneath.
    div()
        .absolute()
        .bottom(px(20.))
        .right(px(20.))
        .child(animate_sheet_enter("activity-panel-enter", panel))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::AtomicBool};

    fn make_download(status: DownloadStatus, received: u64, total: Option<u64>) -> DownloadJob {
        DownloadJob {
            key: "dl-1".into(),
            project_id: 1,
            repository: "wordcraft".into(),
            asset: "wordcraft-0.22.0-aarch64.dmg".into(),
            status,
            received,
            total,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    #[test]
    fn title_tabs_and_footer_omit_zero_counts() {
        assert_eq!(format_panel_title(0, 0), "Activity");
        assert_eq!(format_panel_title(2, 0), "Activity · 2 running");
        assert_eq!(format_panel_title(0, 5), "Activity · 5 queued");
        assert_eq!(
            format_panel_title(2, 13),
            "Activity · 2 running · 13 queued"
        );

        assert_eq!(format_tab_label("Git Updates", 0), "Git Updates");
        assert_eq!(format_tab_label("Downloads", 3), "Downloads · 3");

        assert_eq!(format_footer_summary(0, 0, 0, 0), "All quiet");
        assert_eq!(format_footer_summary(0, 0, 0, 1), "1 finished job");
        assert_eq!(format_footer_summary(0, 0, 0, 4), "4 finished jobs");
        assert_eq!(
            format_footer_summary(2, 13, 1, 4),
            "2 active · 13 queued · 1 failed"
        );
    }

    #[test]
    fn download_status_text_handles_known_unknown_zero_and_errors() {
        let known = make_download(DownloadStatus::Downloading, 110_000_000, Some(177_000_000));
        assert_eq!(format_download_status_text(&known), "62% · 110 MB / 177 MB");

        let unknown = make_download(DownloadStatus::Downloading, 42_000_000, None);
        assert_eq!(
            format_download_status_text(&unknown),
            "Downloading · 42 MB / Unknown size"
        );

        let zero_total = make_download(DownloadStatus::Downloading, 12_000, Some(0));
        assert_eq!(
            format_download_status_text(&zero_total),
            "Downloading · 12 KB / Unknown size"
        );

        let done = make_download(DownloadStatus::Complete, 177_000_000, Some(177_000_000));
        assert_eq!(format_download_status_text(&done), "Saved · 177 MB");

        let stopping = make_download(DownloadStatus::Cancelling, 50_000_000, Some(100_000_000));
        assert_eq!(format_download_status_text(&stopping), "Stopping download…");

        let failed = make_download(DownloadStatus::Failed("timeout\n  retry".into()), 0, None);
        assert_eq!(format_download_status_text(&failed), "timeout retry");
    }

    #[test]
    fn fmt_bytes_covers_unit_boundaries() {
        assert_eq!(fmt_bytes(0), "0 B");
        assert_eq!(fmt_bytes(999), "999 B");
        assert_eq!(fmt_bytes(1_000), "1 KB");
        assert_eq!(fmt_bytes(1_500_000), "1 MB");
        assert_eq!(fmt_bytes(1_500_000_000), "1.5 GB");
    }
}
