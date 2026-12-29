//! Pure classification, summary, formatting, and sizing helpers for Project Sources dialogs.

use super::super::avatar::provider_choice;
use crate::components::badge::PillVariant;
use crate::workspace_sources::{RepoKey, SourceRepository, WorkspaceSource};
use release_desk_core::project::DiskLayout;
use release_desk_git::DestinationKind;
use std::collections::HashMap;
use std::path::PathBuf;

pub(super) type IconMap = HashMap<(String, String, String), PathBuf>;

pub(super) const REVIEW_MIN_H: f32 = 300.;
pub(super) const REVIEW_MAX_H: f32 = 540.;
const REVIEW_CHROME_H: f32 = 178.;
pub(super) const REVIEW_ROW_H: f32 = 46.;
const REVIEW_SECTION_HEADER_H: f32 = 28.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PickerCounts {
    pub(super) total: usize,
    pub(super) selected: usize,
    pub(super) unselected: usize,
    pub(super) cloned: usize,
    pub(super) actionable: usize,
    pub(super) empty_dirs: usize,
    pub(super) selected_conflicts: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PickerBadge {
    pub(super) label: &'static str,
    pub(super) variant: PillVariant,
    pub(super) show_check: bool,
    pub(super) detail: Option<&'static str>,
}

pub(super) fn plural_repositories(count: usize) -> String {
    if count == 1 {
        "1 repository".to_string()
    } else {
        format!("{count} repositories")
    }
}

pub(super) fn disk_layout_label(disk_layout: DiskLayout) -> &'static str {
    match disk_layout {
        DiskLayout::Grouped => "Grouped (owner/repo)",
        DiskLayout::Flat => "Flat (repo)",
    }
}

pub(super) fn provider_display_name(provider: &str) -> &'static str {
    if provider.eq_ignore_ascii_case("local") {
        "Local"
    } else if provider.eq_ignore_ascii_case("custom") {
        "Custom"
    } else {
        provider_choice(provider).label()
    }
}

pub(super) fn icon_cache_key(
    provider: &str,
    owner: &str,
    repo_name: &str,
) -> (String, String, String) {
    (
        provider.to_ascii_lowercase(),
        owner.to_ascii_lowercase(),
        repo_name.to_ascii_lowercase(),
    )
}

pub(super) fn conflict_detail(dest_kind: &DestinationKind) -> &'static str {
    match dest_kind {
        DestinationKind::NonGitDir => "Folder has files",
        DestinationKind::WrongRoot { .. } => "Different Git root",
        DestinationKind::Symlink(_) => "Symlink path",
        DestinationKind::Unreadable(_) => "Cannot access path",
        DestinationKind::EmptyDir => "Empty folder",
        DestinationKind::GitRepo => "Already cloned",
        DestinationKind::Missing => "New folder",
    }
}

pub(super) fn classify_picker_badge(dest_kind: &DestinationKind, selected: bool) -> PickerBadge {
    if dest_kind.is_git_repo() {
        PickerBadge {
            label: "Cloned",
            variant: PillVariant::Success,
            show_check: true,
            detail: None,
        }
    } else if *dest_kind == DestinationKind::EmptyDir {
        PickerBadge {
            label: "Empty dir",
            variant: PillVariant::Warning,
            show_check: false,
            detail: Some("Empty folder"),
        }
    } else if !dest_kind.is_clonable() {
        PickerBadge {
            label: "Conflict",
            variant: PillVariant::Danger,
            show_check: false,
            detail: Some(conflict_detail(dest_kind)),
        }
    } else if selected {
        PickerBadge {
            label: "Ready",
            variant: PillVariant::Primary,
            show_check: false,
            detail: None,
        }
    } else {
        PickerBadge {
            label: "Remote",
            variant: PillVariant::Neutral,
            show_check: false,
            detail: None,
        }
    }
}

pub(super) fn review_badge_for_ready(is_empty_dir: bool) -> PickerBadge {
    if is_empty_dir {
        PickerBadge {
            label: "Empty dir",
            variant: PillVariant::Warning,
            show_check: false,
            detail: Some("Existing empty folder"),
        }
    } else {
        PickerBadge {
            label: "Ready",
            variant: PillVariant::Success,
            show_check: false,
            detail: None,
        }
    }
}

pub(super) fn review_badge_for_skipped(dest_kind: &DestinationKind) -> PickerBadge {
    if dest_kind.is_git_repo() {
        PickerBadge {
            label: "Cloned",
            variant: PillVariant::Success,
            show_check: true,
            detail: Some("Already cloned"),
        }
    } else {
        PickerBadge {
            label: "Conflict",
            variant: PillVariant::Danger,
            show_check: false,
            detail: Some(conflict_detail(dest_kind)),
        }
    }
}

