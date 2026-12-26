//! Pure domain-to-view presentation model for the Projects Hub.
//!
//! Keeps aggregation, path formatting, truthful lock/issue health summary, and age formatting
//! free of GPUI and filesystem I/O so every edge case is deterministically testable.

use crate::workspace::{ProviderChoice, WorkspaceProject};
use release_desk_core::project::DiskLayout;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Live Git health snapshot and optional cached artwork path for one project.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HubProjectHealth {
    /// Tracked repositories with an available update / behind remote.
    pub updates: usize,
    /// Tracked repositories with stale `.git` lock files (strictly lock files).
    pub locks: usize,
    /// Tracked repositories with non-lock issues (failed probe, error state, or incomplete clone).
    pub issues: usize,
    /// Tracked repositories checked and clean (not behind, locked, or errored).
    pub clean: usize,
    /// Unix timestamp (seconds) of the latest completed project check, if any.
    pub last_checked_at: Option<u64>,
    /// Optional org avatar or repository icon path for the 32×32 project tile.
    pub artwork_path: Option<PathBuf>,
}

impl HubProjectHealth {
    /// Total repositories with observed health state.
    pub const fn observed_count(&self) -> usize {
        self.clean + self.updates + self.locks + self.issues
    }

    /// Total red-severity items (stale locks + non-lock errors/incomplete clones).
    pub const fn alert_count(&self) -> usize {
        self.locks + self.issues
    }
}

/// Semantic tone driving the health/status pill and bar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectHealthTone {
    Ok,
    Warning,
    Danger,
    Neutral,
}

/// Actionable state derived from live Git health when available, or persisted setup data otherwise.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectAttention {
    /// No source profiles connected yet.
    NeedsSources,
    /// Sources exist, but zero repositories are selected for tracking.
    NeedsRepositories,
    /// Configured, not yet checked against Git health.
    Ready,
    /// Live Git checks observed clean/behind/lock/issue counts.
    LiveHealth,
}

/// Aggregate header counters across all configured projects.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HubSummary {
    pub project_count: usize,
    pub source_count: usize,
    pub selected_repos: usize,
    pub discovered_repos: usize,
    pub total_updates: usize,
    pub total_locks: usize,
    pub total_issues: usize,
    pub observed_repos: usize,
    pub needs_setup_count: usize,
}

impl HubSummary {
    /// Formats a compact, tabular-numeral subtitle line matching `docs/redesign-app.html`.
    pub fn subtitle(self) -> String {
        let projects = plural(self.project_count, "project", "projects");
        let repos = if self.selected_repos == 1 {
            "1 tracked repo".to_string()
        } else {
            format!("{} tracked repos", self.selected_repos)
        };

        if self.observed_repos > 0 {
            let mut parts = vec![projects, repos];
            if self.total_updates > 0 {
                parts.push(format!("{} updates behind", self.total_updates));
            } else {
                parts.push("up to date".to_string());
            }
            if self.total_locks > 0 {
                parts.push(plural(self.total_locks, "lock", "locks"));
            }
            if self.total_issues > 0 {
                parts.push(plural(self.total_issues, "issue", "issues"));
            }
            return parts.join(" · ");
        }

        let sources = plural(self.source_count, "source", "sources");
        if self.needs_setup_count > 0 {
            let verb = if self.needs_setup_count == 1 {
                "needs"
            } else {
                "need"
            };
            format!(
                "{projects} · {sources} · {repos} · {} {verb} setup",
                self.needs_setup_count
            )
        } else {
            format!("{projects} · {sources} · {repos}")
        }
    }
}

/// Immutable, pre-formatted view data for a single project card or list row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectCardView {
    pub id: u128,
    pub name: String,
    pub provider: ProviderChoice,
    pub provider_subtitle: String,
    pub short_path: String,
    pub full_path: String,
    pub layout_label: &'static str,
    pub selected_repos: usize,
    pub discovered_repos: usize,
    /// Coverage percentage (`0..=100`) when `discovered_repos > 0` and no live health is present.
    pub coverage_pct: Option<u8>,
    pub clean_count: usize,
    pub updates_count: usize,
    pub alerts_count: usize,
    pub attention: ProjectAttention,
    pub tone: ProjectHealthTone,
    /// Compact text for the List-mode pill badge (e.g. `"26 behind · 1 lock"`).
    pub badge_label: String,
    /// Bottom-left summary text for Grid cards (e.g. `"26 behind · 1 lock · 2 clean"`).
    pub card_footer_label: String,
    /// List-mode meta column (`"29 repos · Flat"`).
    pub list_meta_label: String,
    /// Right-aligned relative check timestamp (e.g. `"8m ago"`), empty if never checked.
    pub checked_label: String,
    pub tooltip_text: String,
    /// Optional org avatar or repository icon path for the 32×32 rounded-square tile.
    pub artwork_path: Option<PathBuf>,
    /// True when the bundled provider SVG uses dark-only primary ink needing a light plate in dark mode.
    pub dark_svg_ink: bool,
}

