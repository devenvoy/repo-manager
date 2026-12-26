//! Repository master/detail browser modeled on Fork/Tower & `docs/redesign-app.html`.

mod header;
mod rail;
mod tabs;
mod types;

pub(crate) use types::status_text;
pub use types::{
    EditorIconKind, ExternalEditor, LanguageBreakdownState, RepoInspectorTab, RepoRailFilter,
    RepositoryAction, RepositoryPresentation, available_editors, build_repository_presentation,
    build_repository_presentation_with_icon, is_app_installed, open_path_in_editor,
};

use crate::components::icons::{download_icon, refresh_icon};
use crate::components::motion_button::Button;
use crate::controllers::git_controller::GitActivity;
use crate::controllers::job_registry::{RepoClonePhase, RepoStateEntry};
use crate::repository_git::repository_owner;
use crate::styles::theme::is_dark_theme;
use crate::workspace::WorkspaceProject;
use crate::workspace_sources::RepoKey;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, UniformListScrollHandle, Window, black, div, px,
    white,
};
use header::{InspectorHeaderProps, render_inspector_header};
use rail::{RailProps, render_repo_rail};
use release_desk_git::CloneStatus;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use tabs::{
    render_action_notice, render_details_section, render_history_section, render_manage_section,
};
use types::{BadgeTone, VirtualRowData, format_age_minutes, row_activity};