pub(super) fn compute_picker_counts(
    source: &WorkspaceSource,
    destinations: &HashMap<RepoKey, DestinationKind>,
) -> PickerCounts {
    let mut counts = PickerCounts {
        total: source.repositories.len(),
        selected: 0,
        unselected: 0,
        cloned: 0,
        actionable: 0,
        empty_dirs: 0,
        selected_conflicts: 0,
    };

    for repo in &source.repositories {
        let key = RepoKey::from_source_repo(source, repo);
        let dest_kind = destinations.get(&key).unwrap_or(&DestinationKind::Missing);
        if dest_kind.is_git_repo() {
            counts.cloned += 1;
        }
        if repo.selected {
            counts.selected += 1;
            if dest_kind.is_clonable() {
                counts.actionable += 1;
                if *dest_kind == DestinationKind::EmptyDir {
                    counts.empty_dirs += 1;
                }
            } else if !dest_kind.is_git_repo() {
                counts.selected_conflicts += 1;
            }
        } else {
            counts.unselected += 1;
        }
    }

    counts
}

pub(super) fn summarize_picker_footer(counts: PickerCounts) -> String {
    let mut parts = vec![format!("{} selected", counts.selected)];
    if counts.actionable > 0 {
        parts.push(format!("{} ready to clone", counts.actionable));
    } else if counts.selected > 0 && counts.cloned > 0 {
        parts.push("all selected already cloned or blocked".to_string());
    }
    if counts.selected_conflicts > 0 {
        let word = if counts.selected_conflicts == 1 {
            "conflict"
        } else {
            "conflicts"
        };
        parts.push(format!("{} {word}", counts.selected_conflicts));
    }
    parts.join(" · ")
}

pub(super) fn repo_row_meta(
    source: &WorkspaceSource,
    repo: &SourceRepository,
    badge_detail: Option<&'static str>,
) -> String {
    let mut parts = Vec::with_capacity(4);
    let owner = crate::repository_git::repository_owner(source, repo);
    if !owner.eq_ignore_ascii_case(&source.handle) && !owner.is_empty() {
        parts.push(owner.to_string());
    }
    if let Some(lang) = repo
        .primary_language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        parts.push(lang.to_string());
    }
    let branch = repo.default_branch.trim();
    if !branch.is_empty() {
        parts.push(branch.to_string());
    }
    if repo.is_private {
        parts.push("Private".to_string());
    } else if repo.is_fork {
        parts.push("Fork".to_string());
    }
    if let Some(detail) = badge_detail {
        parts.push(detail.to_string());
    }
    parts.join(" · ")
}

pub(super) fn review_sheet_height(ready_count: usize, skipped_count: usize) -> f32 {
    let mut body_h = (ready_count.max(1) as f32) * REVIEW_ROW_H + 12.;
    if skipped_count > 0 {
        body_h += REVIEW_SECTION_HEADER_H + (skipped_count as f32) * REVIEW_ROW_H + 16.;
    }
    (REVIEW_CHROME_H + body_h).clamp(REVIEW_MIN_H, REVIEW_MAX_H)
}

pub(super) fn review_headline(handle: &str, ready_count: usize) -> String {
    if ready_count == 0 {
        format!("Nothing new to clone from @{handle}")
    } else {
        format!(
            "{} from @{handle} will be cloned",
            plural_repositories(ready_count)
        )
    }
}