/// Computes aggregate counts across all projects in the hub.
pub fn build_hub_summary(
    projects: &[WorkspaceProject],
    healths: &HashMap<u128, HubProjectHealth>,
) -> HubSummary {
    let mut summary = HubSummary {
        project_count: projects.len(),
        ..HubSummary::default()
    };

    for project in projects {
        summary.source_count += project.sources.len();
        let mut selected = 0usize;
        let mut discovered = 0usize;
        for source in &project.sources {
            discovered += source.repositories.len();
            selected += source.repositories.iter().filter(|r| r.selected).count();
        }
        summary.selected_repos += selected;
        summary.discovered_repos += discovered;

        if let Some(health) = healths.get(&project.id) {
            summary.total_updates += health.updates;
            summary.total_locks += health.locks;
            summary.total_issues += health.issues;
            summary.observed_repos += health.observed_count();
        }
        if project.sources.is_empty() || selected == 0 {
            summary.needs_setup_count += 1;
        }
    }

    summary
}

/// Projects one [`WorkspaceProject`] + optional [`HubProjectHealth`] into a [`ProjectCardView`].
pub fn build_project_card(
    project: &WorkspaceProject,
    health: Option<&HubProjectHealth>,
    home: Option<&Path>,
    now_unix: u64,
) -> ProjectCardView {
    let sources_count = project.sources.len();
    let discovered_repos: usize = project.sources.iter().map(|s| s.repositories.len()).sum();
    let selected_repos: usize = project
        .sources
        .iter()
        .flat_map(|s| &s.repositories)
        .filter(|r| r.selected)
        .count();

    let clean_count = health.map_or(0, |h| h.clean);
    let updates_count = health.map_or(0, |h| h.updates);
    let locks_count = health.map_or(0, |h| h.locks);
    let issues_count = health.map_or(0, |h| h.issues);
    let alerts_count = locks_count + issues_count;
    let observed = clean_count + updates_count + alerts_count;

    let (attention, tone, badge_label, card_footer_label) = if observed > 0 {
        let tone = if alerts_count > 0 {
            ProjectHealthTone::Danger
        } else if updates_count > 0 {
            ProjectHealthTone::Warning
        } else {
            ProjectHealthTone::Ok
        };
        let badge = format_health_badge(updates_count, locks_count, issues_count, clean_count);
        let footer = format_health_footer(updates_count, locks_count, issues_count, clean_count);
        (ProjectAttention::LiveHealth, tone, badge, footer)
    } else if sources_count == 0 {
        (
            ProjectAttention::NeedsSources,
            ProjectHealthTone::Warning,
            "Add source".to_string(),
            "No sources yet".to_string(),
        )
    } else if selected_repos == 0 {
        (
            ProjectAttention::NeedsRepositories,
            ProjectHealthTone::Warning,
            "Select repos".to_string(),
            format!(
                "{discovered_repos} discovered · {}",
                plural(sources_count, "source", "sources")
            ),
        )
    } else {
        (
            ProjectAttention::Ready,
            ProjectHealthTone::Neutral,
            format!("{selected_repos} tracked"),
            format!("{selected_repos}/{discovered_repos} repos"),
        )
    };

    let coverage_pct = if observed == 0 && discovered_repos > 0 {
        let pct = ((selected_repos as f64 / discovered_repos as f64) * 100.0).round() as u8;
        Some(pct.min(100))
    } else {
        None
    };

    let full_path = project.directory.display().to_string();
    let short_path = shorten_home_path(&project.directory, home);
    let provider_subtitle = format_provider_subtitle(
        project.provider,
        &project.account,
        project.custom_host.as_deref(),
    );
    let layout_label = match project.disk_layout {
        DiskLayout::Grouped => "Grouped",
        DiskLayout::Flat => "Flat",
    };

    let checked_label = health
        .and_then(|h| h.last_checked_at)
        .map(|ts| format_relative_age(ts, now_unix))
        .unwrap_or_default();

    let list_meta_label = format!("{selected_repos} repos · {layout_label}");
    let tooltip_text = if checked_label.is_empty() {
        format!(
            "{}\n{}\n{} · {}",
            project.name, full_path, provider_subtitle, card_footer_label
        )
    } else {
        format!(
            "{}\n{}\n{} · {} · Checked {}",
            project.name, full_path, provider_subtitle, card_footer_label, checked_label
        )
    };

    ProjectCardView {
        id: project.id,
        name: project.name.clone(),
        provider: project.provider,
        provider_subtitle,
        short_path,
        full_path,
        layout_label,
        selected_repos,
        discovered_repos,
        coverage_pct,
        clean_count,
        updates_count,
        alerts_count,
        attention,
        tone,
        badge_label,
        card_footer_label,
        list_meta_label,
        checked_label,
        tooltip_text,
        artwork_path: health.and_then(|h| h.artwork_path.clone()),
        dark_svg_ink: provider_has_dark_svg_ink(project.provider),
    }
}

