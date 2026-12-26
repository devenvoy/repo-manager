//! Project Summary / Overview page: bounded 2-column triage & snapshot view.
//!
//! Pure presentation modeling (`build_overview_model`) is kept independent from GPUI and
//! filesystem I/O so every workspace state is deterministically testable.

use crate::components::avatar::repo_icon;
use crate::components::badge::tabular_nums;
use crate::components::icons::{check_icon, download_icon, plus_icon, refresh_icon};
use crate::components::motion_button::Button;
use crate::controllers::job_registry::{ProjectRuntimeState, RepoStateEntry};
use crate::styles::CssExt as _;
use crate::styles::theme::{is_dark_theme, metrics};
use crate::workspace::{ProjectSection, WorkspaceProject};
use crate::workspace_releases::ReleaseViewState;
use crate::workspace_sources::RepoKey;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{
    AnyElement, Context, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use release_desk_core::project::DiskLayout;
use release_desk_git::CloneStatus;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ATTENTION_ITEMS: usize = 6;
const TWO_COL_BREAKPOINT_PX: f32 = 780.;
const EMPTY_CARD_MAX_W: f32 = 560.;

/// Presence of the local `.release-desk/data.json` (or legacy root `data.json`) backup file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackupSnapshotState {
    Present(&'static str),
    Missing,
}

/// Lightweight local disk state captured once at the UI boundary before building the view model.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProjectDiskState {
    pub directory_exists: bool,
    pub backup: BackupSnapshotState,
}

impl Default for ProjectDiskState {
    fn default() -> Self {
        Self {
            directory_exists: true,
            backup: BackupSnapshotState::Missing,
        }
    }
}

/// Performs lightweight stat checks for the selected project folder and backup snapshot.
pub fn detect_project_disk_state(directory: &Path) -> ProjectDiskState {
    let directory_exists = directory.is_dir();
    if !directory_exists {
        return ProjectDiskState {
            directory_exists: false,
            backup: BackupSnapshotState::Missing,
        };
    }

    let backup = if directory.join(".release-desk").join("data.json").is_file() {
        BackupSnapshotState::Present(".release-desk/data.json")
    } else if directory.join("data.json").is_file() {
        BackupSnapshotState::Present("data.json")
    } else {
        BackupSnapshotState::Missing
    };

    ProjectDiskState {
        directory_exists: true,
        backup,
    }
}

/// High-level state driving layout composition and visual quietness.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OverviewStage {
    MissingFolder,
    EmptyNoSources,
    EmptyNoRepos,
    NeedsAttention,
    Unchecked,
    Healthy,
}

/// Semantic severity used for notices, dots, and triage button hierarchy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OverviewSeverity {
    Danger,
    Warning,
    Neutral,
}

/// Action kind for one row inside `Needs Attention`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttentionKind {
    StaleLock,
    Incomplete,
    CheckFailed,
    DirtyTree,
    Diverged,
    Detached,
    Behind,
    UnclonedSummary,
}

impl AttentionKind {
    const fn priority(self) -> u8 {
        match self {
            Self::StaleLock => 0,
            Self::Incomplete => 1,
            Self::CheckFailed => 2,
            Self::DirtyTree => 3,
            Self::Diverged => 4,
            Self::Detached => 5,
            Self::Behind => 6,
            Self::UnclonedSummary => 7,
        }
    }
}

/// One actionable row in the `Needs Attention` card.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AttentionItem {
    pub key: Option<RepoKey>,
    pub kind: AttentionKind,
    pub severity: OverviewSeverity,
    pub repo_name: String,
    pub icon_path: Option<PathBuf>,
    pub title: String,
    pub subtitle: String,
    pub subtitle_mono: bool,
    pub action_label: &'static str,
    behind_rank: u32,
}

/// Single-line banner shown ONLY when action is required.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OverviewNotice {
    pub severity: OverviewSeverity,
    pub message: String,
    pub show_open_repos: bool,
}

/// Right-hand `Releases & installers` snapshot row state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseSnapshotView {
    pub title: String,
    pub subtitle: String,
    pub has_update: bool,
}

/// Contextual primary/secondary action shown in the top 42px toolbar on Summary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OverviewToolbarAction {
    None,
    EditSetup,
    PullUpdates { count: usize },
    CheckUpdates { busy: bool },
}

/// Pre-formatted, immutable presentation model for Page #5 (Project Summary / Overview).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OverviewModel {
    pub stage: OverviewStage,
    pub notice: Option<OverviewNotice>,
    pub attention_items: Vec<AttentionItem>,
    pub attention_total: usize,
    pub overflow_count: usize,
    pub pullable_count: usize,
    pub stale_lock_count: usize,
    pub issue_count: usize,
    pub dirty_count: usize,
    pub behind_count: usize,
    pub uncloned_count: usize,
    pub clean_count: usize,
    pub release_update_count: usize,
    pub selected_repos: usize,
    pub discovered_repos: usize,
    pub sources_count: usize,
    pub layout_label: &'static str,
    pub short_path: String,
    pub full_path: String,
    pub last_checked_label: Option<String>,
    pub release_snapshot: ReleaseSnapshotView,
    pub backup: BackupSnapshotState,
    pub directory_exists: bool,
    pub check_busy: bool,
    pub toolbar_action: OverviewToolbarAction,
}

/// Input bundle passed to [`build_overview_model`].
pub struct OverviewInput<'a> {
    pub project: &'a WorkspaceProject,
    pub runtime: Option<&'a ProjectRuntimeState>,
    pub release_state: &'a ReleaseViewState,
    pub disk_state: ProjectDiskState,
    pub installer_extension: &'a str,
    pub check_busy: bool,
    pub home: Option<&'a Path>,
    pub now_unix: u64,
}