pub(super) fn review_safety_text(empty_dir_count: usize) -> String {
    if empty_dir_count > 0 {
        format!(
            "Existing folders are never overwritten or deleted. {empty_dir_count} empty folder(s) will be populated."
        )
    } else {
        "Existing folders and cloned repositories are never overwritten or deleted.".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use release_desk_git::SymlinkState;

    fn sample_repo(name: &str, selected: bool) -> SourceRepository {
        SourceRepository {
            name: name.into(),
            full_name: format!("storytold/{name}"),
            description: None,
            stars: 0,
            forks: 0,
            primary_language: Some("Rust".into()),
            is_private: false,
            is_fork: false,
            clone_url: format!("https://github.com/storytold/{name}.git"),
            default_branch: "main".into(),
            selected,
        }
    }

    fn sample_source(repos: Vec<SourceRepository>) -> WorkspaceSource {
        WorkspaceSource {
            handle: "storytold".into(),
            display_name: None,
            avatar_url: None,
            bio: None,
            provider: "github".into(),
            repositories: repos,
        }
    }

    #[test]
    fn picker_badges_distinguish_cloned_empty_conflict_ready_and_remote() {
        let cloned = classify_picker_badge(&DestinationKind::GitRepo, true);
        assert_eq!(cloned.label, "Cloned");
        assert_eq!(cloned.variant, PillVariant::Success);
        assert!(cloned.show_check);

        let empty = classify_picker_badge(&DestinationKind::EmptyDir, true);
        assert_eq!(empty.label, "Empty dir");
        assert_eq!(empty.variant, PillVariant::Warning);

        let non_git = classify_picker_badge(&DestinationKind::NonGitDir, true);
        assert_eq!(non_git.label, "Conflict");
        assert_eq!(non_git.variant, PillVariant::Danger);
        assert_eq!(non_git.detail, Some("Folder has files"));

        let symlink = classify_picker_badge(&DestinationKind::Symlink(SymlinkState::Broken), false);
        assert_eq!(symlink.label, "Conflict");
        assert_eq!(symlink.detail, Some("Symlink path"));

        let ready = classify_picker_badge(&DestinationKind::Missing, true);
        assert_eq!(ready.label, "Ready");
        assert_eq!(ready.variant, PillVariant::Primary);

        let remote = classify_picker_badge(&DestinationKind::Missing, false);
        assert_eq!(remote.label, "Remote");
        assert_eq!(remote.variant, PillVariant::Neutral);
    }

    #[test]
    fn picker_counts_and_footer_summary_track_every_bucket() {
        let source = sample_source(vec![
            sample_repo("a", true),
            sample_repo("b", true),
            sample_repo("c", true),
            sample_repo("d", true),
            sample_repo("e", false),
        ]);
        let mut destinations = HashMap::new();
        destinations.insert(
            RepoKey::from_source_repo(&source, &source.repositories[0]),
            DestinationKind::GitRepo,
        );
        destinations.insert(
            RepoKey::from_source_repo(&source, &source.repositories[1]),
            DestinationKind::EmptyDir,
        );
        destinations.insert(
            RepoKey::from_source_repo(&source, &source.repositories[2]),
            DestinationKind::NonGitDir,
        );
        destinations.insert(
            RepoKey::from_source_repo(&source, &source.repositories[3]),
            DestinationKind::Missing,
        );

        let counts = compute_picker_counts(&source, &destinations);
        assert_eq!(counts.total, 5);
        assert_eq!(counts.selected, 4);
        assert_eq!(counts.unselected, 1);
        assert_eq!(counts.cloned, 1);
        assert_eq!(counts.actionable, 2);
        assert_eq!(counts.empty_dirs, 1);
        assert_eq!(counts.selected_conflicts, 1);
        assert_eq!(
            summarize_picker_footer(counts),
            "4 selected · 2 ready to clone · 1 conflict"
        );
    }

    #[test]
    fn pluralization_review_copy_and_height_stay_accurate() {
        assert_eq!(plural_repositories(0), "0 repositories");
        assert_eq!(plural_repositories(1), "1 repository");
        assert_eq!(plural_repositories(82), "82 repositories");

        assert_eq!(
            review_headline("storytold", 0),
            "Nothing new to clone from @storytold"
        );
        assert_eq!(
            review_headline("storytold", 1),
            "1 repository from @storytold will be cloned"
        );
        assert!(review_safety_text(2).contains("2 empty folder(s)"));

        assert_eq!(review_sheet_height(0, 0), REVIEW_MIN_H);
        assert_eq!(review_sheet_height(1, 0), REVIEW_MIN_H);
        assert!(review_sheet_height(4, 2) > REVIEW_MIN_H);
        assert_eq!(review_sheet_height(80, 12), REVIEW_MAX_H);
    }

    #[test]
    fn repo_meta_includes_external_owner_and_conflict_detail() {
        let source = sample_source(vec![]);
        let mut repo = sample_repo("soundcraft", true);
        repo.full_name = "tangency-labs/soundcraft".into();
        repo.is_private = true;

        assert_eq!(
            repo_row_meta(&source, &repo, Some("Folder has files")),
            "tangency-labs · Rust · main · Private · Folder has files"
        );
    }

    #[test]
    fn icon_cache_key_normalizes_case() {
        assert_eq!(
            icon_cache_key("GitHub", "StoryTold", "FigCraft"),
            ("github".into(), "storytold".into(), "figcraft".into())
        );
    }
}