/// Formats truthful bottom-left health summary for Grid cards, keeping locks and other issues distinct.
pub fn format_health_footer(updates: usize, locks: usize, issues: usize, clean: usize) -> String {
    let mut parts = Vec::with_capacity(4);
    if updates > 0 {
        parts.push(format!("{updates} behind"));
    }
    if locks > 0 {
        parts.push(plural(locks, "lock", "locks"));
    }
    if issues > 0 {
        parts.push(plural(issues, "issue", "issues"));
    }
    if clean > 0 || parts.is_empty() {
        parts.push(format!("{clean} clean"));
    }
    parts.join(" · ")
}

/// Formats compact badge text for List rows, keeping `"lock"` strictly for stale Git locks.
pub fn format_health_badge(updates: usize, locks: usize, issues: usize, clean: usize) -> String {
    let alerts = locks + issues;
    let alert_label = if locks > 0 && issues == 0 {
        plural(locks, "lock", "locks")
    } else if issues > 0 && locks == 0 {
        plural(issues, "issue", "issues")
    } else {
        plural(alerts, "issue", "issues")
    };

    if updates > 0 && alerts > 0 {
        format!("{updates} behind · {alert_label}")
    } else if alerts > 0 {
        alert_label
    } else if updates > 0 {
        format!("{updates} behind")
    } else {
        format!("{clean} clean")
    }
}

/// Formats elapsed time between `checked_ts` and `now_unix` as `"just now"`, `"8m ago"`, `"2h ago"`, or `"3d ago"`.
pub fn format_relative_age(checked_ts: u64, now_unix: u64) -> String {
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

/// Returns current UNIX epoch seconds for relative age labels.
pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Replaces a leading `home` directory prefix with `~` for compact display.
pub fn shorten_home_path(path: &Path, home: Option<&Path>) -> String {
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

/// Formats provider + account/host metadata without dangling separators.
pub fn format_provider_subtitle(
    provider: ProviderChoice,
    account: &str,
    custom_host: Option<&str>,
) -> String {
    let label = short_provider_label(provider);
    let trimmed_account = account.trim().trim_start_matches('@');
    if !trimmed_account.is_empty() {
        return format!("{label} · @{trimmed_account}");
    }

    if let Some(host) = custom_host.map(str::trim).filter(|h| !h.is_empty()) {
        let display_host = url::Url::parse(host)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| host.to_string());
        return format!("{label} · {display_host}");
    }

    label.to_string()
}

/// Concise provider name suited for compact card subtitles.
pub const fn short_provider_label(provider: ProviderChoice) -> &'static str {
    match provider {
        ProviderChoice::Custom => "Custom Git",
        other => other.label(),
    }
}

/// Returns true for bundled provider SVGs whose fills are too dark to read on Carbon Dark surfaces.
pub const fn provider_has_dark_svg_ink(provider: ProviderChoice) -> bool {
    matches!(
        provider,
        ProviderChoice::GitHub | ProviderChoice::AwsCodeCommit
    )
}

fn plural(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}
