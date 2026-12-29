//! Unit tests for Project Sources filtering, clone review path checks, and directory helpers.

use super::*;

#[test]
fn search_matches_metadata_case_insensitively_and_filters_selection() {
    let repo = SourceRepository {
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
    };
    assert!(matches_repository(&repo, "  PALICAD ", SourceFilter::All));
    assert!(matches_repository(&repo, "3d", SourceFilter::Selected));
    assert!(matches_repository(&repo, "dart", SourceFilter::All));
    assert!(!matches_repository(&repo, "other", SourceFilter::All));
    assert!(!matches_repository(&repo, "", SourceFilter::Unselected));
    assert!(matches_repository(&repo, "", SourceFilter::Selected));
}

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

fn sample_repo(name: &str, selected: bool, clone_url: &str) -> SourceRepository {
    SourceRepository {
        name: name.into(),
        full_name: format!("org/{name}"),
        description: None,
        stars: 0,
        forks: 0,
        primary_language: None,
        is_private: false,
        is_fork: false,
        clone_url: clone_url.into(),
        default_branch: "main".into(),
        selected,
    }
}

fn sample_source(provider: &str, handle: &str, repos: Vec<SourceRepository>) -> WorkspaceSource {
    WorkspaceSource {
        handle: handle.into(),
        display_name: None,
        avatar_url: None,
        bio: None,
        provider: provider.into(),
        repositories: repos,
    }
}

#[test]
fn stats_and_summary_handle_empty_single_and_multiple_sources() {
    let empty = sample_source("github", "empty", vec![]);
    let stats = source_stats(&empty);
    assert_eq!(stats.selected, 0);
    assert_eq!(stats.accessible, 0);
    assert_eq!(stats.pct, 0);
    assert_eq!(stats.fill_ratio, 0.0);
    assert_eq!(source_summary_subtitle(&[empty]), "1 connected profile");

    let s1 = sample_source(
        "github",
        "storytold",
        vec![
            sample_repo("figcraft", true, ""),
            sample_repo("cadcraft", false, ""),
        ],
    );
    let s2 = sample_source(
        "gitlab",
        "tangency",
        vec![sample_repo("soundcraft", true, "")],
    );
    assert_eq!(source_stats(&s1).pct, 50);
    assert_eq!(
        source_summary_subtitle(&[s1, s2]),
        "2 profiles · 2 / 3 tracked"
    );
}

#[test]
fn provider_labels_and_urls_stay_concise_and_safe() {
    assert_eq!(provider_label("local"), "Local");
    assert_eq!(provider_label("custom"), "Custom");
    assert_eq!(provider_label("github"), "GitHub");
    assert_eq!(provider_label("aws_codecommit"), "AWS CodeCommit");

    let gh = sample_source("github", "storytold", vec![]);
    assert_eq!(profile_url_for_source(&gh), "https://github.com/storytold");

    let local = sample_source("local", "local-repos", vec![]);
    assert_eq!(profile_url_for_source(&local), "");

    let custom = sample_source(
        "custom",
        "team",
        vec![sample_repo(
            "app",
            true,
            "https://git.example.com/team/app.git",
        )],
    );
    assert_eq!(
        profile_url_for_source(&custom),
        "https://git.example.com/team"
    );
}