/// Builds a pure, deterministic [`OverviewModel`] from project, runtime, and release state.
pub fn build_overview_model(input: OverviewInput<'_>) -> OverviewModel {
    let project = input.project;
    let sources_count = project.sources.len();
    let discovered_repos: usize = project.sources.iter().map(|s| s.repositories.len()).sum();
    let selected_repos: usize = project
        .sources
        .iter()
        .flat_map(|s| &s.repositories)
        .filter(|r| r.selected)
        .count();
    let layout_label = match project.disk_layout {
        DiskLayout::Grouped => "Grouped",
        DiskLayout::Flat => "Flat",
    };
    let full_path = project.directory.display().to_string();
    let short_path = shorten_home_path(&project.directory, input.home);
    let last_checked_label = input
        .runtime
        .and_then(|rt| rt.last_checked_at)
        .map(|ts| format_relative_age(ts, input.now_unix));
    let release_snapshot = build_release_snapshot(input.release_state, input.installer_extension);
    let release_update_count = count_release_updates(input.release_state);

    let mut stale_lock_count = 0usize;
    let mut issue_count = 0usize;
    let mut dirty_count = 0usize;
    let mut behind_count = 0usize;
    let mut uncloned_count = 0usize;
    let mut clean_count = 0usize;
    let mut pullable_count = 0usize;
    let mut attention_candidates: Vec<AttentionItem> = Vec::new();
    let mut uncloned_icon: Option<PathBuf> = None;

    if input.disk_state.directory_exists
        && let Some(runtime) = input.runtime
    {
        for source in &project.sources {
            for repo in source.repositories.iter().filter(|r| r.selected) {
                let key = project.repo_key(source, repo);
                let Some(entry) = runtime.repo(&key) else {
                    continue;
                };
                if entry.can_pull() {
                    pullable_count += 1;
                }
                let row = entry.row_summary();
                if let Some(item) = classify_attention_item(&key, &repo.name, entry) {
                    match item.kind {
                        AttentionKind::StaleLock => stale_lock_count += 1,
                        AttentionKind::Incomplete | AttentionKind::CheckFailed => issue_count += 1,
                        AttentionKind::DirtyTree
                        | AttentionKind::Diverged
                        | AttentionKind::Detached => dirty_count += 1,
                        AttentionKind::Behind => behind_count += 1,
                        AttentionKind::UnclonedSummary => {}
                    }
                    attention_candidates.push(item);
                } else if row.is_uncloned {
                    uncloned_count += 1;
                    if uncloned_icon.is_none() {
                        uncloned_icon = entry.presentation().icon_path.clone();
                    }
                } else if row.is_checked {
                    clean_count += 1;
                }
            }
        }
    }

    attention_candidates.sort_by(|a, b| {
        a.kind
            .priority()
            .cmp(&b.kind.priority())
            .then_with(|| b.behind_rank.cmp(&a.behind_rank))
            .then_with(|| a.repo_name.cmp(&b.repo_name))
    });

    if uncloned_count > 0 {
        attention_candidates.push(AttentionItem {
            key: None,
            kind: AttentionKind::UnclonedSummary,
            severity: OverviewSeverity::Neutral,
            repo_name: "Remote".to_string(),
            icon_path: uncloned_icon,
            title: format!(
                "{} not cloned locally",
                plural(uncloned_count, "repo", "repos")
            ),
            subtitle: "Clone missing checkouts from Repositories.".to_string(),
            subtitle_mono: false,
            action_label: "Open",
            behind_rank: 0,
        });
    }

    let attention_total = attention_candidates.len();
    let overflow_count = attention_total.saturating_sub(MAX_ATTENTION_ITEMS);
    attention_candidates.truncate(MAX_ATTENTION_ITEMS);

    let observed_count =
        stale_lock_count + issue_count + dirty_count + behind_count + uncloned_count + clean_count;

    let stage = if !input.disk_state.directory_exists {
        OverviewStage::MissingFolder
    } else if sources_count == 0 {
        OverviewStage::EmptyNoSources
    } else if selected_repos == 0 {
        OverviewStage::EmptyNoRepos
    } else if attention_total > 0 || release_update_count > 0 {
        OverviewStage::NeedsAttention
    } else if observed_count == 0 {
        OverviewStage::Unchecked
    } else {
        OverviewStage::Healthy
    };

    let notice = build_notice(
        stage,
        &short_path,
        stale_lock_count,
        issue_count,
        dirty_count,
        behind_count,
        uncloned_count,
        release_update_count,
    );

    let toolbar_action = match stage {
        OverviewStage::MissingFolder => OverviewToolbarAction::EditSetup,
        OverviewStage::EmptyNoSources | OverviewStage::EmptyNoRepos => OverviewToolbarAction::None,
        OverviewStage::NeedsAttention if pullable_count > 0 => OverviewToolbarAction::PullUpdates {
            count: pullable_count,
        },
        OverviewStage::NeedsAttention | OverviewStage::Unchecked | OverviewStage::Healthy => {
            OverviewToolbarAction::CheckUpdates {
                busy: input.check_busy,
            }
        }
    };

    OverviewModel {
        stage,
        notice,
        attention_items: attention_candidates,
        attention_total,
        overflow_count,
        pullable_count,
        stale_lock_count,
        issue_count,
        dirty_count,
        behind_count,
        uncloned_count,
        clean_count,
        release_update_count,
        selected_repos,
        discovered_repos,
        sources_count,
        layout_label,
        short_path,
        full_path,
        last_checked_label,
        release_snapshot,
        backup: input.disk_state.backup,
        directory_exists: input.disk_state.directory_exists,
        check_busy: input.check_busy,
        toolbar_action,
    }
}

