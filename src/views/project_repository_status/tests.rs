//! Unit tests for Repositories split view status labels, editors, rail buckets, and language bars.

use super::types::{
    BadgeTone, RepoHealthBucket, build_language_bar_segments, can_review_clone,
    classify_health_bucket, derive_rail_badge, format_ahead_behind, is_stale_lock, row_activity,
};
use super::*;
use release_desk_git::{CloneState, CloneStatus, DestinationKind};
use release_desk_store::source_fetcher::LanguageUsage;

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

#[test]
fn editor_short_name_keeps_header_compact() {
    let vscode = ExternalEditor {
        id: "vscode",
        name: "Visual Studio Code",
        app_name: "Visual Studio Code",
        icon_kind: EditorIconKind::VsCode,
    };
    let zed = ExternalEditor {
        id: "zed",
        name: "Zed",
        app_name: "Zed",
        icon_kind: EditorIconKind::Zed,
    };
    assert_eq!(vscode.short_name(), "VS Code");
    assert_eq!(zed.short_name(), "Zed");
}

#[test]
fn ahead_behind_formatting_handles_all_combinations() {
    assert_eq!(format_ahead_behind(None, None), None);
    assert_eq!(format_ahead_behind(Some(0), Some(0)), None);
    assert_eq!(format_ahead_behind(Some(3), Some(0)), Some("↑3".into()));
    assert_eq!(format_ahead_behind(Some(0), Some(4)), Some("↓4".into()));
    assert_eq!(format_ahead_behind(Some(2), Some(5)), Some("↑2 ↓5".into()));
}

#[test]
fn rail_badge_and_filter_bucket_surface_locks_and_counts() {
    let behind = status(CloneStatus::Behind, true);
    let locks = vec![".git/index.lock".to_string()];

    assert!(is_stale_lock(Some(&behind), &locks));
    assert_eq!(
        classify_health_bucket(Some(&behind), None, &locks),
        RepoHealthBucket::Issue
    );
    assert_eq!(
        derive_rail_badge(None, None, Some(&behind), Some(0), Some(4), &locks),
        ("Lock".to_string(), BadgeTone::Danger)
    );
    assert_eq!(
        derive_rail_badge(None, None, Some(&behind), Some(0), Some(4), &[]),
        ("↓4".to_string(), BadgeTone::Warning)
    );
    assert_eq!(
        classify_health_bucket(Some(&behind), None, &[]),
        RepoHealthBucket::Behind
    );
    assert!(RepoRailFilter::Behind.matches(RepoHealthBucket::Behind));
    assert!(!RepoRailFilter::Clean.matches(RepoHealthBucket::Behind));
    assert!(RepoRailFilter::Issues.matches(RepoHealthBucket::Issue));
}

#[test]
fn language_bar_segments_normalize_without_overflow() {
    let usages = vec![
        LanguageUsage {
            name: "Rust".into(),
            percentage: 90.0,
        },
        LanguageUsage {
            name: "TOML".into(),
            percentage: 5.0,
        },
        LanguageUsage {
            name: "Shell".into(),
            percentage: 5.0,
        },
    ];
    let segments = build_language_bar_segments(&usages, 2);
    let sum: f32 = segments.iter().map(|(_, r)| *r).sum();
    assert_eq!(segments.len(), 2);
    assert!(
        (sum - 1.0).abs() < 1e-4,
        "expected normalized sum 1.0, got {sum}"
    );
}
