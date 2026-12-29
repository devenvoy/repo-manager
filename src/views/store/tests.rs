//! Unit tests for App Store discovery filtering, sorting, release-note cleanup, and previews.

use super::detail::{format_date, note_lines, preview_label, release_window};
use super::{
    StoreCounts, collect_categories, compute_store_counts, empty_state_copy, format_filter_label,
    matches_store_filter, resolve_active_category, select_featured_app, sort_store_items,
};
use crate::controllers::store_controller::{StoreFilter, StoreSort};
use crate::store_catalog::{StoreApp, StoreRelease};
use release_desk_core::app_catalog::AppActionState;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn sample_app(key: &str, name: &str, category: &str, published_at: Option<&str>) -> StoreApp {
    StoreApp {
        key: key.into(),
        project_id: 1,
        project_name: "ArtCraft".into(),
        project_directory: PathBuf::from("/tmp"),
        provider: "github".into(),
        owner: "storytold".into(),
        repository: key.into(),
        name: name.into(),
        description: "Sample desktop application.".into(),
        category: category.into(),
        icon_path: None,
        images: Vec::new(),
        bundle_name: format!("{key}.app"),
        releases: vec![StoreRelease {
            tag: "v1.0.0".into(),
            notes: String::new(),
            published_at: published_at.map(str::to_string),
            assets: Vec::new(),
        }],
        show_in_store: None,
    }
}

#[test]
fn filters_use_cached_state_and_do_not_assume_unknown_is_installable() {
    let update = AppActionState::UpdateAvailable {
        installed_version: "1".into(),
        latest_version: "2".into(),
    };
    let installed = AppActionState::UpToDate {
        version: "1".into(),
    };
    assert!(matches_store_filter(StoreFilter::All, None));
    assert!(!matches_store_filter(StoreFilter::Installed, None));
    assert!(!matches_store_filter(StoreFilter::Updates, None));
    assert!(!matches_store_filter(StoreFilter::Available, None));
    assert!(matches_store_filter(StoreFilter::Updates, Some(&update)));
    assert!(matches_store_filter(StoreFilter::Installed, Some(&update)));
    assert!(matches_store_filter(
        StoreFilter::Installed,
        Some(&installed)
    ));
    assert!(matches_store_filter(
        StoreFilter::Available,
        Some(&AppActionState::Installable)
    ));
}

#[test]
fn counts_and_filter_labels_hide_zero_noise() {
    let a = sample_app("a", "Alpha", "Design", Some("2026-01-01T00:00:00Z"));
    let b = sample_app("b", "Beta", "Developer", Some("2026-02-01T00:00:00Z"));
    let c = sample_app("c", "Gamma", "Design", Some("2026-03-01T00:00:00Z"));
    let d = sample_app("d", "Delta", " ", None);
    let listings = vec![&a, &b, &c, &d];
    let mut states = HashMap::new();
    states.insert(
        "a".into(),
        AppActionState::UpdateAvailable {
            installed_version: "0.9".into(),
            latest_version: "1.0".into(),
        },
    );
    states.insert(
        "b".into(),
        AppActionState::UpToDate {
            version: "1.0".into(),
        },
    );
    states.insert("c".into(), AppActionState::Installable);

    assert_eq!(
        compute_store_counts(&listings, &states),
        StoreCounts {
            updates: 1,
            installed: 2,
            available: 1,
        }
    );
    assert_eq!(format_filter_label(StoreFilter::All, 0), "Discover");
    assert_eq!(format_filter_label(StoreFilter::Updates, 0), "Updates");
    assert_eq!(format_filter_label(StoreFilter::Updates, 2), "Updates 2");
    assert_eq!(format_filter_label(StoreFilter::Installed, 0), "Installed");
    assert_eq!(
        format_filter_label(StoreFilter::Installed, 3),
        "Installed 3"
    );
    assert_eq!(format_filter_label(StoreFilter::Available, 0), "Available");
    assert_eq!(
        format_filter_label(StoreFilter::Available, 4),
        "Available 4"
    );
}

#[test]
fn categories_sort_skip_blanks_and_fall_back_safely() {
    let a = sample_app("a", "Alpha", "Photography", None);
    let b = sample_app("b", "Beta", "Design", None);
    let c = sample_app("c", "Gamma", "   ", None);
    let d = sample_app("d", "Delta", "Design", None);
    let categories = collect_categories(&[&a, &b, &c, &d]);
    assert_eq!(categories, vec!["All", "Design", "Photography"]);
    assert_eq!(resolve_active_category("Design", &categories), "Design");
    assert_eq!(resolve_active_category("Removed", &categories), "All");
}