fn classify_attention_item(
    key: &RepoKey,
    repo_name: &str,
    entry: &RepoStateEntry,
) -> Option<AttentionItem> {
    let record = entry.record();
    let row = entry.row_summary();
    let icon_path = entry.presentation().icon_path.clone();
    let branch = record
        .branch
        .as_deref()
        .filter(|b| !b.is_empty())
        .unwrap_or("main");
    let effective = record.effective_clone_status();

    if !record.stale_locks.is_empty() {
        let subtitle = if record.stale_locks.len() == 1 {
            format!("{} blocking pull", record.stale_locks[0])
        } else {
            format!("{} lock files blocking pull", record.stale_locks.len())
        };
        return Some(AttentionItem {
            key: Some(key.clone()),
            kind: AttentionKind::StaleLock,
            severity: OverviewSeverity::Danger,
            repo_name: repo_name.to_string(),
            icon_path,
            title: format!("{repo_name} · Stale Git lock"),
            subtitle,
            subtitle_mono: true,
            action_label: "Inspect…",
            behind_rank: 0,
        });
    }

    if entry.is_incomplete() {
        return Some(AttentionItem {
            key: Some(key.clone()),
            kind: AttentionKind::Incomplete,
            severity: OverviewSeverity::Danger,
            repo_name: repo_name.to_string(),
            icon_path,
            title: format!("{repo_name} · Incomplete clone"),
            subtitle: "Retry or clean up partial checkout.".to_string(),
            subtitle_mono: false,
            action_label: "Open",
            behind_rank: 0,
        });
    }

    if row.has_failed {
        let reason = record
            .probe_failed_reason
            .as_deref()
            .or(record.error_message.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Inspect repository status");
        return Some(AttentionItem {
            key: Some(key.clone()),
            kind: AttentionKind::CheckFailed,
            severity: OverviewSeverity::Danger,
            repo_name: repo_name.to_string(),
            icon_path,
            title: format!("{repo_name} · Check failed"),
            subtitle: reason.to_string(),
            subtitle_mono: false,
            action_label: "Open",
            behind_rank: 0,
        });
    }

    if effective == CloneStatus::Dirty
        || record.dirty_tracked == Some(true)
        || record.has_untracked == Some(true)
    {
        let subtitle = match (record.dirty_tracked, record.has_untracked) {
            (Some(true), Some(true)) => format!("Modified and untracked files on {branch}"),
            (Some(true), _) => format!("Modified tracked files on {branch}"),
            (_, Some(true)) => format!("Untracked files on {branch}"),
            _ => format!("Commit or stash changes on {branch}"),
        };
        return Some(AttentionItem {
            key: Some(key.clone()),
            kind: AttentionKind::DirtyTree,
            severity: OverviewSeverity::Warning,
            repo_name: repo_name.to_string(),
            icon_path,
            title: format!("{repo_name} · Uncommitted changes"),
            subtitle,
            subtitle_mono: false,
            action_label: "Open",
            behind_rank: 0,
        });
    }

    if effective == CloneStatus::Diverged {
        let subtitle = match (record.ahead_count, record.behind_count) {
            (Some(ahead), Some(behind)) => format!("{ahead} ahead, {behind} behind on {branch}"),
            _ => format!("Resolve diverged commits on {branch}"),
        };
        return Some(AttentionItem {
            key: Some(key.clone()),
            kind: AttentionKind::Diverged,
            severity: OverviewSeverity::Warning,
            repo_name: repo_name.to_string(),
            icon_path,
            title: format!("{repo_name} · Diverged history"),
            subtitle,
            subtitle_mono: false,
            action_label: "Open",
            behind_rank: record.behind_count.unwrap_or(0),
        });
    }

    if effective == CloneStatus::Detached {
        return Some(AttentionItem {
            key: Some(key.clone()),
            kind: AttentionKind::Detached,
            severity: OverviewSeverity::Warning,
            repo_name: repo_name.to_string(),
            icon_path,
            title: format!("{repo_name} · Detached HEAD"),
            subtitle: "Checkout a branch to track upstream updates.".to_string(),
            subtitle_mono: false,
            action_label: "Open",
            behind_rank: 0,
        });
    }

    if row.has_update {
        let behind = record.behind_count.unwrap_or(0);
        let title = if behind > 0 {
            format!(
                "{repo_name} · {} behind",
                plural(behind as usize, "commit", "commits")
            )
        } else {
            format!("{repo_name} · Update available")
        };
        return Some(AttentionItem {
            key: Some(key.clone()),
            kind: AttentionKind::Behind,
            severity: OverviewSeverity::Warning,
            repo_name: repo_name.to_string(),
            icon_path,
            title,
            subtitle: format!("Fast-forward ready on {branch}"),
            subtitle_mono: false,
            action_label: "Open",
            behind_rank: behind,
        });
    }

    None
}

#[allow(clippy::too_many_arguments)]
fn build_notice(
    stage: OverviewStage,
    short_path: &str,
    stale_lock_count: usize,
    issue_count: usize,
    dirty_count: usize,
    behind_count: usize,
    uncloned_count: usize,
    release_update_count: usize,
) -> Option<OverviewNotice> {
    match stage {
        OverviewStage::MissingFolder => Some(OverviewNotice {
            severity: OverviewSeverity::Danger,
            message: format!("Project folder not found at {short_path}"),
            show_open_repos: false,
        }),
        OverviewStage::NeedsAttention => {
            let mut parts = Vec::with_capacity(6);
            if behind_count > 0 {
                parts.push(format!("{} behind", plural(behind_count, "repo", "repos")));
            }
            if stale_lock_count > 0 {
                parts.push(plural(
                    stale_lock_count,
                    "stale Git lock",
                    "stale Git locks",
                ));
            }
            if issue_count > 0 {
                parts.push(plural(issue_count, "repo issue", "repo issues"));
            }
            if dirty_count > 0 {
                parts.push(plural(dirty_count, "uncommitted tree", "uncommitted trees"));
            }
            if release_update_count > 0 {
                parts.push(format!(
                    "{} ready",
                    plural(
                        release_update_count,
                        "installer update",
                        "installer updates"
                    )
                ));
            }
            if uncloned_count > 0 && parts.is_empty() {
                parts.push(format!(
                    "{} not cloned yet",
                    plural(uncloned_count, "repo", "repos")
                ));
            }
            let severity = if stale_lock_count > 0 || issue_count > 0 {
                OverviewSeverity::Danger
            } else {
                OverviewSeverity::Warning
            };
            Some(OverviewNotice {
                severity,
                message: parts.join(" · "),
                show_open_repos: true,
            })
        }
        OverviewStage::EmptyNoSources
        | OverviewStage::EmptyNoRepos
        | OverviewStage::Unchecked
        | OverviewStage::Healthy => None,
    }
}

fn count_release_updates(release_state: &ReleaseViewState) -> usize {
    match release_state {
        ReleaseViewState::Loaded { presentations, .. } => {
            presentations.iter().filter(|p| p.update_available).count()
        }
        ReleaseViewState::NotLoaded | ReleaseViewState::Loading => 0,
    }
}

fn build_release_snapshot(
    release_state: &ReleaseViewState,
    default_extension: &str,
) -> ReleaseSnapshotView {
    let ext_label = default_extension
        .trim()
        .trim_start_matches('.')
        .to_ascii_uppercase();
    let ext_label = if ext_label.is_empty() {
        "DMG".to_string()
    } else {
        ext_label
    };

    match release_state {
        ReleaseViewState::NotLoaded => ReleaseSnapshotView {
            title: "Releases & installers".to_string(),
            subtitle: format!("Check latest {ext_label} releases and downloads."),
            has_update: false,
        },
        ReleaseViewState::Loading => ReleaseSnapshotView {
            title: "Releases & installers".to_string(),
            subtitle: format!("Checking latest {ext_label} assets…"),
            has_update: false,
        },
        ReleaseViewState::Loaded {
            repositories,
            presentations,
            extension,
        } => {
            let ext = {
                let trimmed = extension
                    .trim()
                    .trim_start_matches('.')
                    .to_ascii_uppercase();
                if trimmed.is_empty() {
                    ext_label
                } else {
                    trimmed
                }
            };
            let updates: Vec<_> = repositories
                .iter()
                .zip(presentations.iter())
                .filter(|(_, p)| p.update_available)
                .collect();

            if updates.len() == 1 {
                let (repo, pres) = updates[0];
                let latest_tag = pres.latest_tag.as_deref().unwrap_or("update");
                let size_text = pres
                    .asset
                    .as_ref()
                    .and_then(|a| a.size)
                    .map(format_compact_bytes);
                let local_text = pres.downloaded.as_ref().map(|d| d.tag.as_str());
                let subtitle = match (size_text, local_text) {
                    (Some(sz), Some(local)) => format!("{sz} · local {local}"),
                    (Some(sz), None) => sz,
                    (None, Some(local)) => format!("local {local}"),
                    (None, None) => "Download ready in Releases.".to_string(),
                };
                ReleaseSnapshotView {
                    title: format!("{} {latest_tag} {ext} ready", repo.repository),
                    subtitle,
                    has_update: true,
                }
            } else if updates.len() > 1 {
                let first_name = updates[0].0.repository.as_str();
                let rest = updates.len() - 1;
                ReleaseSnapshotView {
                    title: format!(
                        "{} {ext} ready",
                        plural(updates.len(), "installer update", "installer updates")
                    ),
                    subtitle: format!("{first_name} and {} more.", plural(rest, "other", "others")),
                    has_update: true,
                }
            } else {
                let with_release = presentations
                    .iter()
                    .filter(|p| p.latest_tag.is_some())
                    .count();
                if with_release > 0 {
                    ReleaseSnapshotView {
                        title: "Installers up to date".to_string(),
                        subtitle: format!(
                            "{} tracked {ext} {}",
                            with_release,
                            if with_release == 1 {
                                "release"
                            } else {
                                "releases"
                            }
                        ),
                        has_update: false,
                    }
                } else {
                    ReleaseSnapshotView {
                        title: "Releases & installers".to_string(),
                        subtitle: format!("No {ext} assets found for tracked repos."),
                        has_update: false,
                    }
                }
            }
        }
    }
}

/// Returns current UNIX epoch seconds for relative age labels.
pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn shorten_home_path(path: &Path, home: Option<&Path>) -> String {
    if let Some(home_dir) = home
        && !home_dir.as_os_str().is_empty()
        && let Ok(rest) = path.strip_prefix(home_dir)
    {
        let rest_str = rest.display().to_string();
        if rest_str.is_empty() {
            return "~".to_string();
        }
        return format!("~/{rest_str}");
    }
    path.display().to_string()
}

fn format_relative_age(checked_ts: u64, now_unix: u64) -> String {
    let elapsed = now_unix.saturating_sub(checked_ts);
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

fn format_compact_bytes(bytes: u64) -> String {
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

fn plural(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

/// Action handlers wired by the shell host for the Summary toolbar buttons.
pub struct OverviewToolbarActions<T: 'static> {
    pub on_open_properties: fn(&mut T, &mut Context<T>),
    pub on_edit_project: fn(&mut T, &mut Window, &mut Context<T>),
    pub on_pull_all: fn(&mut T, &mut Window, &mut Context<T>),
    pub on_check_updates: fn(&mut T, &mut Window, &mut Context<T>),
}

/// Renders the right-aligned toolbar buttons for Project Summary (`Properties…` + contextual CTA).
pub fn render_overview_toolbar_actions<T: 'static>(
    model: &OverviewModel,
    actions: OverviewToolbarActions<T>,
    cx: &Context<T>,
) -> AnyElement {
    let on_props = actions.on_open_properties;
    let mut row = div().flex().items_center().gap_1p5().flex_shrink_0().child(
        Button::new("toolbar-overview-properties")
            .label("Properties…")
            .compact()
            .on_click(cx.listener(move |this, _, _, cx| on_props(this, cx))),
    );

    match model.toolbar_action {
        OverviewToolbarAction::None => {}
        OverviewToolbarAction::EditSetup => {
            let on_edit = actions.on_edit_project;
            row = row.child(
                Button::new("toolbar-overview-edit-setup")
                    .label("Edit setup…")
                    .compact()
                    .primary()
                    .on_click(cx.listener(move |this, _, window, cx| on_edit(this, window, cx))),
            );
        }
        OverviewToolbarAction::PullUpdates { count } => {
            let on_pull = actions.on_pull_all;
            let label = if count == 1 {
                "Pull 1 update".to_string()
            } else {
                format!("Pull {count} updates")
            };
            row = row.child(
                Button::new("toolbar-overview-pull-updates")
                    .icon(download_icon())
                    .label(label)
                    .compact()
                    .primary()
                    .on_click(cx.listener(move |this, _, window, cx| on_pull(this, window, cx))),
            );
        }
        OverviewToolbarAction::CheckUpdates { busy } => {
            let on_check = actions.on_check_updates;
            let btn = Button::new("toolbar-overview-check")
                .icon(refresh_icon())
                .label(if busy { "Checking…" } else { "Check updates" })
                .compact()
                .disabled(busy)
                .on_click(cx.listener(move |this, _, window, cx| on_check(this, window, cx)));
            let btn = if model.stage == OverviewStage::Unchecked {
                btn.primary()
            } else {
                btn
            };
            row = row.child(btn);
        }
    }

    row.into_any_element()
}

/// Action handlers wired by the shell host for the Summary body.
pub struct OverviewActions<T: 'static> {
    pub on_section: fn(&mut T, ProjectSection, &mut Window, &mut Context<T>),
    pub on_open_repo: fn(&mut T, RepoKey, &mut Window, &mut Context<T>),
    pub on_inspect_lock: fn(&mut T, RepoKey, &mut Window, &mut Context<T>),
    pub on_import: fn(&mut T, &mut Window, &mut Context<T>),
}

/// Renders the bounded Page #5 (Project Summary / Overview) workspace body.
pub fn render_overview<T: 'static>(
    model: &OverviewModel,
    available_width_px: f32,
    actions: OverviewActions<T>,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);

    let mut content = div()
        .w_full()
        .max_w(px(metrics::MAX_SUMMARY_W))
        .flex()
        .flex_col()
        .gap_3p5();

    if let Some(notice) = &model.notice {
        content = content.child(render_notice_banner(
            notice,
            actions.on_section,
            theme,
            is_dark,
            cx,
        ));
    }

    let body = match model.stage {
        OverviewStage::EmptyNoSources | OverviewStage::EmptyNoRepos => {
            render_empty_setup_card(model, &actions, theme, cx).into_any_element()
        }
        OverviewStage::MissingFolder
        | OverviewStage::NeedsAttention
        | OverviewStage::Unchecked
        | OverviewStage::Healthy => {
            let left = render_left_card(model, &actions, theme, cx).into_any_element();
            let right = render_snapshot_card(model, &actions, theme, cx).into_any_element();
            if available_width_px >= TWO_COL_BREAKPOINT_PX {
                div()
                    .w_full()
                    .flex()
                    .items_start()
                    .gap_3()
                    .child(
                        div()
                            .flex_basis(px(0.))
                            .flex_grow(1.05)
                            .min_w_0()
                            .child(left),
                    )
                    .child(
                        div()
                            .flex_basis(px(0.))
                            .flex_grow(0.95)
                            .min_w_0()
                            .child(right),
                    )
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(left)
                    .child(right)
                    .into_any_element()
            }
        }
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .size_full()
        .px_6()
        .py_5()
        .pb_8()
        .overflow_y_scrollbar()
        .child(content.child(body))
}

