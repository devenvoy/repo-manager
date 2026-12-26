//! Domain types, editor discovery, presentation builder, and status helpers for Repositories view.

use crate::colors::rgb;
use crate::components::icons::{
    UiIcon, android_icon, code_icon, folder_icon, hammer_icon, terminal_icon,
};
use crate::controllers::git_controller::GitActivity;
use crate::controllers::job_registry::RepoClonePhase;
use crate::icon_catalog::{Language, LanguageColor};
use crate::modules::repo_cache::now_unix_secs;
use crate::repository_git::{RepositoryStatus, repository_owner};
use crate::workspace::WorkspaceProject;
use crate::workspace_sources::RepoKey;
use gpui_kit::{App, Window};
use release_desk_git::CloneStatus;
use release_desk_store::source_fetcher::LanguageUsage;
use std::path::PathBuf;
use std::rc::Rc;

pub(super) type ActionCb = Rc<dyn Fn(&mut Window, &mut App)>;
pub(super) type ProjectIdCb = Rc<dyn Fn(u128, &mut Window, &mut App)>;
pub(super) type RepoKeyCb = Rc<dyn Fn(RepoKey, &mut Window, &mut App)>;
pub(super) type StringCb = Rc<dyn Fn(String, &mut Window, &mut App)>;
pub(super) type OpenInEditorCb = Rc<dyn Fn(PathBuf, String, &mut Window, &mut App)>;
pub(super) type RepoActionCb = Rc<dyn Fn(RepoKey, RepositoryAction, &mut Window, &mut App)>;
pub(super) type RailFilterCb = Rc<dyn Fn(RepoRailFilter, &mut Window, &mut App)>;
pub(super) type InspectorTabCb = Rc<dyn Fn(RepoInspectorTab, &mut Window, &mut App)>;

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

