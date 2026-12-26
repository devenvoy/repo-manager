//! Focused unit tests for the Projects Hub presentation model.

use super::model::{
    HubProjectHealth, ProjectAttention, ProjectHealthTone, build_hub_summary, build_project_card,
    format_health_badge, format_health_footer, format_provider_subtitle, format_relative_age,
    provider_has_dark_svg_ink, shorten_home_path,
};
use crate::workspace::{ProviderChoice, WorkspaceProject};
use crate::workspace_sources::{RepositoryListMode, SourceRepository, WorkspaceSource};
use release_desk_core::project::DiskLayout;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn repo(name: &str, selected: bool) -> SourceRepository {
    SourceRepository {
        name: name.to_string(),
        full_name: format!("acme/{name}"),
        description: None,
        stars: 0,
        forks: 0,
        primary_language: None,
        is_private: false,
        is_fork: false,
        clone_url: format!("https://github.com/acme/{name}.git"),
        default_branch: "main".to_string(),
        selected,
    }
}

fn source(handle: &str, repos: Vec<SourceRepository>) -> WorkspaceSource {
    WorkspaceSource {
        handle: handle.to_string(),
        display_name: None,
        avatar_url: None,
        bio: None,
        provider: "github".to_string(),
        repositories: repos,
    }
}

#[allow(clippy::too_many_arguments)]
fn project(
    id: u128,
    name: &str,
    dir: &str,
    provider: ProviderChoice,
    account: &str,
    custom_host: Option<&str>,
    layout: DiskLayout,
    sources: Vec<WorkspaceSource>,
) -> WorkspaceProject {
    WorkspaceProject {
        id,
        name: name.to_string(),
        directory: PathBuf::from(dir),
        provider,
        account: account.to_string(),
        custom_host: custom_host.map(str::to_string),
        credential_ref: None,
        disk_layout: layout,
        sources,
        repository_list_mode: RepositoryListMode::Grouped,
    }
}

#[test]
fn hub_summary_separates_locks_from_other_issues() {
    let none = HashMap::new();
    let empty = build_hub_summary(&[], &none);
    assert_eq!(empty.subtitle(), "0 projects · 0 sources · 0 tracked repos");

    let two = vec![
        project(
            1,
            "ArtCraft",
            "/Users/dev/Code/ArtCraft",
            ProviderChoice::GitHub,
            "devenvoy",
            None,
            DiskLayout::Flat,
            vec![source("storytold", vec![repo("a", true), repo("b", false)])],
        ),
        project(
            2,
            "Empty One",
            "/Users/dev/Code/Empty",
            ProviderChoice::GitLab,
            "dev",
            None,
            DiskLayout::Grouped,
            vec![],
        ),
    ];
    let s2 = build_hub_summary(&two, &none);
    assert_eq!(s2.needs_setup_count, 1);
    assert_eq!(
        s2.subtitle(),
        "2 projects · 1 source · 1 tracked repo · 1 needs setup"
    );

    let mut live = HashMap::new();
    live.insert(
        1,
        HubProjectHealth {
            updates: 26,
            locks: 1,
            issues: 2,
            clean: 2,
            last_checked_at: Some(1_000),
            artwork_path: None,
        },
    );
    let s_live = build_hub_summary(&two, &live);
    assert_eq!(s_live.total_updates, 26);
    assert_eq!(s_live.total_locks, 1);
    assert_eq!(s_live.total_issues, 2);
    assert_eq!(
        s_live.subtitle(),
        "2 projects · 1 tracked repo · 26 updates behind · 1 lock · 2 issues"
    );
}