/// Minimal fallback used only if `render_project_workspace` receives no pre-built Overview element.
pub fn render_fallback_overview<T: 'static>(
    project: &WorkspaceProject,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .size_full()
        .px_6()
        .py_5()
        .child(
            div()
                .w_full()
                .max_w(px(metrics::MAX_SUMMARY_W))
                .rounded(px(metrics::RADIUS_CARD))
                .border_1()
                .border_color(theme.border)
                .bg(theme.secondary)
                .p_4()
                .text_size(px(12.5))
                .text_color(theme.muted_foreground)
                .child(format!("Summary unavailable for {}.", project.name)),
        )
}

fn severity_color(severity: OverviewSeverity, theme: &Theme) -> Hsla {
    match severity {
        OverviewSeverity::Danger => theme.danger,
        OverviewSeverity::Warning => theme.warning,
        OverviewSeverity::Neutral => theme.muted_foreground,
    }
}

fn render_notice_banner<T: 'static>(
    notice: &OverviewNotice,
    on_section: fn(&mut T, ProjectSection, &mut Window, &mut Context<T>),
    theme: &Theme,
    is_dark: bool,
    cx: &Context<T>,
) -> impl IntoElement {
    let tone = severity_color(notice.severity, theme);
    let (bg_alpha, border_alpha) = match (notice.severity, is_dark) {
        (OverviewSeverity::Danger, true) => (0.10, 0.28),
        (OverviewSeverity::Danger, false) => (0.08, 0.24),
        (OverviewSeverity::Warning, true) => (0.11, 0.26),
        (OverviewSeverity::Warning, false) => (0.09, 0.25),
        (OverviewSeverity::Neutral, _) => (0.06, 0.16),
    };

    let mut banner = div()
        .w_full()
        .px(px(12.))
        .py(px(9.))
        .rounded(px(metrics::RADIUS_CONTROL))
        .border_1()
        .border_color(tone.opacity(border_alpha))
        .bg(tone.opacity(bg_alpha))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .w(px(6.))
                        .h(px(6.))
                        .rounded_full()
                        .bg(tone)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(12.))
                        .font_semibold()
                        .font_features(tabular_nums())
                        .text_color(theme.foreground)
                        .truncate()
                        .child(notice.message.clone()),
                ),
        );

    if notice.show_open_repos {
        banner = banner.child(
            Button::new("overview-notice-open-repos")
                .label("Open repositories")
                .compact()
                .on_click(cx.listener(move |this, _, window, cx| {
                    on_section(this, ProjectSection::Repositories, window, cx)
                })),
        );
    }

    banner
}

