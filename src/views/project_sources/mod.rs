//! Source profiles and repository selection dialogs.

mod avatar;
mod dialogs;

pub(crate) use avatar::profile_image;

use avatar::provider_choice;
use dialogs::render_source_dialog;

use crate::components::icons::{plus_icon, refresh_icon, trash_icon};
use crate::components::motion_button::Button;
use crate::components::provider_icon::provider_icon;
use crate::components::toggle_button;
use crate::styles::metrics;
use crate::styles::theme::is_dark_theme;
use crate::workspace_sources::{RepoKey, RepositoryListMode, SourceRepository, WorkspaceSource};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, Entity, IntoElement, ParentElement as _, Styled as _, Window, black, div, px, white,
};
use release_desk_application::use_case::profile_ingestion::RepoClonePlan;
use release_desk_core::project::DiskLayout;
use release_desk_git::DestinationKind;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceDialog {
    #[default]
    Closed,
    Add,
    Select(usize),
    Review(usize),
    ConfirmDelete(usize),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceFilter {
    #[default]
    All,
    Selected,
    Unselected,
}

pub(super) fn matches_repository(
    repo: &SourceRepository,
    query: &str,
    filter: SourceFilter,
) -> bool {
    if matches!(filter, SourceFilter::Selected) && !repo.selected
        || matches!(filter, SourceFilter::Unselected) && repo.selected
    {
        return false;
    }
    let query = query.trim().to_lowercase();
    query.is_empty()
        || [&repo.name, &repo.full_name]
            .into_iter()
            .map(String::as_str)
            .chain(repo.description.as_deref())
            .chain(repo.primary_language.as_deref())
            .any(|value| value.to_lowercase().contains(&query))
}

/// Bounded `820px` compact Sources directory list matching `docs/redesign-app.html`.
#[allow(clippy::too_many_arguments)]
pub fn render_project_sources<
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
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };

    let list_el = if sources.is_empty() {
        div()
            .p_6()
            .rounded(px(9.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .flex()
            .flex_col()
            .items_start()
            .gap_3()
            .child(
                div()
                    .font_semibold()
                    .text_size(px(14.))
                    .child("No sources yet"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(cx.theme().muted_foreground)
                    .child("Add a person or organization, then choose repositories to track."),
            )
            .child(
                Button::new("empty-sources-add")
                    .icon(plus_icon())
                    .label("Add Source…")
                    .primary()
                    .on_click(
                        cx.listener(move |this, _, _, cx| on_dialog(SourceDialog::Add, this, cx)),
                    ),
            )
            .into_any_element()
    } else {
        let mut table = div()
            .w_full()
            .rounded(px(9.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .overflow_hidden()
            .flex()
            .flex_col();

        for (source_index, source) in sources.iter().enumerate() {
            let accessible = source.repositories.len();
            let selected = source.repositories.iter().filter(|r| r.selected).count();
            let pct = if accessible > 0 {
                ((selected as f32 / accessible as f32) * 100.0).round() as u32
            } else {
                0
            };
            let fill_ratio = if accessible > 0 {
                (selected as f32 / accessible as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let display_name = source
                .display_name
                .clone()
                .unwrap_or_else(|| source.handle.clone());
            let bio = source
                .bio
                .as_deref()
                .filter(|b| !b.trim().is_empty())
                .unwrap_or("Connected Git profile.");
            let profile_url = match source.provider.as_str() {
                "github" => format!("https://github.com/{}", source.handle),
                "gitlab" => format!("https://gitlab.com/{}", source.handle),
                "bitbucket" => format!("https://bitbucket.org/{}", source.handle),
                "gitea" => format!("https://gitea.com/{}", source.handle),
                "codeberg" => format!("https://codeberg.org/{}", source.handle),
                "azure_devops" => format!("https://dev.azure.com/{}", source.handle),
                "forgejo" | "custom" => source
                    .repositories
                    .first()
                    .and_then(|repo| url::Url::parse(&repo.clone_url).ok())
                    .map(|url| format!("{}/{}", url.origin().ascii_serialization(), source.handle))
                    .unwrap_or_default(),
                _ => String::new(),
            };

            let mut row_actions = div().flex().items_center().flex_shrink_0().gap_1p5();
            row_actions = row_actions.child(
                Button::new(format!("source-repos-{source_index}"))
                    .label("Choose Repos…")
                    .outline()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        on_refresh(source_index, this, window, cx)
                    })),
            );
            if !profile_url.is_empty() {
                row_actions = row_actions.child(
                    Button::new(format!("source-provider-{source_index}"))
                        .icon(provider_icon(provider_choice(&source.provider)))
                        .ghost()
                        .tooltip(format!("Open @{} on {}", source.handle, source.provider))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_open(profile_url.clone(), this, cx)
                        })),
                );
            }
            row_actions = row_actions
                .child(
                    Button::new(format!("source-refresh-{source_index}"))
                        .icon(refresh_icon())
                        .ghost()
                        .tooltip(format!("Refresh @{} repositories", source.handle))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_refresh(source_index, this, window, cx)
                        })),
                )
                .child(
                    Button::new(format!("source-remove-{source_index}"))
                        .icon(trash_icon().text_color(cx.theme().danger))
                        .ghost()
                        .tooltip("Remove source")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_dialog(SourceDialog::ConfirmDelete(source_index), this, cx)
                        })),
                );

            let mut row = div()
                .w_full()
                .px_3p5()
                .py_3()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_1()
                        .min_w_0()
                        .gap(px(11.))
                        .child(profile_image(source, cx))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(13.))
                                                .font_semibold()
                                                .text_color(cx.theme().foreground)
                                                .truncate()
                                                .child(display_name),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(cx.theme().muted_foreground)
                                                .flex_shrink_0()
                                                .child(format!("@{}", source.handle)),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(bio.to_string()),
                                ),
                        ),
                )
                .child(
                    div()
                        .w(px(136.))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{selected}/{accessible}"))
                                .child(format!("{pct}%")),
                        )
                        .child(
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
                                        .w(gpui_kit::relative(fill_ratio)),
                                ),
                        ),
                )
                .child(row_actions);

            if source_index + 1 < sources.len() {
                row = row.border_b_1().border_color(divider);
            }
            table = table.child(row);
        }
        table.into_any_element()
    };

    let content = div()
        .w_full()
        .max_w(px(metrics::MAX_SOURCES_W))
        .flex()
        .flex_col()
        .gap_3p5()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(div().text_size(px(18.)).font_semibold().child("Sources"))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(cx.theme().muted_foreground)
                                .child("Connected profiles and repository tracking ratios."),
                        ),
                )
                .child(
                    Button::new("show-add-source")
                        .icon(plus_icon())
                        .label("Add Source…")
                        .primary()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_dialog(SourceDialog::Add, this, cx)
                        })),
                ),
        )
        .child(list_el);

    let modal = render_source_dialog(
        sources,
        project_directory,
        disk_layout,
        input,
        search,
        dialog,
        busy,
        destinations,
        destinations_pending,
        cx,
        on_add,
        on_remove,
        on_refresh,
        on_toggle,
        on_review,
        on_dialog,
        on_open,
    );

    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .size_full()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .h_full()
                .px_6()
                .py_5()
                .pb_8()
                .overflow_y_scrollbar()
                .child(content),
        )
        .child(modal)
        .into_any_element()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DestinationStatus {
    Available,
    Exists,
    Unknown,
}

