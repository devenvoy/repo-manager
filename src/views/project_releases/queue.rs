//! Download queue panel rendered inside the Releases view (and surfaced via Activity).

use super::table::format_bytes;
use crate::components::badge::{PillVariant, status_pill, tabular_nums};
use crate::components::icons::{close_icon, download_icon};
use crate::components::motion_button::Button;
use crate::menu::shortcuts;
use crate::release_queue::{DownloadJob, DownloadStatus};
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, point, px,
};

pub(crate) struct DownloadQueueProps<'a> {
    pub queue: &'a [DownloadJob],
    pub project_id: u128,
    pub open: bool,
    pub scroll_handle: &'a ScrollHandle,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct QueueCounts {
    running: usize,
    queued: usize,
    failed: usize,
    done: usize,
}

impl QueueCounts {
    fn from_jobs(jobs: &[&DownloadJob]) -> Self {
        let mut counts = Self::default();
        for job in jobs {
            match &job.status {
                DownloadStatus::Queued => counts.queued += 1,
                DownloadStatus::Downloading | DownloadStatus::Cancelling => counts.running += 1,
                DownloadStatus::Failed(_) => counts.failed += 1,
                DownloadStatus::Complete | DownloadStatus::Cancelled => counts.done += 1,
            }
        }
        counts
    }
}

/// Concise summary label omitting zero counts so idle queues stay calm.
fn format_queue_summary(counts: QueueCounts) -> String {
    let mut parts = Vec::with_capacity(4);
    if counts.running > 0 {
        parts.push(format!("{} active", counts.running));
    }
    if counts.queued > 0 {
        parts.push(format!("{} queued", counts.queued));
    }
    if counts.failed > 0 {
        parts.push(format!("{} failed", counts.failed));
    }
    if counts.done > 0 {
        parts.push(format!("{} done", counts.done));
    }
    if parts.is_empty() {
        "Downloads".to_string()
    } else {
        format!("Downloads · {}", parts.join(" · "))
    }
}

fn format_downloading_status(received: u64, total: Option<u64>, progress: Option<f32>) -> String {
    let bytes = format!(
        "{} / {}",
        format_bytes(Some(received)),
        total.map_or("Unknown size".to_string(), |v| format_bytes(Some(v)))
    );
    match progress {
        Some(p) => format!("{}% · {bytes}", (p * 100.0).round() as u32),
        None => format!("Downloading · {bytes}"),
    }
}