/// Normalize up to `max_items` language usages so stacked bar widths never exceed `1.0`.
pub(super) fn build_language_bar_segments(
    usages: &[LanguageUsage],
    max_items: usize,
) -> Vec<(&LanguageUsage, f32)> {
    let shown: Vec<_> = usages
        .iter()
        .filter(|u| u.percentage > 0.0)
        .take(max_items)
        .collect();
    if shown.is_empty() {
        return Vec::new();
    }
    let total: f64 = shown.iter().map(|u| u.percentage.max(0.0)).sum();
    if total <= f64::EPSILON {
        return Vec::new();
    }
    shown
        .into_iter()
        .map(|u| {
            let ratio = (u.percentage.max(0.0) / total) as f32;
            (u, ratio.clamp(0.0, 1.0))
        })
        .collect()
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

impl ExternalEditor {
    /// Concise button label keeping narrow inspector headers legible while menus show `name`.
    pub fn short_name(&self) -> &'static str {
        match self.id {
            "vscode" => "VS Code",
            "android-studio" => "Android Studio",
            _ => self.name,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RepositoryPresentation {
    pub icon_path: Option<PathBuf>,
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

impl RepoRailFilter {
    pub(super) fn matches(self, bucket: RepoHealthBucket) -> bool {
        match self {
            Self::All => true,
            Self::Behind => bucket == RepoHealthBucket::Behind,
            Self::Issues => bucket == RepoHealthBucket::Issue,
            Self::Clean => bucket == RepoHealthBucket::Clean,
        }
    }
}

/// Coarse triage bucket used for rail filtering and summary counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RepoHealthBucket {
    Behind,
    Issue,
    Clean,
    Missing,
    Other,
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
    preloaded_icon: Option<PathBuf>,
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

/// True when the repository has recorded stale lock files or a Git lock error message.
pub(super) fn is_stale_lock(status: Option<&RepositoryStatus>, stale_locks: &[String]) -> bool {
    if !stale_locks.is_empty() {
        return true;
    }
    status.is_some_and(|st| {
        st.state.as_ref().is_ok_and(|s| {
            s.status == CloneStatus::Error
                && s.message
                    .as_deref()
                    .is_some_and(|m| m.to_ascii_lowercase().contains("lock"))
        })
    })
}

/// Compact ahead/behind readout (e.g. `↓4`, `↑2`, `↑1 ↓3`).
pub(super) fn format_ahead_behind(ahead: Option<u32>, behind: Option<u32>) -> Option<String> {
    match (ahead.unwrap_or(0), behind.unwrap_or(0)) {
        (0, 0) => None,
        (a, 0) => Some(format!("↑{a}")),
        (0, b) => Some(format!("↓{b}")),
        (a, b) => Some(format!("↑{a} ↓{b}")),
    }
}

/// Classify a repository into a single triage bucket consistent across rail filters and counts.
pub(super) fn classify_health_bucket(
    status: Option<&RepositoryStatus>,
    clone_phase: Option<&RepoClonePhase>,
    stale_locks: &[String],
) -> RepoHealthBucket {
    if matches!(clone_phase, Some(RepoClonePhase::Failed(_))) || is_stale_lock(status, stale_locks)
    {
        return RepoHealthBucket::Issue;
    }
    let Some(st) = status else {
        return RepoHealthBucket::Other;
    };
    match &st.state {
        Err(_) => RepoHealthBucket::Issue,
        Ok(s) => match s.status {
            CloneStatus::Behind if st.fetched => RepoHealthBucket::Behind,
            CloneStatus::Dirty
            | CloneStatus::Diverged
            | CloneStatus::Detached
            | CloneStatus::Error => RepoHealthBucket::Issue,
            CloneStatus::Current if st.fetched => RepoHealthBucket::Clean,
            CloneStatus::NotCloned => RepoHealthBucket::Missing,
            _ => RepoHealthBucket::Other,
        },
    }
}

/// Derive the rail row status badge text and semantic tone.
pub(super) fn derive_rail_badge(
    activity: Option<GitActivity>,
    clone_phase: Option<&RepoClonePhase>,
    status: Option<&RepositoryStatus>,
    ahead_count: Option<u32>,
    behind_count: Option<u32>,
    stale_locks: &[String],
) -> (String, BadgeTone) {
    if let Some(a) = activity {
        let label = match a {
            GitActivity::Inspecting => "Inspecting",
            GitActivity::Pulling => "Pulling",
            GitActivity::Checking => "Checking",
        };
        return (label.to_string(), BadgeTone::Muted);
    }
    if matches!(clone_phase, Some(RepoClonePhase::Failed(_))) {
        return ("Failed".to_string(), BadgeTone::Danger);
    }
    if is_stale_lock(status, stale_locks) {
        return ("Lock".to_string(), BadgeTone::Danger);
    }
    let Some(st) = status else {
        return ("—".to_string(), BadgeTone::Muted);
    };
    match &st.state {
        Err(_) => ("Error".to_string(), BadgeTone::Danger),
        Ok(s) => match s.status {
            CloneStatus::NotCloned => ("Remote".to_string(), BadgeTone::Muted),
            CloneStatus::Behind => {
                let label = behind_count
                    .filter(|&n| n > 0)
                    .map_or_else(|| "Behind".to_string(), |n| format!("↓{n}"));
                (label, BadgeTone::Warning)
            }
            CloneStatus::Ahead => {
                let label = ahead_count
                    .filter(|&n| n > 0)
                    .map_or_else(|| "Ahead".to_string(), |n| format!("↑{n}"));
                (label, BadgeTone::Warning)
            }
            CloneStatus::Diverged => {
                let label = format_ahead_behind(ahead_count, behind_count)
                    .unwrap_or_else(|| "Diverged".to_string());
                (label, BadgeTone::Danger)
            }
            CloneStatus::Dirty => ("Dirty".to_string(), BadgeTone::Warning),
            CloneStatus::Detached => ("Detached".to_string(), BadgeTone::Warning),
            CloneStatus::OtherBranch => ("Branch".to_string(), BadgeTone::Muted),
            CloneStatus::Error => ("Error".to_string(), BadgeTone::Danger),
            CloneStatus::Current if st.fetched => ("Clean".to_string(), BadgeTone::Success),
            CloneStatus::Current => ("Local".to_string(), BadgeTone::Muted),
        },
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
    pub branch: String,
    pub icon_path: Option<PathBuf>,
    pub version_tag: Option<String>,
    pub badge_label: String,
    pub badge_tone: BadgeTone,
    pub is_active: bool,
}

/// Owned snapshot of the single selected repository for rendering inside `RenderOnce`.
#[derive(Clone)]
pub(super) struct InspectorSnapshot {
    pub key: RepoKey,
    pub name: String,
    pub owner: String,
    pub provider: String,
    pub branch: String,
    pub version_tag: Option<String>,
    pub language: Option<String>,
    pub description: String,
    pub is_private: bool,
    pub icon_path: Option<PathBuf>,
    pub browser_url: Option<String>,
    pub local_path: PathBuf,
    pub present: bool,
    pub status: Option<RepositoryStatus>,
    pub clone_phase: Option<RepoClonePhase>,
    pub activity: Option<GitActivity>,
    pub ahead_count: Option<u32>,
    pub behind_count: Option<u32>,
    pub local_sha: Option<String>,
    pub remote_sha: Option<String>,
    pub stale_locks: Vec<String>,
    pub stale_index_suspected: bool,
    pub dirty_tracked: Option<bool>,
    pub has_untracked: Option<bool>,
    pub can_pull_clean: bool,
    pub commits: Vec<crate::repository_git::GitCommit>,
    pub languages_expanded: bool,
    pub language_state: Option<LanguageBreakdownState>,
    pub last_checked_at: Option<u64>,
}

/// Rail counts computed across all tracked repositories before filtering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct RailCounts {
    pub total: usize,
    pub behind: usize,
    pub issues: usize,
    pub clean: usize,
    pub missing: usize,
}
