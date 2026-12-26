//! Download queue panel rendered inside the Releases view (and surfaced via Activity).

use super::table::format_bytes;
use crate::components::icons::download_icon;
use crate::components::motion_button::Button;
use crate::release_queue::{DownloadJob, DownloadStatus};
use crate::styles::theme::{is_dark_theme, modal_scrim_color};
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

pub(crate) fn render_download_queue<T: 'static>(
    props: DownloadQueueProps<'_>,
    window: &Window,
    cx: &Context<T>,
    on_toggle: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_cancel: impl Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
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
    let active = project_jobs.iter().filter(|job| job.is_active()).count();
    let queued = project_jobs
        .iter()
        .filter(|job| matches!(job.status, DownloadStatus::Queued))
        .count();
    let completed = project_jobs.len().saturating_sub(active);

    let mut root = div()
        .absolute()
        .bottom(px(16.))
        .right(px(20.))
        .flex()
        .flex_col()
        .items_end()
        .gap_2();

    if !project_jobs.is_empty() {
        root = root.child(
            Button::new("release-queue-snackbar")
                .icon(download_icon())
                .label(format!(
                    "Downloads · {} active · {queued} queued · {completed} done",
                    active.saturating_sub(queued)
                ))
                .outline()
                .on_click(cx.listener(move |this, _, _, cx| on_toggle(this, cx))),
        );
    }

    if open {
        let viewport = window.viewport_size();
        let max_dialog_h = (viewport.height - px(32.)).min(px(560.)).max(px(220.));
        let reserved_chrome = px(100.);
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
        for job in project_jobs {
            let job_key = job.key.clone();
            let mut row = div()
                .flex()
                .flex_col()
                .gap_1()
                .rounded(px(9.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .p_3()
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
                                    .outline()
                                    .disabled(matches!(job.status, DownloadStatus::Cancelling))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        on_cancel(job_key.clone(), this, cx)
                                    })),
                            )
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(11.))
                        .text_color(cx.theme().muted_foreground)
                        .child(match &job.status {
                            DownloadStatus::Queued => "Queued".to_string(),
                            DownloadStatus::Downloading => format!(
                                "Downloading · {} / {}",
                                format_bytes(Some(job.received)),
                                job.total
                                    .map_or("Unknown size".to_string(), |v| format_bytes(Some(v)))
                            ),
                            DownloadStatus::Cancelling => "Stopping download…".to_string(),
                            DownloadStatus::Complete => "Complete".to_string(),
                            DownloadStatus::Failed(error) => format!("Failed · {error}"),
                            DownloadStatus::Cancelled => "Cancelled".to_string(),
                        }),
                );
            if let Some(progress) = job.progress() {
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
                                    .rounded(px(11.))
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
                                            .h(px(38.))
                                            .px_4()
                                            .border_b_1()
                                            .border_color(cx.theme().border)
                                            .bg(cx.theme().muted)
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(px(12.5))
                                                    .font_semibold()
                                                    .child("Download queue"),
                                            )
                                            .child(
                                                Button::new("close-release-queue")
                                                    .label("Close")
                                                    .ghost()
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| on_toggle(this, cx),
                                                    )),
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
                                    ),
                            ),
                    ),
            )
            .priority(100),
        );
    }
    root
}