#[allow(clippy::too_many_arguments)]
pub fn render_project_repository_status<
    T: 'static,
    FCheck: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FToggleAutoFetch: Fn(u128, &mut T, &mut Context<T>) + Copy + 'static,
    FCheckSelected: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FUpdate: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FPullAll: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FClone: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FRetryClone: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FRemoveIncomplete: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FCloneAll: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FSelect: Fn(RepoKey, &mut T, &mut Context<T>) + Copy + 'static,
    FOpen: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FBrowseSources: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FToggleCommits: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FToggleLanguages: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FToggleEditorMenu: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FSelectEditor: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FOpenInEditor: Fn(std::path::PathBuf, String, &mut T, &mut Context<T>) + Copy + 'static,
    FRepositoryAction: Fn(RepoKey, RepositoryAction, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
>(
    project: &WorkspaceProject,
    repos: &HashMap<RepoKey, RepoStateEntry>,
    clone_states: &HashMap<RepoKey, RepoClonePhase>,
    selected: Option<&RepoKey>,
    search_input: &Entity<InputState>,
    inspect_busy: bool,
    clone_busy: bool,
    check_completed: usize,
    check_total: usize,
    activity: Option<GitActivity>,
    pending: &HashSet<RepoKey>,
    visible_keys_sink: &Arc<Mutex<HashSet<RepoKey>>>,
    list_scroll: &UniformListScrollHandle,
    detail_scroll: &ScrollHandle,
    last_checked_at: Option<u64>,
    auto_fetch_enabled: bool,
    commits_collapsed: bool,
    languages_expanded: &HashSet<RepoKey>,
    language_breakdowns: &HashMap<RepoKey, LanguageBreakdownState>,
    selected_editor_id: &str,
    editors: &[ExternalEditor],
    editor_menu_open: bool,
    cx: &Context<T>,
    on_check: FCheck,
    on_toggle_auto_fetch: FToggleAutoFetch,
    on_check_selected: FCheckSelected,
    on_update: FUpdate,
    on_pull_all: FPullAll,
    on_clone: FClone,
    on_retry_clone: FRetryClone,
    on_remove_incomplete: FRemoveIncomplete,
    on_clone_all: FCloneAll,
    on_select: FSelect,
    on_open: FOpen,
    on_browse_sources: FBrowseSources,
    on_toggle_commits: FToggleCommits,
    on_toggle_languages: FToggleLanguages,
    on_toggle_editor_menu: FToggleEditorMenu,
    on_select_editor: FSelectEditor,
    on_open_in_editor: FOpenInEditor,
    on_repository_action: FRepositoryAction,
) -> impl IntoElement {
    let busy = inspect_busy || clone_busy;
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };

    let mut seen_keys = HashSet::new();
    let all_repositories: Vec<_> = project
        .sources
        .iter()
        .flat_map(|source| {
            source
                .repositories
                .iter()
                .filter(|repo| repo.selected)
                .map(move |repo| (project.repo_key(source, repo), source, repo))
        })
        .filter(|(key, _, _)| seen_keys.insert(key.clone()))
        .collect();

    if all_repositories.is_empty() {
        return div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .flex_1()
            .size_full()
            .gap_3()
            .p_6()
            .child(
                div()
                    .text_size(px(15.))
                    .font_semibold()
                    .child("No repositories tracked yet"),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(cx.theme().muted_foreground)
                    .child("Choose repositories in Sources to inspect status and history."),
            )
            .child(
                Button::new("repos-empty-browse-sources")
                    .label("Browse Sources")
                    .primary()
                    .on_click(
                        cx.listener(move |this, _, window, cx| on_browse_sources(this, window, cx)),
                    ),
            )
            .into_any_element();
    }

    let query = search_input.read(cx).value().trim().to_lowercase();
    let repositories: Vec<_> = all_repositories
        .iter()
        .filter(|(_, _, repo)| {
            query.is_empty()
                || repo.name.to_lowercase().contains(&query)
                || repo
                    .description
                    .as_ref()
                    .is_some_and(|d| d.to_lowercase().contains(&query))
        })
        .collect();

    let active_key = selected
        .filter(|key| repositories.iter().any(|(k, _, _)| k == *key))
        .cloned()
        .or_else(|| repositories.first().map(|(k, _, _)| k.clone()));

    let mut behind_count = 0usize;
    let mut issue_count = 0usize;
    let mut missing_count = 0usize;
    let mut rows = Vec::with_capacity(repositories.len());

    for (key, source, repo) in &all_repositories {
        let entry = repos.get(key);
        let status = entry.map(|e| e.status());
        if status.is_some_and(crate::repository_git::can_pull) {
            behind_count += 1;
        }
        if let Some(st) = status {
            match &st.state {
                Err(_) => issue_count += 1,
                Ok(s) => match s.status {
                    CloneStatus::Dirty
                    | CloneStatus::Diverged
                    | CloneStatus::Detached
                    | CloneStatus::Error => issue_count += 1,
                    CloneStatus::NotCloned => missing_count += 1,
                    _ => {}
                },
            }
        }
        let _ = (source, repo);
    }

    for (key, source, repo) in &repositories {
        let entry = repos.get(key);
        let status = entry.map(|e| e.status());
        let pres = entry.map(|e| e.presentation());
        let clone_phase = clone_states.get(key);
        let act = row_activity(activity, pending, key);

        let (badge_label, badge_tone) = if let Some(a) = act {
            (
                match a {
                    GitActivity::Inspecting => "Inspecting",
                    GitActivity::Pulling => "Pulling",
                    GitActivity::Checking => "Checking",
                }
                .to_string(),
                BadgeTone::Muted,
            )
        } else if matches!(clone_phase, Some(RepoClonePhase::Failed(_))) {
            ("Failed".to_string(), BadgeTone::Danger)
        } else if let Some(st) = status {
            match &st.state {
                Err(_) => ("Error".to_string(), BadgeTone::Danger),
                Ok(s) => match s.status {
                    CloneStatus::NotCloned => ("Remote".to_string(), BadgeTone::Muted),
                    CloneStatus::Behind if st.fetched => ("Behind".to_string(), BadgeTone::Warning),
                    CloneStatus::Behind => ("Update".to_string(), BadgeTone::Warning),
                    CloneStatus::Ahead => ("Ahead".to_string(), BadgeTone::Warning),
                    CloneStatus::Dirty => ("Dirty".to_string(), BadgeTone::Warning),
                    CloneStatus::Diverged => ("Diverged".to_string(), BadgeTone::Danger),
                    CloneStatus::Detached => ("Detached".to_string(), BadgeTone::Warning),
                    CloneStatus::OtherBranch => ("Branch".to_string(), BadgeTone::Muted),
                    CloneStatus::Error => ("Lock".to_string(), BadgeTone::Danger),
                    CloneStatus::Current if st.fetched => ("Clean".to_string(), BadgeTone::Success),
                    CloneStatus::Current => ("Local".to_string(), BadgeTone::Muted),
                },
            }
        } else {
            ("—".to_string(), BadgeTone::Muted)
        };

        rows.push(VirtualRowData {
            key: key.clone(),
            name: repo.name.clone(),
            owner_handle: repository_owner(source, repo).to_string(),
            provider: source.provider.clone(),
            default_branch: if repo.default_branch.is_empty() {
                "main".to_string()
            } else {
                repo.default_branch.clone()
            },
            icon_path: pres.and_then(|p| p.icon_path.clone()),
            version_tag: pres.and_then(|p| p.version_tag.clone()),
            badge_label,
            badge_tone,
            is_active: active_key.as_ref() == Some(key),
        });
    }

    let rail = render_repo_rail(
        RailProps {
            rows,
            total_count: all_repositories.len(),
            behind_count,
            issue_count,
            search_input,
            list_scroll,
            visible_keys_sink,
        },
        cx,
        on_select,
    );

    let inspector = if let Some(ref sel_key) = active_key {
        let Some((key, source, repo)) = all_repositories.iter().find(|(k, _, _)| k == sel_key)
        else {
            return div().into_any_element();
        };
        let entry = repos.get(key);
        let status = entry.map(|e| e.status());
        let pres = entry.map(|e| e.presentation());
        let clone_phase = clone_states.get(key);
        let act = row_activity(activity, pending, key);
        let owner = repository_owner(source, repo).to_string();
        let local_path = crate::repository_git::resolve_target_path(
            &project.directory,
            project.disk_layout,
            &owner,
            &repo.name,
        );
        let present = pres.is_some_and(|p| p.present);
        let commits = pres.map(|p| p.recent_commits.as_slice()).unwrap_or(&[]);
        let (status_label, _, _) = status_text(status);

        let header = render_inspector_header(
            InspectorHeaderProps {
                key: key.clone(),
                name: repo.name.clone(),
                owner,
                provider: source.provider.clone(),
                branch: if repo.default_branch.is_empty() {
                    "main".to_string()
                } else {
                    repo.default_branch.clone()
                },
                version_tag: pres.and_then(|p| p.version_tag.clone()),
                language: repo.primary_language.clone(),
                is_private: repo.is_private,
                icon_path: pres.and_then(|p| p.icon_path.as_deref()),
                browser_url: source.repository_browser_url(repo),
                local_path: local_path.clone(),
                present,
                status,
                clone_phase,
                activity: act,
                busy,
                selected_editor_id,
                editors,
                editor_menu_open,
            },
            cx,
            on_check_selected,
            on_update,
            on_clone,
            on_retry_clone,
            on_open,
            on_toggle_editor_menu,
            on_select_editor,
            on_open_in_editor,
            on_repository_action,
        );

        let mut body_inner = div().w_full().max_w(px(780.)).flex().flex_col().gap_3();

        if let Some(notice) = render_action_notice(
            key,
            status,
            busy,
            cx,
            on_remove_incomplete,
            on_repository_action,
        ) {
            body_inner = body_inner.child(notice);
        }

        body_inner = body_inner
            .child(render_history_section(
                commits,
                present,
                commits_collapsed,
                cx,
                on_toggle_commits,
            ))
            .child(render_details_section(
                key,
                repo.description.as_deref().unwrap_or(""),
                local_path,
                present,
                repo.primary_language.as_deref(),
                languages_expanded.contains(key),
                language_breakdowns.get(key),
                cx,
                on_toggle_languages,
                on_open_in_editor,
            ))
            .child(render_manage_section(
                key,
                present,
                busy,
                cx,
                on_repository_action,
            ));

        let body_scroll = div()
            .id("repo-inspector-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(detail_scroll)
            .px_5()
            .py_3p5()
            .pb_8()
            .child(body_inner);

        let checked_label = if inspect_busy && check_total > 0 {
            format!("Checking {check_completed}/{check_total}…")
        } else if let Some(ts) = last_checked_at {
            format!("Checked {}", format_age_minutes(ts))
        } else {
            status_label.to_string()
        };

        let mut foot_right = div().flex().items_center().gap_2();
        let pid = project.id;
        foot_right = foot_right.child(
            Button::new("repo-foot-autofetch")
                .label(if auto_fetch_enabled {
                    "Auto-fetch: On"
                } else {
                    "Auto-fetch: Off"
                })
                .ghost()
                .on_click(cx.listener(move |this, _, _, cx| on_toggle_auto_fetch(pid, this, cx))),
        );
        if behind_count > 0 {
            foot_right = foot_right.child(
                Button::new("repo-foot-pull-all")
                    .icon(download_icon())
                    .label(format!("Pull ({behind_count})"))
                    .outline()
                    .disabled(busy)
                    .on_click(
                        cx.listener(move |this, _, window, cx| on_pull_all(this, window, cx)),
                    ),
            );
        }
        if missing_count > 0 {
            foot_right = foot_right.child(
                Button::new("repo-foot-clone-all")
                    .label(format!("Clone ({missing_count})"))
                    .outline()
                    .disabled(busy)
                    .on_click(
                        cx.listener(move |this, _, window, cx| on_clone_all(this, window, cx)),
                    ),
            );
        }
        foot_right = foot_right.child(
            Button::new("repo-foot-check")
                .icon(refresh_icon())
                .label("Check")
                .ghost()
                .disabled(busy)
                .on_click(cx.listener(move |this, _, window, cx| on_check(this, window, cx))),
        );

        let footer = div()
            .h(px(30.))
            .px_4()
            .border_t_1()
            .border_color(divider)
            .bg(cx.theme().secondary)
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .flex_shrink_0()
            .text_size(px(10.5))
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .truncate()
                    .child("↑↓ Navigate · ⌘, Settings · ⌘K Jump")
                    .child(checked_label),
            )
            .child(foot_right);

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .debug_selector(|| "repo-detail-panel".into())
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(body_scroll)
                    .vertical_scrollbar(detail_scroll),
            )
            .child(footer)
            .into_any_element()
    } else {
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.5))
            .text_color(cx.theme().muted_foreground)
            .debug_selector(|| "repo-detail-panel".into())
            .child("Select a repository to inspect.")
            .into_any_element()
    };

    div()
        .flex()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .child(rail)
        .child(inspector)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::types::{can_review_clone, row_activity};
    use super::*;
    use release_desk_git::{CloneState, CloneStatus, DestinationKind};

    #[test]
    fn pull_activity_is_scoped_to_pending_repositories() {
        let key_a = RepoKey::new("github", "github.com", "owner", "alpha");
        let key_b = RepoKey::new("github", "github.com", "owner", "beta");
        let pending = HashSet::from([key_a.clone()]);
        assert_eq!(
            row_activity(Some(GitActivity::Pulling), &pending, &key_a),
            Some(GitActivity::Pulling)
        );
        assert_eq!(
            row_activity(Some(GitActivity::Pulling), &pending, &key_b),
            None
        );
        assert_eq!(row_activity(None, &pending, &key_a), None);
    }

    fn status(state: CloneStatus, fetched: bool) -> crate::repository_git::RepositoryStatus {
        crate::repository_git::RepositoryStatus {
            key: RepoKey::new("github", "github.com", "owner", "repo"),
            destination: if state == CloneStatus::NotCloned {
                DestinationKind::Missing
            } else {
                DestinationKind::GitRepo
            },
            state: Ok(CloneState {
                status: state,
                branch: None,
                local_revision: Some("local".into()),
                remote_revision: Some("remote".into()),
                message: None,
            }),
            fetched,
        }
    }

    #[test]
    fn update_action_requires_fresh_check_and_behind_state() {
        assert!(!status_text(None).2);
        assert!(!status_text(Some(&status(CloneStatus::Behind, false))).2);
        assert!(status_text(Some(&status(CloneStatus::Behind, true))).2);
        assert!(!status_text(Some(&status(CloneStatus::Dirty, true))).2);
        assert!(!status_text(Some(&status(CloneStatus::Current, true))).2);
    }

    #[test]
    fn clone_review_requires_observed_missing_clone() {
        assert!(!can_review_clone(None));
        assert!(can_review_clone(Some(&status(
            CloneStatus::NotCloned,
            false
        ))));
        assert!(!can_review_clone(Some(&status(CloneStatus::Current, true))));
        assert!(!can_review_clone(Some(&status(CloneStatus::Error, false))));
    }

    #[test]
    fn local_and_fetched_states_have_distinct_labels() {
        assert_eq!(
            status_text(Some(&status(CloneStatus::Current, false))).0,
            "Check for updates"
        );
        assert_eq!(
            status_text(Some(&status(CloneStatus::Current, true))).0,
            "Up to date"
        );
        assert_eq!(
            status_text(Some(&status(CloneStatus::Behind, false))).0,
            "Update shown at last check"
        );
        let mut empty = status(CloneStatus::Current, true);
        empty.state.as_mut().unwrap().local_revision = None;
        assert_eq!(status_text(Some(&empty)).0, "No commits published");
        empty.fetched = false;
        assert_eq!(status_text(Some(&empty)).0, "No local commits");
    }

    #[test]
    fn external_editor_detection_and_fallback() {
        assert!(is_app_installed("Finder"));
        assert!(is_app_installed("Terminal"));
        assert!(!is_app_installed("DefinitelyNonExistentApp12345XYZ"));

        let editors = available_editors();
        assert!(!editors.is_empty());
        assert!(editors.iter().any(|e| e.id == "finder"));
        assert!(editors.iter().any(|e| e.id == "terminal"));
    }
}
