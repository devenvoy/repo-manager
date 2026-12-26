//! Domain types, editor discovery, presentation builder, and status labels for Repositories view.

use crate::colors::rgb;
use crate::components::icons::{
    UiIcon, android_icon, code_icon, folder_icon, hammer_icon, terminal_icon,
};
use crate::controllers::git_controller::GitActivity;
use crate::icon_catalog::{Language, LanguageColor};
use crate::modules::repo_cache::now_unix_secs;
use crate::repository_git::{RepositoryStatus, repository_owner};
use crate::workspace::WorkspaceProject;
use crate::workspace_sources::RepoKey;
use release_desk_git::CloneStatus;
use release_desk_store::source_fetcher::LanguageUsage;

/// The state of an on-demand repository language request.
#[derive(Clone, Debug, PartialEq)]
pub enum LanguageBreakdownState {
    Loading,
    Loaded(Vec<LanguageUsage>),
    Error(String),
}

pub(super) fn row_activity(
    activity: Option<GitActivity>,
    pending: &std::collections::HashSet<RepoKey>,
    key: &RepoKey,
) -> Option<GitActivity> {
    activity.filter(|_| pending.contains(key))
}

pub(super) fn language_color(name: &str) -> gpui_kit::Rgba {
    rgb(Language::from_name(name)
        .map_or(LanguageColor::Unknown, Language::color)
        .rgb())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorIconKind {
    VsCode,
    Cursor,
    Xcode,
    AndroidStudio,
    Zed,
    Terminal,
    Finder,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalEditor {
    pub id: &'static str,
    pub name: &'static str,
    pub app_name: &'static str,
    pub icon_kind: EditorIconKind,
}

#[derive(Clone, Debug, Default)]
pub struct RepositoryPresentation {
    pub icon_path: Option<std::path::PathBuf>,
    pub version_tag: Option<String>,
    pub latest_snapshot: Option<release_desk_store::workspace_releases::WorkspaceRelease>,
    pub present: bool,
    pub recent_commits: Vec<crate::repository_git::GitCommit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepositoryAction {
    RemoveFromProject,
    DeleteFromDisk,
    RemoveAndDelete,
    RefreshIndex,
    RemoveStaleLocks,
}

/// Filter tabs inside the Repositories rail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepoRailFilter {
    #[default]
    All,
    Behind,
    Issues,
    Clean,
}

/// Inspector sub-tabs matching `docs/redesign-app.html`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepoInspectorTab {
    #[default]
    History,
    Details,
    Manage,
}

/// Build one row's local presentation so it can be delivered with its status.
pub fn build_repository_presentation(
    project: &WorkspaceProject,
    source_index: usize,
    repo_index: usize,
) -> Option<RepositoryPresentation> {
    build_repository_presentation_with_icon(project, source_index, repo_index, None, true)
}

/// Build one row's presentation reusing an optional preloaded icon path and skipping eager `git log -15`
/// during batch inspections (commits stay lazy on selected repository only).
pub fn build_repository_presentation_with_icon(
    project: &WorkspaceProject,
    source_index: usize,
    repo_index: usize,
    preloaded_icon: Option<std::path::PathBuf>,
    include_commits: bool,
) -> Option<RepositoryPresentation> {
    let total_t = crate::modules::perf_trace::start();
    let source = project.sources.get(source_index)?;
    let repo = source.repositories.get(repo_index)?;
    let t = crate::modules::perf_trace::start();
    let repo_dir = crate::repository_git::resolve_target_path(
        &project.directory,
        project.disk_layout,
        repository_owner(source, repo),
        &repo.name,
    );
    let resolve_path_ns = crate::modules::perf_trace::elapsed_ns(t);
    let t = crate::modules::perf_trace::start();
    let icon_path = preloaded_icon.or_else(|| {
        crate::modules::icon_agent::resolve_icon_for(
            Some(&project.directory),
            source.provider.as_str(),
            repository_owner(source, repo),
            &repo.name,
        )
    });
    let icon_resolve_ns = crate::modules::perf_trace::elapsed_ns(t);
    let t = crate::modules::perf_trace::start();
    let latest_snapshot = release_desk_store::workspace_releases::load_snapshot_releases(
        &project.directory,
        &repo.name,
    )
    .and_then(|mut releases| {
        if releases.is_empty() {
            None
        } else {
            Some(releases.remove(0))
        }
    });
    let cached_release_ns = crate::modules::perf_trace::elapsed_ns(t);
    let version_tag = latest_snapshot
        .as_ref()
        .map(|release| release.tag_name.clone());
    let t = crate::modules::perf_trace::start();
    let present =
        release_desk_git::classify_destination(&project.directory, &repo_dir).is_git_repo();
    let present_check_ns = crate::modules::perf_trace::elapsed_ns(t);
    let t = crate::modules::perf_trace::start();
    let recent_commits = if present && include_commits {
        crate::repository_git::load_recent_commits(&repo_dir, 15)
    } else {
        Vec::new()
    };
    let recent_commits_ns = crate::modules::perf_trace::elapsed_ns(t);
    if total_t.is_some() {
        crate::modules::perf_trace::store_presentation(
            crate::modules::perf_trace::PresentationTimings {
                resolve_path_ns,
                icon_resolve_ns,
                cached_release_ns,
                present_check_ns,
                recent_commits_ns,
                total_ns: crate::modules::perf_trace::elapsed_ns(total_t),
            },
        );
    }
    Some(RepositoryPresentation {
        icon_path,
        version_tag,
        latest_snapshot,
        present,
        recent_commits,
    })
}

pub fn is_app_installed(app_name: &str) -> bool {
    if app_name == "Finder" || app_name == "Terminal" {
        return true;
    }
    let paths = [
        format!("/Applications/{app_name}.app"),
        format!("/Applications/Utilities/{app_name}.app"),
        format!("/System/Applications/{app_name}.app"),
        format!("/System/Applications/Utilities/{app_name}.app"),
    ];
    for p in &paths {
        if std::path::Path::new(p).exists() {
            return true;
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let user_app = format!("{home}/Applications/{app_name}.app");
        if std::path::Path::new(&user_app).exists() {
            return true;
        }
    }
    false
}

pub fn available_editors() -> Vec<ExternalEditor> {
    static AVAILABLE_EDITORS: std::sync::OnceLock<Vec<ExternalEditor>> = std::sync::OnceLock::new();
    AVAILABLE_EDITORS.get_or_init(discover_editors).clone()
}

fn discover_editors() -> Vec<ExternalEditor> {
    let all = [
        ExternalEditor {
            id: "vscode",
            name: "Visual Studio Code",
            app_name: "Visual Studio Code",
            icon_kind: EditorIconKind::VsCode,
        },
        ExternalEditor {
            id: "cursor",
            name: "Cursor",
            app_name: "Cursor",
            icon_kind: EditorIconKind::Cursor,
        },
        ExternalEditor {
            id: "xcode",
            name: "Xcode",
            app_name: "Xcode",
            icon_kind: EditorIconKind::Xcode,
        },
        ExternalEditor {
            id: "android-studio",
            name: "Android Studio",
            app_name: "Android Studio",
            icon_kind: EditorIconKind::AndroidStudio,
        },
        ExternalEditor {
            id: "zed",
            name: "Zed",
            app_name: "Zed",
            icon_kind: EditorIconKind::Zed,
        },
        ExternalEditor {
            id: "iterm",
            name: "iTerm",
            app_name: "iTerm",
            icon_kind: EditorIconKind::Terminal,
        },
        ExternalEditor {
            id: "terminal",
            name: "Terminal",
            app_name: "Terminal",
            icon_kind: EditorIconKind::Terminal,
        },
        ExternalEditor {
            id: "finder",
            name: "Finder",
            app_name: "Finder",
            icon_kind: EditorIconKind::Finder,
        },
    ];

    let installed: Vec<_> = all
        .into_iter()
        .filter(|e| is_app_installed(e.app_name))
        .collect();

    if installed.is_empty() {
        vec![
            ExternalEditor {
                id: "finder",
                name: "Finder",
                app_name: "Finder",
                icon_kind: EditorIconKind::Finder,
            },
            ExternalEditor {
                id: "terminal",
                name: "Terminal",
                app_name: "Terminal",
                icon_kind: EditorIconKind::Terminal,
            },
        ]
    } else {
        installed
    }
}

pub fn open_path_in_editor(path: &std::path::Path, editor_id: &str) {
    let editors = available_editors();
    let editor = editors.iter().find(|e| e.id == editor_id);
    let app_name = editor.map(|e| e.app_name).unwrap_or(editor_id);

    if app_name == "Finder" {
        let _ = std::process::Command::new("open").arg(path).spawn();
    } else {
        let _ = std::process::Command::new("open")
            .args(["-a", app_name])
            .arg(path)
            .spawn();
    }
}

pub(super) fn editor_icon(kind: EditorIconKind) -> UiIcon {
    match kind {
        EditorIconKind::VsCode | EditorIconKind::Cursor | EditorIconKind::Zed => code_icon(),
        EditorIconKind::Xcode => hammer_icon(),
        EditorIconKind::AndroidStudio => android_icon(),
        EditorIconKind::Terminal => terminal_icon(),
        EditorIconKind::Finder => folder_icon(),
    }
}

pub(crate) fn status_text(status: Option<&RepositoryStatus>) -> (&'static str, String, bool) {
    match status {
        None => (
            "Not checked",
            "Local status has not been inspected yet.".into(),
            false,
        ),
        Some(status) => match &status.state {
            Err(error) => ("Check failed", error.clone(), false),
            Ok(state) => {
                let label = match state.status {
                    CloneStatus::NotCloned => "Not cloned",
                    CloneStatus::Current if state.local_revision.is_none() && status.fetched => {
                        "No commits published"
                    }
                    CloneStatus::Current if state.local_revision.is_none() => "No local commits",
                    CloneStatus::Current if status.fetched => "Up to date",
                    CloneStatus::Current => "Check for updates",
                    CloneStatus::Behind if status.fetched => "Update available",
                    CloneStatus::Behind => "Update shown at last check",
                    CloneStatus::Ahead => "Local commits ahead",
                    CloneStatus::Diverged => "Branches diverged",
                    CloneStatus::Dirty => "Uncommitted changes",
                    CloneStatus::Detached => "Detached HEAD",
                    CloneStatus::OtherBranch => "Different branch",
                    CloneStatus::Error => "Needs attention",
                };
                let detail = state.message.clone().unwrap_or_else(|| {
                    match state.status {
                        CloneStatus::NotCloned => {
                            "No local copy exists at the project destination.".into()
                        }
                        CloneStatus::Dirty => {
                            "Commit or stash local changes before updating this repository.".into()
                        }
                        CloneStatus::Detached => {
                            "Check out the default branch before updating this repository.".into()
                        }
                        CloneStatus::OtherBranch => {
                            "Switch to the default branch before updating this repository.".into()
                        }
                        CloneStatus::Ahead => {
                            "The local branch has commits not present in the last fetched remote."
                                .into()
                        }
                        CloneStatus::Diverged => {
                            "Local and remote branches have different commits; resolve them in Git before updating."
                                .into()
                        }
                        _ if status.fetched => "Compared with the latest fetched origin.".into(),
                        _ => "Local status only; remote has not been checked.".into(),
                    }
                });
                (label, detail, crate::repository_git::can_pull(status))
            }
        },
    }
}

#[cfg(test)]
pub(crate) fn can_review_clone(status: Option<&RepositoryStatus>) -> bool {
    status.is_some_and(|status| {
        status
            .state
            .as_ref()
            .is_ok_and(|state| state.status == CloneStatus::NotCloned)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BadgeTone {
    Success,
    Warning,
    Danger,
    Muted,
}

pub(super) fn format_age_minutes(ts: u64) -> String {
    let elapsed = now_unix_secs().saturating_sub(ts);
    if elapsed < 60 {
        "just now".to_string()
    } else if elapsed < 3600 {
        format!("{}m ago", elapsed / 60)
    } else if elapsed < 86_400 {
        format!("{}h ago", elapsed / 3600)
    } else {
        format!("{}d ago", elapsed / 86_400)
    }
}

#[derive(Clone)]
pub(super) struct VirtualRowData {
    pub key: RepoKey,
    pub name: String,
    pub owner_handle: String,
    pub provider: String,
    pub default_branch: String,
    pub icon_path: Option<std::path::PathBuf>,
    pub version_tag: Option<String>,
    pub badge_label: String,
    pub badge_tone: BadgeTone,
    pub is_active: bool,
}