fn destination_status(path: &Path) -> DestinationStatus {
    match std::fs::symlink_metadata(path) {
        Ok(_) => DestinationStatus::Exists,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => DestinationStatus::Available,
        Err(_) => DestinationStatus::Unknown,
    }
}

/// Render the Clone Review Modal showing exact planned disk paths before execution.
pub fn render_clone_review_modal<
    T: 'static,
    FConfirm: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FCancel: Fn(&mut T, &mut Context<T>) + Copy + 'static,
>(
    project_name: &str,
    project_dir: &Path,
    disk_layout: DiskLayout,
    plans: &[RepoClonePlan],
    cx: &Context<T>,
    on_confirm: FConfirm,
    on_cancel: FCancel,
) -> impl IntoElement {
    let layout_text = match disk_layout {
        DiskLayout::Grouped => "Grouped (owner / repository)",
        DiskLayout::Flat => "Flat (repository)",
    };

    let mut plan_list = div().flex().flex_col().gap_2();
    let mut existing_count = 0;
    for plan in plans {
        let status = destination_status(&plan.target_path);
        if status == DestinationStatus::Exists {
            existing_count += 1;
        }
        let status_text = match status {
            DestinationStatus::Available => "Ready",
            DestinationStatus::Exists => "Exists · skipped",
            DestinationStatus::Unknown => "Cannot check",
        };
        plan_list = plan_list.child(
            div()
                .px_3()
                .py_2()
                .rounded(px(8.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .font_semibold()
                                .text_size(px(12.5))
                                .child(plan.repo_name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child(status_text),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(cx.theme().muted_foreground)
                        .child(plan.target_path.display().to_string()),
                ),
        );
    }
    if plans.is_empty() {
        plan_list = plan_list.child(
            div()
                .text_size(px(12.5))
                .text_color(cx.theme().muted_foreground)
                .child("No repositories selected."),
        );
    } else if existing_count > 0 {
        plan_list = plan_list.child(
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "{existing_count} destination(s) already exist and will be skipped."
                )),
        );
    }

    div()
        .w_full()
        .max_w(px(680.))
        .flex()
        .flex_col()
        .gap_4()
        .p_5()
        .rounded(px(11.))
        .bg(cx.theme().background)
        .border_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_size(px(16.))
                .font_semibold()
                .child("Review Clone Target Paths"),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "Cloning into '{project_name}' at '{}' ({layout_text}):",
                    project_dir.display()
                )),
        )
        .child(plan_list)
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("cancel-clone-plan")
                        .label("Back")
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| on_cancel(this, cx))),
                )
                .child(
                    Button::new("confirm-clone-plan")
                        .label("Clone selected")
                        .primary()
                        .disabled(plans.is_empty())
                        .on_click(
                            cx.listener(move |this, _, window, cx| on_confirm(this, window, cx)),
                        ),
                ),
        )
}