fn render_empty_setup_card<T: 'static>(
    model: &OverviewModel,
    actions: &OverviewActions<T>,
    theme: &Theme,
    cx: &Context<T>,
) -> impl IntoElement {
    let is_no_sources = model.stage == OverviewStage::EmptyNoSources;
    let title = if is_no_sources {
        "Connect a source to get started"
    } else {
        "Select repositories to track"
    };
    let subtitle = if is_no_sources {
        format!(
            "Add a Git profile to discover repositories for this {} project, or scan your local folder for existing checkouts.",
            model.layout_label.to_ascii_lowercase()
        )
    } else {
        format!(
            "{} discovered across {}. Choose which repositories to monitor in this project.",
            plural(model.discovered_repos, "repository", "repositories"),
            plural(model.sources_count, "source", "sources"),
        )
    };
    let primary_label = if is_no_sources {
        "Add source…"
    } else {
        "Choose in Sources"
    };
    let on_section = actions.on_section;
    let on_import = actions.on_import;
    let path_tip = model.full_path.clone();

    let mut scan_btn = Button::new("overview-empty-scan")
        .label("Scan folder…")
        .compact()
        .disabled(!model.directory_exists)
        .on_click(cx.listener(move |this, _, window, cx| on_import(this, window, cx)));
    if !model.directory_exists {
        scan_btn = scan_btn.tooltip("Project folder not found on disk");
    }

    div().w_full().flex().justify_center().pt_4().child(
        div()
            .w_full()
            .max_w(px(EMPTY_CARD_MAX_W))
            .p_6()
            .rounded(px(metrics::RADIUS_CARD))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .flex()
            .flex_col()
            .items_center()
            .gap_3p5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1p5()
                    .text_center()
                    .child(
                        div()
                            .text_size(px(15.5))
                            .font_semibold()
                            .text_color(theme.foreground)
                            .child(title),
                    )
                    .child(
                        div()
                            .max_w(px(430.))
                            .text_size(px(12.5))
                            .font_features(tabular_nums())
                            .text_color(theme.muted_foreground)
                            .child(subtitle),
                    ),
            )
            .child(
                div()
                    .id("overview-empty-path")
                    .max_w_full()
                    .px_2()
                    .py_1()
                    .rounded(px(metrics::RADIUS_CHIP))
                    .border_1()
                    .border_color(theme.border.opacity(0.8))
                    .bg(theme.background)
                    .font_family(theme.mono_font_family.clone())
                    .text_size(px(11.))
                    .text_color(theme.muted_foreground)
                    .truncate()
                    .tooltip(move |window, cx| Tooltip::new(path_tip.clone()).build(window, cx))
                    .child(model.short_path.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        Button::new("overview-empty-primary")
                            .icon(plus_icon())
                            .label(primary_label)
                            .compact()
                            .primary()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                on_section(this, ProjectSection::Sources, window, cx)
                            })),
                    )
                    .child(scan_btn),
            ),
    )
}

fn render_surface_card(heading: &str, meta: String, theme: &Theme) -> gpui_kit::Div {
    div()
        .w_full()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .overflow_hidden()
        .child(
            div()
                .px(px(13.))
                .py(px(8.))
                .border_b_1()
                .border_color(theme.border.opacity(0.7))
                .bg(theme.muted)
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_size(px(11.))
                        .font_semibold()
                        .text_color(theme.foreground.opacity(0.76))
                        .child(heading.to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .font_semibold()
                        .font_features(tabular_nums())
                        .text_color(theme.foreground.opacity(0.76))
                        .flex_shrink_0()
                        .child(meta),
                ),
        )
}

fn render_left_card<T: 'static>(
    model: &OverviewModel,
    actions: &OverviewActions<T>,
    theme: &Theme,
    cx: &Context<T>,
) -> impl IntoElement {
    let on_section = actions.on_section;

    match model.stage {
        OverviewStage::MissingFolder => render_surface_card(
            "Needs Attention",
            "1".to_string(),
            theme,
        )
        .child(
            div()
                .px(px(13.))
                .py(px(10.))
                .flex()
                .items_center()
                .gap(px(9.))
                .child(
                    div()
                        .w(px(6.))
                        .h(px(6.))
                        .rounded_full()
                        .bg(theme.danger)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(1.))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_medium()
                                .text_color(theme.foreground)
                                .child("Local folder unavailable"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.muted_foreground)
                                .child(
                                    "Git status checks and local scans are paused until the drive is mounted or the folder path is updated.",
                                ),
                        ),
                ),
        ),
        OverviewStage::Healthy => {
            let meta = model
                .last_checked_label
                .as_deref()
                .unwrap_or("All clear")
                .to_string();
            render_surface_card("Status", meta, theme).child(
                div()
                    .px(px(13.))
                    .py(px(10.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .w(px(26.))
                                    .h(px(26.))
                                    .rounded(px(6.))
                                    .bg(theme.success.opacity(0.12))
                                    .border_1()
                                    .border_color(theme.success.opacity(0.24))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_shrink_0()
                                    .text_color(theme.success)
                                    .child(check_icon().w(px(13.)).h(px(13.))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(1.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_medium()
                                            .text_color(theme.foreground)
                                            .truncate()
                                            .child("Everything is up to date"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_features(tabular_nums())
                                            .text_color(theme.muted_foreground)
                                            .truncate()
                                            .child(format!(
                                                "{} of {} tracked repos clean.",
                                                model.clean_count, model.selected_repos
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        Button::new("overview-healthy-repos")
                            .label("Open")
                            .compact()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                on_section(this, ProjectSection::Repositories, window, cx)
                            })),
                    ),
            )
        }
        OverviewStage::Unchecked => render_surface_card(
            "Status",
            format!("{} tracked", model.selected_repos),
            theme,
        )
        .child(
            div()
                .px(px(13.))
                .py(px(10.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(14.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(1.))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_medium()
                                .text_color(theme.foreground)
                                .truncate()
                                .child("No checks run yet"),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_features(tabular_nums())
                                .text_color(theme.muted_foreground)
                                .child(
                                    "Run Check updates to inspect clones, stale locks, and pending commits.",
                                ),
                        ),
                )
                .child(
                    Button::new("overview-unchecked-repos")
                        .label("Open")
                        .compact()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_section(this, ProjectSection::Repositories, window, cx)
                        })),
                ),
        ),
        OverviewStage::NeedsAttention => {
            let mut card =
                render_surface_card("Needs Attention", model.attention_total.to_string(), theme);
            if model.attention_items.is_empty() {
                // Only release updates triggered NeedsAttention; Git repos are clean.
                return card.child(
                    div()
                        .px(px(13.))
                        .py(px(10.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(14.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(9.))
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .w(px(6.))
                                        .h(px(6.))
                                        .rounded_full()
                                        .bg(theme.success)
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_w_0()
                                        .gap(px(1.))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_medium()
                                                .text_color(theme.foreground)
                                                .truncate()
                                                .child("Repositories are healthy"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .font_features(tabular_nums())
                                                .text_color(theme.muted_foreground)
                                                .truncate()
                                                .child(
                                                    "Installer updates are ready in Project Snapshot.",
                                                ),
                                        ),
                                ),
                        )
                        .child(
                            Button::new("overview-release-only-repos")
                                .label("Releases")
                                .compact()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_section(this, ProjectSection::Releases, window, cx)
                                })),
                        ),
                );
            }

            let last_idx = model.attention_items.len().saturating_sub(1);
            let has_overflow = model.overflow_count > 0;
            for (idx, item) in model.attention_items.iter().enumerate() {
                let show_divider = idx < last_idx || has_overflow;
                card = card.child(render_attention_row(idx, item, show_divider, actions, theme, cx));
            }
            if has_overflow {
                card = card.child(
                    div()
                        .px(px(13.))
                        .py(px(7.))
                        .bg(theme.muted.opacity(0.35))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(11.5))
                                .font_features(tabular_nums())
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(format!(
                                    "+{} more in Repositories",
                                    model.overflow_count
                                )),
                        )
                        .child(
                            Button::new("overview-attention-view-all")
                                .label("View all")
                                .compact()
                                .ghost()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_section(this, ProjectSection::Repositories, window, cx)
                                })),
                        ),
                );
            }
            card
        }
        OverviewStage::EmptyNoSources | OverviewStage::EmptyNoRepos => {
            render_surface_card("Needs Attention", "0".to_string(), theme)
        }
    }
}