#[test]
fn sorting_and_featured_selection_are_deterministic() {
    let a = sample_app("a", "zeta", "Design", Some("2026-01-01T00:00:00Z"));
    let b = sample_app("b", "Alpha", "Design", Some("2026-02-01T00:00:00Z"));
    let c = sample_app("c", "Beta", "Design", Some("2026-02-01T00:00:00Z"));
    let mut items = vec![&a, &c, &b];

    sort_store_items(&mut items, StoreSort::Name);
    assert_eq!(
        items.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(),
        vec!["b", "c", "a"]
    );

    sort_store_items(&mut items, StoreSort::RecentlyUpdated);
    assert_eq!(
        items.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(),
        vec!["b", "c", "a"]
    );

    let states = HashMap::new();
    assert_eq!(
        select_featured_app(&items, &states).map(|i| i.key.as_str()),
        Some("b")
    );

    let mut update_states = HashMap::new();
    update_states.insert(
        "a".into(),
        AppActionState::UpdateAvailable {
            installed_version: "0.9".into(),
            latest_version: "1.0".into(),
        },
    );
    assert_eq!(
        select_featured_app(&items, &update_states).map(|i| i.key.as_str()),
        Some("a")
    );
}

#[test]
fn empty_state_copy_matches_active_filter() {
    assert_eq!(
        empty_state_copy(StoreFilter::All, " fig ", "All").0,
        "No matching apps"
    );
    assert_eq!(
        empty_state_copy(StoreFilter::All, "", "Design").0,
        "No apps in this category"
    );
    assert_eq!(
        empty_state_copy(StoreFilter::Updates, "", "All").0,
        "All caught up"
    );
    assert_eq!(
        empty_state_copy(StoreFilter::Installed, "", "All").0,
        "Nothing installed yet"
    );
    assert_eq!(
        empty_state_copy(StoreFilter::Available, "", "All").0,
        "Everything is installed"
    );
}

#[test]
fn release_notes_hide_markdown_noise_and_raw_links() {
    let notes = "## What's Changed\n* Fixed export crash by @dev in https://github.com/x/y/pull/1\n\n**Full Changelog**: https://github.com/x/y/compare/1...2";
    assert_eq!(note_lines(notes), vec!["Fixed export crash"]);
}

#[test]
fn release_notes_skip_developer_noise_and_dates_are_readable() {
    let notes = "## What's Changed\n* ci: update build job by @dev\n* M7: home tests wait for files\n* Community batch 1: 22 reviewed fixes\n* fix(ui): page stays open after double-click (#42) by @dev in https://github.com/x/y/pull/42";
    assert_eq!(
        note_lines(notes),
        vec!["Page stays open after double-click"]
    );
    assert_eq!(format_date("2026-10-18T04:05:18Z"), "Oct 18, 2026");
}

#[test]
fn release_notes_clean_markdown_links_backticks_and_checkboxes() {
    let notes = concat!(
        "<!-- auto-generated -->\n",
        "---\n",
        "- [x] Added **fast** `ProRAW` export ([docs](https://example.com/docs)) ([#99](https://github.com/x/y/pull/99))\n",
        "- style(lint): run rustfmt\n",
        "- perf(render): cut frame time in half (#101) by @dev\n",
        "### New Contributors\n",
        "* @alice made their first contribution in https://github.com/x/y/pull/102"
    );
    assert_eq!(
        note_lines(notes),
        vec!["Added fast ProRAW export (docs)", "Cut frame time in half"]
    );
}

#[test]
fn format_date_rejects_malformed_dates_and_handles_single_digit_day() {
    assert_eq!(format_date("2026-03-05T00:00:00Z"), "Mar 5, 2026");
    assert_eq!(format_date("foo-01-bar"), "foo-01-bar");
    assert_eq!(format_date("2026-01-00"), "2026-01-00");
}

#[test]
fn release_window_bounds_many_releases_around_active_selection() {
    assert_eq!(release_window(0, 0, 4), (0, 0));
    assert_eq!(release_window(3, 2, 4), (0, 3));
    assert_eq!(release_window(10, 0, 4), (0, 4));
    assert_eq!(release_window(10, 5, 4), (3, 7));
    assert_eq!(release_window(10, 9, 4), (6, 10));
    assert_eq!(release_window(10, 99, 4), (6, 10));
}

#[test]
fn preview_label_formats_readable_stems_and_skips_hashes() {
    assert_eq!(
        preview_label(Path::new("/tmp/ui-layout.png")),
        Some("UI Layout".into())
    );
    assert_eq!(
        preview_label(Path::new("/tmp/01-raw_workspace.webp")),
        Some("RAW Workspace".into())
    );
    assert_eq!(
        preview_label(Path::new("/tmp/a8f3b29c0e1d4f56a7b8.png")),
        None
    );
}