#[test]
fn card_renders_live_health_and_falls_back_honestly_when_unchecked() {
    let home = Some(Path::new("/Users/dev"));
    let now = 1_480; // 8 minutes after 1_000

    let p = project(
        1,
        "ArtCraft",
        "/Users/dev/Code/ArtCraft",
        ProviderChoice::GitHub,
        "devenvoy",
        None,
        DiskLayout::Flat,
        vec![source(
            "storytold",
            vec![repo("a", true), repo("b", true), repo("c", false)],
        )],
    );

    let lock_and_issue = HubProjectHealth {
        updates: 26,
        locks: 1,
        issues: 2,
        clean: 2,
        last_checked_at: Some(1_000),
        artwork_path: Some(PathBuf::from("/tmp/artcraft.png")),
    };
    let live_card = build_project_card(&p, Some(&lock_and_issue), home, now);
    assert_eq!(live_card.attention, ProjectAttention::LiveHealth);
    assert_eq!(live_card.tone, ProjectHealthTone::Danger);
    assert_eq!(live_card.alerts_count, 3);
    assert_eq!(
        live_card.card_footer_label,
        "26 behind · 1 lock · 2 issues · 2 clean"
    );
    assert_eq!(live_card.badge_label, "26 behind · 3 issues");
    assert_eq!(live_card.list_meta_label, "2 repos · Flat");
    assert_eq!(live_card.checked_label, "8m ago");
    assert_eq!(live_card.coverage_pct, None);
    assert_eq!(
        live_card.artwork_path.as_deref(),
        Some(Path::new("/tmp/artcraft.png"))
    );

    let unchecked = build_project_card(&p, None, home, now);
    assert_eq!(unchecked.attention, ProjectAttention::Ready);
    assert_eq!(unchecked.tone, ProjectHealthTone::Neutral);
    assert_eq!(unchecked.badge_label, "2 tracked");
    assert_eq!(unchecked.coverage_pct, Some(67));
    assert_eq!(unchecked.checked_label, "");

    let no_sources = build_project_card(
        &project(
            2,
            "Fresh",
            "/Users/dev/Code/Fresh",
            ProviderChoice::GitHub,
            "dev",
            None,
            DiskLayout::Flat,
            vec![],
        ),
        None,
        home,
        now,
    );
    assert_eq!(no_sources.attention, ProjectAttention::NeedsSources);
    assert_eq!(no_sources.tone, ProjectHealthTone::Warning);
    assert_eq!(no_sources.badge_label, "Add source");
    assert_eq!(no_sources.short_path, "~/Code/Fresh");
}

#[test]
fn formatting_helpers_keep_locks_and_issues_truthful() {
    assert_eq!(
        format_health_footer(26, 1, 0, 2),
        "26 behind · 1 lock · 2 clean"
    );
    assert_eq!(format_health_footer(0, 0, 2, 5), "2 issues · 5 clean");
    assert_eq!(format_health_footer(0, 0, 0, 5), "5 clean");

    assert_eq!(format_health_badge(26, 1, 0, 2), "26 behind · 1 lock");
    assert_eq!(format_health_badge(2, 0, 1, 5), "2 behind · 1 issue");
    assert_eq!(format_health_badge(0, 1, 1, 0), "2 issues");
    assert_eq!(format_health_badge(0, 2, 0, 1), "2 locks");
    assert_eq!(format_health_badge(0, 0, 3, 1), "3 issues");
    assert_eq!(format_health_badge(4, 0, 0, 10), "4 behind");
    assert_eq!(format_health_badge(0, 0, 0, 10), "10 clean");

    assert_eq!(format_relative_age(1_000, 1_020), "just now");
    assert_eq!(format_relative_age(1_000, 1_480), "8m ago");
    assert_eq!(format_relative_age(1_000, 8_200), "2h ago");
    assert_eq!(format_relative_age(1_000, 260_200), "3d ago");

    let home = Some(Path::new("/Users/dev"));
    assert_eq!(shorten_home_path(Path::new("/Users/dev"), home), "~");
    assert_eq!(
        shorten_home_path(Path::new("/Users/dev/projects/desk"), home),
        "~/projects/desk"
    );
    assert_eq!(
        shorten_home_path(Path::new("/Users/dev2/other"), home),
        "/Users/dev2/other"
    );
    assert_eq!(
        format_provider_subtitle(ProviderChoice::GitHub, "  ", None),
        "GitHub"
    );
    assert_eq!(
        format_provider_subtitle(ProviderChoice::Forgejo, "", Some("https://code.corp.dev")),
        "Forgejo · code.corp.dev"
    );
    assert_eq!(
        format_provider_subtitle(ProviderChoice::GitHub, "@alice", None),
        "GitHub · @alice"
    );

    assert!(provider_has_dark_svg_ink(ProviderChoice::GitHub));
    assert!(provider_has_dark_svg_ink(ProviderChoice::AwsCodeCommit));
    assert!(!provider_has_dark_svg_ink(ProviderChoice::GitLab));
}