fn render_attention_row<T: 'static>(
    idx: usize,
    item: &AttentionItem,
    show_divider: bool,
    actions: &OverviewActions<T>,
    theme: &Theme,
    cx: &Context<T>,
) -> impl IntoElement {
    let mut row = div()
        .px(px(13.))
        .py(px(10.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.));
    if show_divider {
        row = row.border_b_1().border_color(theme.border.opacity(0.65));
    }

    let mut sub = div()
        .text_size(px(11.5))
        .text_color(theme.muted_foreground)
        .font_features(tabular_nums())
        .truncate();
    if item.subtitle_mono {
        sub = sub.font_family(theme.mono_font_family.clone());
    }

    let action_btn =
        match (item.kind, item.key.clone()) {
            (AttentionKind::StaleLock, Some(key)) => {
                let on_inspect = actions.on_inspect_lock;
                Button::new(("overview-attn", idx))
                    .label(item.action_label)
                    .compact()
                    .danger()
                    .outline()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        on_inspect(this, key.clone(), window, cx)
                    }))
            }
            (_, Some(key)) => {
                let on_open = actions.on_open_repo;
                Button::new(("overview-attn", idx))
                    .label(item.action_label)
                    .compact()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        on_open(this, key.clone(), window, cx)
                    }))
            }
            (_, None) => {
                let on_section = actions.on_section;
                Button::new(("overview-attn", idx))
                    .label(item.action_label)
                    .compact()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        on_section(this, ProjectSection::Repositories, window, cx)
                    }))
            }
        };

    row.child(
        div()
            .flex()
            .items_center()
            .gap(px(9.))
            .flex_1()
            .min_w_0()
            .child(repo_icon(&item.repo_name, 26., item.icon_path.as_deref()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_medium()
                            .font_features(tabular_nums())
                            .text_color(theme.foreground)
                            .truncate()
                            .child(item.title.clone()),
                    )
                    .child(sub.child(item.subtitle.clone())),
            ),
    )
    .child(action_btn)
}

fn render_snapshot_card<T: 'static>(
    model: &OverviewModel,
    actions: &OverviewActions<T>,
    theme: &Theme,
    cx: &Context<T>,
) -> impl IntoElement {
    let on_section = actions.on_section;
    let on_import = actions.on_import;

    let sources_sub = format!(
        "{} · {} / {} tracked",
        plural(model.sources_count, "profile", "profiles"),
        model.selected_repos,
        model.discovered_repos
    );
    let (backup_path, backup_badge, backup_present) = match model.backup {
        BackupSnapshotState::Present(rel) => (rel, "Present", true),
        BackupSnapshotState::Missing => (".release-desk/data.json", "Not created", false),
    };
    let backup_pill = if backup_present {
        div()
            .css_pill_success(theme)
            .flex_shrink_0()
            .whitespace_nowrap()
            .child(backup_badge)
    } else {
        div()
            .css_pill_neutral(theme)
            .flex_shrink_0()
            .whitespace_nowrap()
            .child(backup_badge)
    };

    let import_sub = if model.directory_exists {
        format!("Scan {} for untracked checkouts", model.short_path)
    } else {
        format!("Folder unavailable: {}", model.short_path)
    };
    let import_tip = model.full_path.clone();
    let mut scan_btn = Button::new("overview-snapshot-import")
        .label("Scan…")
        .compact()
        .disabled(!model.directory_exists)
        .on_click(cx.listener(move |this, _, window, cx| on_import(this, window, cx)));
    if !model.directory_exists {
        scan_btn = scan_btn.tooltip("Project folder not found on disk");
    }

    render_surface_card("Project Snapshot", model.layout_label.to_string(), theme)
        .child(snapshot_row(
            SnapshotRow {
                id: "overview-snap-sub-releases",
                title: &model.release_snapshot.title,
                subtitle: &model.release_snapshot.subtitle,
                mono_subtitle: false,
                subtitle_tooltip: None,
                show_divider: true,
            },
            Button::new("overview-snapshot-releases")
                .label("Releases")
                .compact()
                .on_click(cx.listener(move |this, _, window, cx| {
                    on_section(this, ProjectSection::Releases, window, cx)
                }))
                .into_any_element(),
            theme,
        ))
        .child(snapshot_row(
            SnapshotRow {
                id: "overview-snap-sub-sources",
                title: "Connected sources",
                subtitle: &sources_sub,
                mono_subtitle: false,
                subtitle_tooltip: None,
                show_divider: true,
            },
            Button::new("overview-snapshot-sources")
                .label(if model.sources_count == 0 {
                    "Add…"
                } else {
                    "Manage"
                })
                .compact()
                .on_click(cx.listener(move |this, _, window, cx| {
                    on_section(this, ProjectSection::Sources, window, cx)
                }))
                .into_any_element(),
            theme,
        ))
        .child(snapshot_row(
            SnapshotRow {
                id: "overview-snap-sub-backup",
                title: "Offline backup",
                subtitle: backup_path,
                mono_subtitle: true,
                subtitle_tooltip: None,
                show_divider: true,
            },
            backup_pill.into_any_element(),
            theme,
        ))
        .child(snapshot_row(
            SnapshotRow {
                id: "overview-snap-sub-import",
                title: "Import local repos",
                subtitle: &import_sub,
                mono_subtitle: false,
                subtitle_tooltip: Some(import_tip),
                show_divider: false,
            },
            scan_btn.into_any_element(),
            theme,
        ))
}

