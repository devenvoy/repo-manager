//! Unit tests for Project Settings / Properties pure helpers and cache feedback states.

use super::*;

fn status(
    project_id: u128,
    running: bool,
    recreate: bool,
    completed: usize,
    total: usize,
    failed: bool,
    detail: &str,
) -> ProjectCacheStatus {
    ProjectCacheStatus {
        project_id,
        running,
        recreate,
        completed,
        total,
        detail: detail.to_string(),
        failed,
    }
}

#[test]
fn disk_layout_labels_match_redesign_copy() {
    assert_eq!(disk_layout_label(DiskLayout::Flat), "Flat");
    assert_eq!(disk_layout_label(DiskLayout::Grouped), "Grouped");
}

#[test]
fn format_account_chip_avoids_empty_or_double_at() {
    assert_eq!(
        format_account_chip("GitHub", "devenvoy"),
        "GitHub · @devenvoy"
    );
    assert_eq!(
        format_account_chip("GitHub", "@devenvoy"),
        "GitHub · @devenvoy"
    );
    assert_eq!(format_account_chip("GitHub", "   "), "GitHub");
    assert_eq!(format_account_chip("GitHub", "@"), "GitHub");
}

#[test]
fn cache_button_state_handles_idle_running_and_other_project_busy() {
    let idle = cache_button_state(1, None);
    assert!(!idle.disabled);
    assert!(!idle.clear_loading);
    assert!(!idle.recreate_loading);
    assert_eq!(idle.clear_label, "Clear");
    assert_eq!(idle.recreate_label, "Recreate");

    let clearing = status(1, true, false, 0, 0, false, "Clearing…");
    let clearing_state = cache_button_state(1, Some(&clearing));
    assert!(clearing_state.disabled);
    assert!(clearing_state.clear_loading);
    assert!(!clearing_state.recreate_loading);
    assert_eq!(clearing_state.clear_label, "Clearing…");

    let recreating = status(1, true, true, 2, 5, false, "Scanning…");
    let recreating_state = cache_button_state(1, Some(&recreating));
    assert!(recreating_state.disabled);
    assert!(!recreating_state.clear_loading);
    assert!(recreating_state.recreate_loading);
    assert_eq!(recreating_state.recreate_label, "Recreating…");

    let other_running = cache_button_state(2, Some(&recreating));
    assert!(other_running.disabled);
    assert!(!other_running.clear_loading);
    assert!(!other_running.recreate_loading);
    assert_eq!(
        other_running.disabled_tooltip,
        Some("Another project's cache operation is currently running.")
    );

    let other_finished = status(2, false, true, 5, 5, false, "Done");
    assert!(!cache_button_state(1, Some(&other_finished)).disabled);
}

#[test]
fn cache_feedback_covers_running_progress_success_failure_and_other_project() {
    assert_eq!(build_cache_feedback(1, None), None);

    let running = status(1, true, true, 3, 10, false, "Scanned 3 of 10 · figcraft");
    let fb = build_cache_feedback(1, Some(&running)).unwrap();
    assert_eq!(fb.tone, CacheFeedbackTone::Running);
    assert_eq!(fb.title, "Recreating icons");
    assert_eq!(fb.progress, Some((3, 10)));

    let clamped = status(1, true, true, 12, 10, false, "Finishing");
    assert_eq!(
        build_cache_feedback(1, Some(&clamped)).unwrap().progress,
        Some((10, 10))
    );

    let ok = status(1, false, false, 0, 0, false, "Project cache cleared.");
    let ok_fb = build_cache_feedback(1, Some(&ok)).unwrap();
    assert_eq!(ok_fb.tone, CacheFeedbackTone::Success);
    assert_eq!(ok_fb.title, "Cache cleared");
    assert_eq!(ok_fb.progress, None);

    let err = status(1, false, true, 2, 2, true, "Permission denied");
    let err_fb = build_cache_feedback(1, Some(&err)).unwrap();
    assert_eq!(err_fb.tone, CacheFeedbackTone::Failure);
    assert_eq!(err_fb.title, "Cache action failed");

    let busy_elsewhere = build_cache_feedback(2, Some(&running)).unwrap();
    assert_eq!(busy_elsewhere.tone, CacheFeedbackTone::BusyElsewhere);
    assert_eq!(build_cache_feedback(2, Some(&ok)), None);
}