pub(crate) fn render_download_queue<T: 'static>(
    props: DownloadQueueProps<'_>,
    window: &Window,
    cx: &Context<T>,
    on_toggle: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_cancel: impl Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    on_clear_completed: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let DownloadQueueProps {
        queue,
        project_id,
        open,
        scroll_handle: queue_scroll_handle,
    } = props;
    let project_jobs = queue
        .iter()
        .filter(|job| job.project_id == project_id)
        .collect::<Vec<_>>();
    let counts = QueueCounts::from_jobs(&project_jobs);
    let summary_label = format_queue_summary(counts);

    let mut root = div()
        .absolute()
        .bottom(px(16.))
        .right(px(20.))
        .flex()
        .flex_col()
        .items_end()
        .gap_2();

    if !project_jobs.is_empty() && !open {
        let mut snackbar = Button::new("release-queue-snackbar")
            .icon(download_icon())
            .label(summary_label.clone())
            .compact();
        snackbar = if counts.running > 0 {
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
        // Header (40px) + Footer (32px) + padding (24px) + slack
        let reserved_chrome = px(108.);
        let available_list_h = (max_dialog_h - reserved_chrome).max(px(80.));
        let mut rows = div()
            .id("release-queue-rows")
            .w_full()
            .max_h(available_list_h)
            .flex()
            .flex_col()
            .gap_2()
            .pb_2()
            .overflow_y_scroll()
            .track_scroll(queue_scroll_handle);

        for job in &project_jobs {
            let job_key = job.key.clone();
            let is_failed = matches!(job.status, DownloadStatus::Failed(_));
            let mut row = div()
                .flex()
                .flex_col()
                .gap_1()
                .rounded(px(metrics::RADIUS_CARD))
                .border_1()
                .border_color(if is_failed {
                    cx.theme().danger.opacity(0.32)
                } else {
                    cx.theme().border
                })
                .bg(cx.theme().background)
                .px_3()
                .py_2p5()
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
                                .gap_0p5()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .font_semibold()
                                        .text_size(px(12.5))
                                        .truncate()
                                        .child(job.repository.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(job.asset.clone()),
                                ),
                        )
                        .when(job.is_active(), |element| {
                            element.child(
                                Button::new(format!("cancel-{}", job.key))
                                    .label(if matches!(job.status, DownloadStatus::Cancelling) {
                                        "Stopping…"
                                    } else {
                                        "Cancel"
                                    })
                                    .compact()
                                    .outline()
                                    .disabled(matches!(job.status, DownloadStatus::Cancelling))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        on_cancel(job_key.clone(), this, cx)
                                    })),
                            )
                        })
                        .when(!job.is_active(), |element| {
                            let (label, variant, show_check) = match job.status {
                                DownloadStatus::Complete => ("Done", PillVariant::Success, true),
                                DownloadStatus::Failed(_) => ("Failed", PillVariant::Danger, false),
                                _ => ("Cancelled", PillVariant::Neutral, false),
                            };
                            element.child(status_pill(label, variant, show_check, cx.theme()))
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(11.))
                        .font_features(tabular_nums())
                        .text_color(if is_failed {
                            cx.theme().danger
                        } else {
                            cx.theme().muted_foreground
                        })
                        .truncate()
                        .child(match &job.status {
                            DownloadStatus::Queued => "Queued".to_string(),
                            DownloadStatus::Downloading => {
                                format_downloading_status(job.received, job.total, job.progress())
                            }
                            DownloadStatus::Cancelling => "Stopping download…".to_string(),
                            DownloadStatus::Complete => format!(
                                "Saved · {}",
                                format_bytes(job.total.or(Some(job.received)))
                            ),
                            DownloadStatus::Failed(error) => error.clone(),
                            DownloadStatus::Cancelled => "Cancelled by user".to_string(),
                        }),
                );
            if let Some(progress) = job.progress()
                && job.is_active()
            {
                row = row.child(
                    div()
                        .h(px(3.))
                        .w_full()
                        .rounded_full()
                        .bg(cx.theme().muted)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(cx.theme().primary)
                                .w(gpui_kit::relative(progress)),
                        ),
                );
            }
            rows = rows.child(row);
        }

        root = root.child(
            deferred(
                anchored()
                    .position(point(px(0.), px(0.)))
                    .snap_to_window()
                    .child(
                        div()
                            .occlude()
                            .id("release-queue-backdrop")
                            .debug_selector(|| "release-queue-backdrop".into())
                            .absolute()
                            .top_0()
                            .left_0()
                            .w(viewport.width)
                            .h(viewport.height)
                            .bg(modal_scrim_color(is_dark_theme(cx.theme())))
                            .flex()
                            .items_center()
                            .justify_center()
                            .p_4()
                            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, _, cx| on_toggle(this, cx)))
                            .child(
                                div()
                                    .occlude()
                                    .id("release-queue-dialog")
                                    .debug_selector(|| "release-queue-dialog".into())
                                    .w_full()
                                    .max_w(px(520.))
                                    .max_h(max_dialog_h)
                                    .flex()
                                    .flex_col()
                                    .overflow_hidden()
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
                                            .border_color(cx.theme().border)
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
                                                            .child("Download queue"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.))
                                                            .font_features(tabular_nums())
                                                            .text_color(cx.theme().muted_foreground)
                                                            .child(format!(
                                                                "{} {}",
                                                                project_jobs.len(),
                                                                if project_jobs.len() == 1 {
                                                                    "item"
                                                                } else {
                                                                    "items"
                                                                }
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_1p5()
                                                    .flex_shrink_0()
                                                    .when(counts.done + counts.failed > 0, |el| {
                                                        el.child(
                                                            Button::new(
                                                                "clear-completed-release-queue",
                                                            )
                                                            .label("Clear completed")
                                                            .compact()
                                                            .outline()
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    on_clear_completed(this, cx)
                                                                },
                                                            )),
                                                        )
                                                    })
                                                    .child(
                                                        Button::new("close-release-queue")
                                                            .icon(
                                                                close_icon().w(px(12.)).h(px(12.)),
                                                            )
                                                            .compact()
                                                            .ghost()
                                                            .tooltip("Close queue")
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    on_toggle(this, cx)
                                                                },
                                                            )),
                                                    ),
                                            ),
                                    )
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
                                            .debug_selector(|| "release-queue-rows-viewport".into())
                                            .child(rows)
                                            .vertical_scrollbar(queue_scroll_handle),
                                    )
                                    .child(
                                        div()
                                            .h(px(30.))
                                            .px_4()
                                            .border_t_1()
                                            .border_color(cx.theme().border)
                                            .bg(cx.theme().muted.opacity(0.65))
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .text_size(px(10.5))
                                            .text_color(cx.theme().muted_foreground)
                                            .child(format!(
                                                "Project downloads · Press {} for all Activity",
                                                shortcuts::ACTIVITY
                                            )),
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

    #[test]
    fn format_queue_summary_omits_zero_counts() {
        assert_eq!(format_queue_summary(QueueCounts::default()), "Downloads");
        assert_eq!(
            format_queue_summary(QueueCounts {
                done: 3,
                ..Default::default()
            }),
            "Downloads · 3 done"
        );
        assert_eq!(
            format_queue_summary(QueueCounts {
                running: 2,
                queued: 1,
                failed: 0,
                done: 4,
            }),
            "Downloads · 2 active · 1 queued · 4 done"
        );
        assert_eq!(
            format_queue_summary(QueueCounts {
                failed: 1,
                done: 2,
                ..Default::default()
            }),
            "Downloads · 1 failed · 2 done"
        );
    }

    #[test]
    fn format_downloading_status_includes_percent_when_total_known() {
        assert_eq!(
            format_downloading_status(2_500_000, Some(10_000_000), Some(0.25)),
            "25% · 2 MB / 10 MB"
        );
        assert_eq!(
            format_downloading_status(2_500_000, None, None),
            "Downloading · 2 MB / Unknown size"
        );
    }
}