struct SnapshotRow<'a> {
    id: &'static str,
    title: &'a str,
    subtitle: &'a str,
    mono_subtitle: bool,
    subtitle_tooltip: Option<String>,
    show_divider: bool,
}

fn snapshot_row(spec: SnapshotRow<'_>, trailing: AnyElement, theme: &Theme) -> impl IntoElement {
    let mut row = div()
        .px(px(13.))
        .py(px(10.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.));
    if spec.show_divider {
        row = row.border_b_1().border_color(theme.border.opacity(0.65));
    }

    let mut sub_el = div()
        .id(spec.id)
        .min_w_0()
        .text_size(px(11.5))
        .font_features(tabular_nums())
        .text_color(theme.muted_foreground)
        .truncate();
    if spec.mono_subtitle {
        sub_el = sub_el.font_family(theme.mono_font_family.clone());
    }
    if let Some(tip) = spec.subtitle_tooltip {
        sub_el = sub_el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx));
    }

    row.child(
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(1.))
            .child(
                div()
                    .text_size(px(12.5))
                    .font_medium()
                    .font_features(tabular_nums())
                    .text_color(theme.foreground)
                    .truncate()
                    .child(spec.title.to_string()),
            )
            .child(sub_el.child(spec.subtitle.to_string())),
    )
    .child(trailing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::job_registry::ProjectRuntimeState;
    use crate::modules::repo_cache::CachedRepoRecord;
    use crate::workspace::ProviderChoice;
    use crate::workspace_releases::{DownloadedRelease, ReleasePresentation, RepositoryReleases};
    use crate::workspace_sources::{RepositoryListMode, SourceRepository, WorkspaceSource};
    use release_desk_git::DestinationKind;
    use release_desk_store::workspace_releases::{LocalAssetState, WorkspaceAsset};
    use std::collections::HashMap;

    fn make_repo(name: &str, selected: bool) -> SourceRepository {
        SourceRepository {
            name: name.to_string(),
            full_name: format!("storytold/{name}"),
            description: None,
            stars: 0,
            forks: 0,
            primary_language: Some("Rust".to_string()),
            is_private: false,
            is_fork: false,
            clone_url: format!("https://github.com/storytold/{name}.git"),
            default_branch: "main".to_string(),
            selected,
        }
    }

    fn make_project(sources: Vec<WorkspaceSource>) -> WorkspaceProject {
        WorkspaceProject {
            id: 42,
            name: "ArtCraft".to_string(),
            directory: PathBuf::from("/Users/dev/codes/ArtCraft"),
            provider: ProviderChoice::GitHub,
            account: "devenvoy".to_string(),
            custom_host: None,
            credential_ref: None,
            disk_layout: DiskLayout::Flat,
            sources,
            repository_list_mode: RepositoryListMode::Flat,
        }
    }

    fn make_source(repos: Vec<SourceRepository>) -> WorkspaceSource {
        WorkspaceSource {
            handle: "storytold".to_string(),
            display_name: Some("ArtCraft".to_string()),
            avatar_url: None,
            bio: None,
            provider: "github".to_string(),
            repositories: repos,
        }
    }

    fn record_for(
        project: &WorkspaceProject,
        source: &WorkspaceSource,
        repo: &SourceRepository,
    ) -> CachedRepoRecord {
        CachedRepoRecord {
            project_id: project.id,
            key: project.repo_key(source, repo),
            destination: DestinationKind::GitRepo,
            status: CloneStatus::Current,
            branch: Some("main".to_string()),
            last_probed_at: Some(1_000),
            ..Default::default()
        }
    }

    #[test]
    fn empty_project_without_sources_stays_calm_with_no_notice() {
        let project = make_project(vec![]);
        let model = build_overview_model(OverviewInput {
            project: &project,
            runtime: None,
            release_state: &ReleaseViewState::NotLoaded,
            disk_state: ProjectDiskState::default(),
            installer_extension: "dmg",
            check_busy: false,
            home: Some(Path::new("/Users/dev")),
            now_unix: 1_500,
        });

        assert_eq!(model.stage, OverviewStage::EmptyNoSources);
        assert!(model.notice.is_none());
        assert_eq!(model.toolbar_action, OverviewToolbarAction::None);
        assert_eq!(model.short_path, "~/codes/ArtCraft");
    }

    #[test]
    fn project_with_sources_but_no_selected_repos_prompts_selection() {
        let source = make_source(vec![
            make_repo("figcraft", false),
            make_repo("wordcraft", false),
        ]);
        let project = make_project(vec![source]);
        let model = build_overview_model(OverviewInput {
            project: &project,
            runtime: None,
            release_state: &ReleaseViewState::NotLoaded,
            disk_state: ProjectDiskState::default(),
            installer_extension: "dmg",
            check_busy: false,
            home: Some(Path::new("/Users/dev")),
            now_unix: 1_500,
        });

        assert_eq!(model.stage, OverviewStage::EmptyNoRepos);
        assert_eq!(model.discovered_repos, 2);
        assert_eq!(model.selected_repos, 0);
        assert!(model.notice.is_none());
    }

    #[test]
    fn missing_local_folder_surfaces_danger_notice_and_edit_setup_action() {
        let source = make_source(vec![make_repo("figcraft", true)]);
        let project = make_project(vec![source]);
        let model = build_overview_model(OverviewInput {
            project: &project,
            runtime: None,
            release_state: &ReleaseViewState::NotLoaded,
            disk_state: ProjectDiskState {
                directory_exists: false,
                backup: BackupSnapshotState::Missing,
            },
            installer_extension: "dmg",
            check_busy: false,
            home: Some(Path::new("/Users/dev")),
            now_unix: 1_500,
        });

        assert_eq!(model.stage, OverviewStage::MissingFolder);
        assert_eq!(model.toolbar_action, OverviewToolbarAction::EditSetup);
        let notice = model.notice.expect("missing folder notice");
        assert_eq!(notice.severity, OverviewSeverity::Danger);
        assert!(notice.message.contains("~/codes/ArtCraft"));
        assert!(!notice.show_open_repos);
    }

    #[test]
    fn healthy_all_clean_project_stays_quiet() {
        let repos = vec![make_repo("figcraft", true), make_repo("lightcraft", true)];
        let source = make_source(repos);
        let project = make_project(vec![source.clone()]);
        let mut runtime = ProjectRuntimeState::default();
        let mut records = HashMap::new();
        for repo in &source.repositories {
            let mut rec = record_for(&project, &source, repo);
            rec.last_probed_at = Some(1_020);
            records.insert(rec.key.clone(), rec);
        }
        runtime.hydrate_from_records(records);

        let model = build_overview_model(OverviewInput {
            project: &project,
            runtime: Some(&runtime),
            release_state: &ReleaseViewState::NotLoaded,
            disk_state: ProjectDiskState {
                directory_exists: true,
                backup: BackupSnapshotState::Present(".release-desk/data.json"),
            },
            installer_extension: "dmg",
            check_busy: false,
            home: Some(Path::new("/Users/dev")),
            now_unix: 1_500,
        });

        assert_eq!(model.stage, OverviewStage::Healthy);
        assert!(model.notice.is_none());
        assert_eq!(model.clean_count, 2);
        assert_eq!(model.last_checked_label.as_deref(), Some("8m ago"));
        assert_eq!(
            model.toolbar_action,
            OverviewToolbarAction::CheckUpdates { busy: false }
        );
    }

    #[test]
    fn unchecked_project_stays_calm_with_check_updates_cta() {
        let source = make_source(vec![make_repo("figcraft", true)]);
        let project = make_project(vec![source]);
        let model = build_overview_model(OverviewInput {
            project: &project,
            runtime: None,
            release_state: &ReleaseViewState::NotLoaded,
            disk_state: ProjectDiskState::default(),
            installer_extension: "dmg",
            check_busy: false,
            home: Some(Path::new("/Users/dev")),
            now_unix: 1_500,
        });

        assert_eq!(model.stage, OverviewStage::Unchecked);
        assert!(model.notice.is_none());
        assert_eq!(
            model.toolbar_action,
            OverviewToolbarAction::CheckUpdates { busy: false }
        );
    }

    #[test]
    fn triage_orders_by_severity_caps_at_six_and_excludes_locked_from_pull_count() {
        let repo_names = [
            "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta",
        ];
        let repos: Vec<_> = repo_names.iter().map(|n| make_repo(n, true)).collect();
        let source = make_source(repos);
        let project = make_project(vec![source.clone()]);
        let mut runtime = ProjectRuntimeState::default();
        let mut records = HashMap::new();

        // alpha: stale lock AND behind (must NOT be pullable, must rank first)
        let mut lock_rec = record_for(&project, &source, &source.repositories[0]);
        lock_rec.status = CloneStatus::Behind;
        lock_rec.ahead_count = Some(0);
        lock_rec.behind_count = Some(3);
        lock_rec.stale_locks = vec![".git/index.lock".to_string()];
        records.insert(lock_rec.key.clone(), lock_rec);

        // beta: check failed
        let mut fail_rec = record_for(&project, &source, &source.repositories[1]);
        fail_rec.probe_failed_reason = Some("Timeout reaching origin".to_string());
        records.insert(fail_rec.key.clone(), fail_rec);

        // gamma: dirty tracked files
        let mut dirty_rec = record_for(&project, &source, &source.repositories[2]);
        dirty_rec.status = CloneStatus::Dirty;
        dirty_rec.dirty_tracked = Some(true);
        records.insert(dirty_rec.key.clone(), dirty_rec);

        // delta..=theta: 5 behind repos with varying behind_count
        for (offset, behind) in [2u32, 9, 4, 1, 6].into_iter().enumerate() {
            let mut rec = record_for(&project, &source, &source.repositories[3 + offset]);
            rec.status = CloneStatus::Behind;
            rec.ahead_count = Some(0);
            rec.behind_count = Some(behind);
            rec.probed_remote_sha = Some("deadbeef".to_string());
            rec.head_sha = Some("cafebabe".to_string());
            records.insert(rec.key.clone(), rec);
        }
        runtime.hydrate_from_records(records);

        let release_state = ReleaseViewState::Loaded {
            repositories: vec![RepositoryReleases {
                provider: "github".to_string(),
                owner: "storytold".to_string(),
                repository: "wordcraft".to_string(),
                result: Ok(vec![]),
            }],
            presentations: vec![ReleasePresentation {
                latest_tag: Some("v0.22.0".to_string()),
                asset: Some(WorkspaceAsset {
                    name: "wordcraft-0.22.0.dmg".to_string(),
                    download_url: "https://example.com/w.dmg".to_string(),
                    size: Some(177_000_000),
                }),
                downloaded: Some(DownloadedRelease {
                    tag: "v0.21.0".to_string(),
                    name: "wordcraft-0.21.0.dmg".to_string(),
                    size: Some(352_000_000),
                    published_at: None,
                }),
                local_state: LocalAssetState::Missing,
                update_available: true,
                ..Default::default()
            }],
            extension: "dmg".to_string(),
        };

        let model = build_overview_model(OverviewInput {
            project: &project,
            runtime: Some(&runtime),
            release_state: &release_state,
            disk_state: ProjectDiskState {
                directory_exists: true,
                backup: BackupSnapshotState::Missing,
            },
            installer_extension: "dmg",
            check_busy: false,
            home: Some(Path::new("/Users/dev")),
            now_unix: 1_500,
        });

        assert_eq!(model.stage, OverviewStage::NeedsAttention);
        assert_eq!(model.stale_lock_count, 1);
        assert_eq!(model.issue_count, 1);
        assert_eq!(model.dirty_count, 1);
        assert_eq!(model.behind_count, 5);
        assert_eq!(model.release_update_count, 1);
        assert_eq!(model.pullable_count, 5);
        assert_eq!(
            model.toolbar_action,
            OverviewToolbarAction::PullUpdates { count: 5 }
        );

        assert_eq!(model.attention_total, 8);
        assert_eq!(model.attention_items.len(), MAX_ATTENTION_ITEMS);
        assert_eq!(model.overflow_count, 2);

        assert_eq!(model.attention_items[0].kind, AttentionKind::StaleLock);
        assert_eq!(model.attention_items[0].action_label, "Inspect…");
        assert_eq!(model.attention_items[1].kind, AttentionKind::CheckFailed);
        assert_eq!(model.attention_items[2].kind, AttentionKind::DirtyTree);
        assert_eq!(model.attention_items[3].repo_name, "epsilon"); // 9 behind
        assert_eq!(model.attention_items[4].repo_name, "theta"); // 6 behind
        assert_eq!(model.attention_items[5].repo_name, "zeta"); // 4 behind

        assert_eq!(model.release_snapshot.title, "wordcraft v0.22.0 DMG ready");
        assert_eq!(model.release_snapshot.subtitle, "177 MB · local v0.21.0");
        assert_eq!(model.backup, BackupSnapshotState::Missing);

        let notice = model.notice.expect("attention notice");
        assert_eq!(notice.severity, OverviewSeverity::Danger);
        assert!(notice.message.contains("5 repos behind"));
        assert!(notice.message.contains("1 stale Git lock"));
        assert!(notice.message.contains("1 installer update ready"));
    }

    #[test]
    fn shorten_home_path_handles_home_prefix_and_other_paths() {
        assert_eq!(
            shorten_home_path(
                Path::new("/Users/dev/codes/ArtCraft"),
                Some(Path::new("/Users/dev"))
            ),
            "~/codes/ArtCraft"
        );
        assert_eq!(
            shorten_home_path(Path::new("/Users/dev"), Some(Path::new("/Users/dev"))),
            "~"
        );
        assert_eq!(
            shorten_home_path(
                Path::new("/Volumes/Dev/ArtCraft"),
                Some(Path::new("/Users/dev"))
            ),
            "/Volumes/Dev/ArtCraft"
        );
    }
}
