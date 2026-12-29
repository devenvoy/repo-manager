//! Native modal sheets & NSAlert confirmation dialogs for Project Sources.
//!
//! Organized into focused submodules:
//! - `model`: pure classification, counts, formatting, and sizing helpers (+ unit tests)
//! - `chrome`: shared scrim, sheet shell, titlebar, footer, safety banner, and loading card
//! - `forms`: `Add Source` and `Remove Source` confirmation dialogs
//! - `picker`: `Choose Repositories` sheet with search and segmented filtering
//! - `review`: `Clone Destination Review` sheet with ready/skipped disk path inspection

mod chrome;
mod forms;
mod model;
mod picker;
mod review;

use crate::modules::icon_agent::db::load_project_icons;
use crate::workspace_sources::{RepoKey, WorkspaceSource};
use gpui_kit::component::input::InputState;
use gpui_kit::{AnyElement, Context, Entity, IntoElement, Window, div};
use release_desk_core::project::DiskLayout;
use release_desk_git::DestinationKind;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use super::SourceDialog;
use chrome::render_loading_dialog;
use forms::{render_add_source_dialog, render_confirm_delete_dialog};
use picker::SourcePickerSheet;
use review::{CloneReviewContext, render_clone_review_dialog};

/// Renders the active Project Sources modal dialog or loading sheet.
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
    match dialog {
        SourceDialog::Closed => div().into_any_element(),
        SourceDialog::ConfirmDelete(source_index) => {
            let Some(source) = sources.get(source_index) else {
                return div().into_any_element();
            };
            render_confirm_delete_dialog(source_index, source, cx, on_remove, on_dialog)
        }
        SourceDialog::Add => render_add_source_dialog(input, busy, cx, on_add, on_dialog),
        SourceDialog::Select(source_index) if busy => {
            let source = sources.get(source_index);
            let title = source.map_or_else(
                || "Fetching repositories…".to_string(),
                |s| format!("Fetching repositories for @{}…", s.handle),
            );
            render_loading_dialog(
                source,
                title,
                "Discovering branches, languages, and visibility.",
                "cancel-fetching-repositories",
                "source-dialog-loading-fetch",
                cx,
                move |this, cx| on_dialog(SourceDialog::Closed, this, cx),
            )
        }
        SourceDialog::Select(source_index) | SourceDialog::Review(source_index)
            if destinations_pending =>
        {
            render_loading_dialog(
                sources.get(source_index),
                "Checking destination paths…",
                "Verifying local folders so existing data is never overwritten.",
                "cancel-checking-destinations",
                "source-dialog-loading-dest",
                cx,
                move |this, cx| on_dialog(SourceDialog::Closed, this, cx),
            )
        }
        SourceDialog::Select(source_index) => {
            let Some(source) = sources.get(source_index) else {
                return div().into_any_element();
            };
            let icons = load_project_icons(Some(project_directory));
            let query = search.read(cx).value().to_string();
            let host_toggle = cx.entity().clone();
            let host_refresh = cx.entity().clone();
            let host_dialog = cx.entity().clone();
            let host_open = cx.entity().clone();
            let host_notify = cx.entity().clone();

            SourcePickerSheet {
                source_index,
                source: source.clone(),
                search: search.clone(),
                query,
                destinations: destinations.clone(),
                icons,
                on_toggle: Rc::new(move |si, ri, _, cx| {
                    host_toggle.update(cx, |this, cx| on_toggle(si, ri, this, cx));
                }),
                on_refresh: Rc::new(move |si, window, cx| {
                    host_refresh.update(cx, |this, cx| on_refresh(si, this, window, cx));
                }),
                on_dialog: Rc::new(move |dlg, cx| {
                    host_dialog.update(cx, |this, cx| on_dialog(dlg, this, cx));
                }),
                on_open: Rc::new(move |url, cx| {
                    host_open.update(cx, |this, cx| on_open(url.clone(), this, cx));
                }),
                on_notify_host: Rc::new(move |cx| {
                    host_notify.update(cx, |_, cx| cx.notify());
                }),
            }
            .into_any_element()
        }
        SourceDialog::Review(source_index) => {
            let Some(source) = sources.get(source_index) else {
                return div().into_any_element();
            };
            let icons = load_project_icons(Some(project_directory));
            render_clone_review_dialog(
                CloneReviewContext {
                    source_index,
                    source,
                    project_directory,
                    disk_layout,
                    destinations,
                    icons: &icons,
                },
                cx,
                on_review,
                on_dialog,
            )
        }
    }
}