/// Render selected repositories using a presentation preference separate from disk layout.
pub fn render_project_repositories<
    T: 'static,
    FMode: Fn(RepositoryListMode, &mut T, &mut Context<T>) + Copy + 'static,
>(
    sources: &[WorkspaceSource],
    mode: RepositoryListMode,
    cx: &Context<T>,
    on_mode: FMode,
) -> impl IntoElement {
    let mut list = div().flex().flex_col().gap_2();
    let mut count = 0;
    for source in sources {
        let selected: Vec<_> = source.repositories.iter().filter(|r| r.selected).collect();
        if selected.is_empty() {
            continue;
        }
        if mode == RepositoryListMode::Grouped {
            list = list.child(
                div()
                    .font_semibold()
                    .text_size(px(13.))
                    .child(format!("@{}", source.handle)),
            );
        }
        for repo in selected {
            count += 1;
            let display_title = if mode == RepositoryListMode::Flat {
                format!("{}/{}", source.handle, repo.name)
            } else {
                repo.name.clone()
            };
            list = list.child(
                div()
                    .p_3()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_semibold()
                            .text_size(px(12.5))
                            .child(display_title),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(cx.theme().muted_foreground)
                            .child(repo.default_branch.clone()),
                    ),
            );
        }
    }
    if count == 0 {
        list = list.child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child("Select repositories in Sources to see them here."),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(16.))
                        .font_semibold()
                        .child("Selected repositories"),
                )
                .child(
                    div()
                        .flex()
                        .gap_1p5()
                        .child(
                            toggle_button(
                                "repos-grouped",
                                "Grouped",
                                mode == RepositoryListMode::Grouped,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    on_mode(RepositoryListMode::Grouped, this, cx)
                                },
                            )),
                        )
                        .child(
                            toggle_button("repos-flat", "Flat", mode == RepositoryListMode::Flat)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_mode(RepositoryListMode::Flat, this, cx)
                                })),
                        ),
                ),
        )
        .child(list)
}

#[cfg(test)]
mod filter_tests {
    use super::*;
    fn repo() -> SourceRepository {
        SourceRepository {
            name: "PaliCAD".into(),
            full_name: "brayden/PaliCAD".into(),
            description: Some("3D modelling".into()),
            stars: 0,
            forks: 0,
            primary_language: Some("Dart".into()),
            is_private: false,
            is_fork: false,
            clone_url: String::new(),
            default_branch: String::new(),
            selected: true,
        }
    }
    #[test]
    fn search_matches_metadata_case_insensitively_and_filters_selection() {
        let repo = repo();
        assert!(matches_repository(&repo, "  PALICAD ", SourceFilter::All));
        assert!(matches_repository(&repo, "3d", SourceFilter::Selected));
        assert!(matches_repository(&repo, "dart", SourceFilter::All));
        assert!(!matches_repository(&repo, "other", SourceFilter::All));
        assert!(!matches_repository(&repo, "", SourceFilter::Unselected));
        assert!(matches_repository(&repo, "", SourceFilter::Selected));
    }
}

#[cfg(test)]
mod clone_review_tests {
    use super::{DestinationStatus, destination_status};

    #[test]
    fn destination_presence_is_reported_without_changing_files() {
        let root = tempfile::tempdir().unwrap();
        let destination = root.path().join("repo");
        assert_eq!(
            destination_status(&destination),
            DestinationStatus::Available
        );
        std::fs::create_dir(&destination).unwrap();
        assert_eq!(destination_status(&destination), DestinationStatus::Exists);
        assert!(destination.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn broken_symlink_is_not_reported_as_an_available_destination() {
        let root = tempfile::tempdir().unwrap();
        let destination = root.path().join("repo");
        std::os::unix::fs::symlink(root.path().join("missing"), &destination).unwrap();
        assert_eq!(destination_status(&destination), DestinationStatus::Exists);
    }
}
