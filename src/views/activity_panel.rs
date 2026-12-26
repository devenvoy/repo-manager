//! Unified modeless Activity / Transfers utility panel (`360px`, zero dimming scrim).
//!
//! Combines `Git Updates` and `Downloads` into one floating tool window matching
//! `docs/redesign-app.html` so the user keeps working underneath.

use crate::components::badge::{PillVariant, status_pill};
use crate::components::icons::close_icon;
use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::git_update_queue::{GitUpdateJob, GitUpdateStatus};
use crate::release_queue::{DownloadJob, DownloadStatus};
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::is_dark_theme;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Styled as _,
    black, div, px, white,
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

    let git_active = props
        .git_jobs
        .iter()
        .filter(|j| !j.status.is_terminal())
        .count();
    let dl_active = props.download_jobs.iter().filter(|j| j.is_active()).count();
    let total_active = git_active + dl_active;

    let body = match props.tab {
        ActivityTab::GitUpdates => {
            if props.git_jobs.is_empty() {
                div()
                    .p_5()
                    .text_size(px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child("No Git update jobs yet.")
                    .into_any_element()
            } else {
                let mut list = div().flex().flex_col().gap_2();
                for job in props.git_jobs {
                    let key = job.key.clone();
                    let (label, variant) = match &job.status {
                        GitUpdateStatus::Queued => ("Queued", PillVariant::Neutral),
                        GitUpdateStatus::Running(_) => ("Running", PillVariant::Warning),
                        GitUpdateStatus::Complete(_) => ("Done", PillVariant::Success),
                        GitUpdateStatus::Skipped(_) => ("Skipped", PillVariant::Neutral),
                        GitUpdateStatus::Failed(_) => ("Failed", PillVariant::Danger),
                        GitUpdateStatus::Cancelled => ("Cancelled", PillVariant::Neutral),
                    };
                    let detail = match &job.status {
                        GitUpdateStatus::Queued => "Waiting in queue…".to_string(),
                        GitUpdateStatus::Running(stage) => stage.clone(),
                        GitUpdateStatus::Complete(msg) => msg.clone(),
                        GitUpdateStatus::Skipped(msg) => msg.clone(),
                        GitUpdateStatus::Failed(err) => err.clone(),
                        GitUpdateStatus::Cancelled => "Cancelled by user".to_string(),
                    };
                    let cancellable = job.status.is_active()
                        && !matches!(&job.status, GitUpdateStatus::Running(s) if s == "Applying fast-forward");

                    let mut card = div()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .px_3()
                        .py_2()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_semibold()
                                        .truncate()
                                        .child(job.repository.clone()),
                                )
                                .child(status_pill(label, variant, false, cx.theme())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(detail),
                                )
                                .child(if cancellable {
                                    Button::new(format!("act-cancel-git-{}", job.key))
                                        .label("Cancel")
                                        .ghost()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            on_cancel_git(key.clone(), this, cx)
                                        }))
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                }),
                        );
                    if !job.status.is_terminal() {
                        card = card.child(
                            div()
                                .h(px(3.))
                                .w_full()
                                .rounded_full()
                                .bg(cx.theme().muted)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui_kit::relative(0.62))
                                        .rounded_full()
                                        .bg(cx.theme().primary),
                                ),
                        );
                    }
                    list = list.child(card);
                }
                list.into_any_element()
            }
        }
        ActivityTab::Downloads => {
            if props.download_jobs.is_empty() {
                div()
                    .p_5()
                    .text_size(px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child("No downloads in queue.")
                    .into_any_element()
            } else {
                let mut list = div().flex().flex_col().gap_2();
                for job in props.download_jobs {
                    let key = job.key.clone();
                    let status_text = match &job.status {
                        DownloadStatus::Queued => "Queued".to_string(),
                        DownloadStatus::Downloading => format!(
                            "{} / {}",
                            fmt_bytes(job.received),
                            job.total.map_or("?".to_string(), fmt_bytes)
                        ),
                        DownloadStatus::Cancelling => "Stopping…".to_string(),
                        DownloadStatus::Complete => "Complete".to_string(),
                        DownloadStatus::Failed(err) => format!("Failed · {err}"),
                        DownloadStatus::Cancelled => "Cancelled".to_string(),
                    };
                    let mut card = div()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .px_3()
                        .py_2()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_semibold()
                                        .truncate()
                                        .child(job.repository.clone()),
                                )
                                .child(if job.is_active() {
                                    Button::new(format!("act-cancel-dl-{}", job.key))
                                        .label("Cancel")
                                        .outline()
                                        .disabled(matches!(job.status, DownloadStatus::Cancelling))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            on_cancel_download(key.clone(), this, cx)
                                        }))
                                        .into_any_element()
                                } else {
                                    status_pill(
                                        match job.status {
                                            DownloadStatus::Complete => "Done",
                                            DownloadStatus::Failed(_) => "Failed",
                                            _ => "Stopped",
                                        },
                                        match job.status {
                                            DownloadStatus::Complete => PillVariant::Success,
                                            DownloadStatus::Failed(_) => PillVariant::Danger,
                                            _ => PillVariant::Neutral,
                                        },
                                        false,
                                        cx.theme(),
                                    )
                                    .into_any_element()
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(job.asset.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(cx.theme().muted_foreground)
                                .child(status_text),
                        );
                    if let Some(p) = job.progress() {
                        card = card.child(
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
                                        .w(gpui_kit::relative(p)),
                                ),
                        );
                    }
                    list = list.child(card);
                }
                list.into_any_element()
            }
        }
    };

    let title = if total_active > 0 {
        format!("Activity · {total_active} running")
    } else {
        "Activity".to_string()
    };

    let panel = div()
        .occlude()
        .relative()
        .w(px(360.))
        .rounded(px(12.))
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
                .h(px(36.))
                .px_3()
                .border_b_1()
                .border_color(divider)
                .bg(cx.theme().muted)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(12.))
                        .font_semibold()
                        .text_color(cx.theme().foreground)
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(cx.theme().muted_foreground)
                                .child("MODELESS"),
                        )
                        .child(
                            Button::new("close-activity-panel")
                                .icon(close_icon().w(px(12.)).h(px(12.)))
                                .ghost()
                                .tooltip("Close Activity")
                                .on_click(cx.listener(move |this, _, _, cx| on_close(this, cx))),
                        ),
                ),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(divider)
                .child(
                    segmented_track(cx)
                        .w_full()
                        .child(segment_item(
                            "act-tab-git",
                            format!("Git Updates {git_active}"),
                            props.tab == ActivityTab::GitUpdates,
                            cx,
                            cx.listener(move |this, _, _, cx| {
                                on_tab(ActivityTab::GitUpdates, this, cx)
                            }),
                        ))
                        .child(segment_item(
                            "act-tab-downloads",
                            format!("Downloads {dl_active}"),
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
                .max_h(px(280.))
                .p_3()
                .overflow_y_scrollbar()
                .child(body),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .border_t_1()
                .border_color(divider)
                .bg(cx.theme().muted)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(cx.theme().muted_foreground)
                        .child("Work underneath stays interactive"),
                )
                .child(
                    Button::new("act-clear-finished")
                        .label("Clear")
                        .ghost()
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
