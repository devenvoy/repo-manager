use crate::app::ReleaseDesk;
use crate::modules::remote_probe::{ProbeTarget, RemoteProbe as _, TieredRemoteProbe};
use crate::modules::repo_cache::{
    CachedRepoRecord, RepoCache, StoredCommit, reset_trace_counters, thread_trace_snapshot,
};
use crate::modules::scheduler_service::{TriggerCoalescer, TriggerKind, VolumeConcurrencyLimiter};
use crate::repository_git::{RepositoryTarget, revalidate_or_inspect_target};
use crate::workspace::{ProjectSection, ProviderChoice, WorkspaceProject};
use crate::workspace_sources::{RepoKey, RepositoryListMode, SourceRepository, WorkspaceSource};
use gpui_kit::{AppContext as _, TestAppContext, VisualTestContext};
use release_desk_core::project::DiskLayout;
use release_desk_git::{CloneStatus, DestinationKind};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn git_run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .expect("git failed");
    assert!(
        out.status.success(),
        "git {:?} in {}: {}",
        args,
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn init_local_repo(dir: &Path, extra_init_args: &[&str]) {
    std::fs::create_dir_all(dir).unwrap();
    let mut init = vec!["init", "-b", "main"];
    init.extend_from_slice(extra_init_args);
    git_run(dir, &init);
    git_run(dir, &["config", "user.email", "test@example.com"]);
    git_run(dir, &["config", "user.name", "Test"]);
    std::fs::write(dir.join("README.md"), "initial\n").unwrap();
    git_run(dir, &["add", "."]);
    git_run(dir, &["commit", "-m", "initial"]);
}

fn commit_file(dir: &Path, name: &str, contents: &str) {
    std::fs::write(dir.join(name), contents).unwrap();
    git_run(dir, &["add", "."]);
    git_run(dir, &["commit", "-m", "update"]);
}

pub(super) fn synthetic_project(nonexistent_dir: &Path, count: usize) -> WorkspaceProject {
    let repos: Vec<SourceRepository> = (0..count)
        .map(|i| SourceRepository {
            name: format!("repo-{i:02}"),
            full_name: format!("owner/repo-{i:02}"),
            description: Some(format!("Synthetic repository {i}")),
            stars: i as u32,
            forks: 0,
            primary_language: Some("Rust".into()),
            is_private: false,
            is_fork: false,
            clone_url: format!("https://github.com/owner/repo-{i:02}.git"),
            default_branch: "main".into(),
            selected: true,
        })
        .collect();
    WorkspaceProject {
        id: 909_001,
        name: "Synthetic-29".into(),
        directory: nonexistent_dir.to_path_buf(),
        provider: ProviderChoice::GitHub,
        account: "owner".into(),
        custom_host: None,
        credential_ref: None,
        repository_list_mode: RepositoryListMode::Grouped,
        disk_layout: DiskLayout::Grouped,
        sources: vec![WorkspaceSource {
            handle: "owner".into(),
            display_name: None,
            avatar_url: None,
            bio: None,
            provider: "github".into(),
            repositories: repos,
        }],
    }
}

#[gpui_kit::test]
async fn t1_t2_cached_repositories_tab_paints_zero_subprocesses_zero_project_fs_and_survives_restart(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("cache.sqlite3");
    // Intentionally non-existent project directory on disk: any FS access is caught by trace counters
    // and proves cache paint never touches the project volume.
    let project_dir = temp.path().join("missing-volume-dir");
    let project = synthetic_project(&project_dir, 29);

    let now = crate::modules::repo_cache::now_unix_secs();
    let records: Vec<CachedRepoRecord> = project.sources[0]
        .repositories
        .iter()
        .enumerate()
        .map(|(idx, repo)| {
            let key = project.repo_key(&project.sources[0], repo);
            CachedRepoRecord {
                project_id: project.id,
                key,
                destination: DestinationKind::GitRepo,
                status: if idx % 7 == 0 {
                    CloneStatus::Behind
                } else {
                    CloneStatus::Current
                },
                branch: Some("main".into()),
                head_sha: Some(format!("{idx:040x}")),
                remote_sha: Some(format!("{idx:040x}")),
                probed_remote_sha: Some(if idx % 7 == 0 {
                    format!("{:040x}", idx + 1000)
                } else {
                    format!("{idx:040x}")
                }),
                ahead_count: Some(0),
                behind_count: Some(if idx % 7 == 0 { 2 } else { 0 }),
                error_message: None,
                status_slow_skipped: idx == 3,
                probe_failed_reason: (idx == 5).then(|| "network".to_string()),
                fetched: true,
                dirty_tracked: Some(false),
                dirty_tracked_at: Some(now),
                has_untracked: Some(false),
                has_untracked_at: Some(now),
                recent_commits: vec![StoredCommit {
                    hash: "abcd1234abcd1234abcd1234abcd1234abcd1234".into(),
                    short_hash: "abcd123".into(),
                    author_name: "Dev".into(),
                    date: "2026-11-25".into(),
                    message: "cached commit".into(),
                }],
                icon_path: None,
                latest_release_tag: Some("v1.2.0".into()),
                latest_release_date: Some("2026-11-20".into()),
                latest_release_assets: Vec::new(),
                installed_version: (idx == 1).then(|| "v1.1.0".into()),
                last_inspected_at: Some(now),
                last_probed_at: Some(now),
                last_fetched_at: Some(now),
                fingerprint: None,
                ..Default::default()
            }
        })
        .collect();

    {
        let cache = RepoCache::open_at(&db_path).unwrap();
        cache.upsert_repos_batch(&records).unwrap();
    }

    // Simulate app restart by opening a fresh RepoCache + fresh ReleaseDesk window.
    let reopened_cache = Arc::new(RepoCache::open_at(&db_path).unwrap());
    let (window, view) = cx.update(|cx| {
        gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| ReleaseDesk::new(window, cx))
        })
        .unwrap()
    });
    let mut vcx = VisualTestContext::from_window(window, cx);

    view.update(cx, |this, cx| {
        this.projects = vec![project.clone()];
        this.selected_project_id = Some(project.id);
        this.project_section = ProjectSection::Overview;
        cx.notify();
    });
    vcx.run_until_parked();

    // Measure only cached hydration + opening Repositories tab + first frame render.
    reset_trace_counters();
    let t0 = Instant::now();
    let _ = vcx.update_window(window, |_, _, cx| {
        view.update(cx, |this, cx| {
            this.set_repo_cache(reopened_cache.clone());
            this.project_section = ProjectSection::Repositories;
            assert_eq!(
                crate::app::project_load_action(this.project_section, false, true, false, false),
                crate::app::ProjectLoadAction::None,
                "opening Repositories tab must not trigger inspect or fetch"
            );
            cx.notify();
        });
    });
    vcx.run_until_parked();
    let elapsed = t0.elapsed();
    let snap = thread_trace_snapshot();

    assert!(
        elapsed < Duration::from_millis(100),
        "cached hydration + paint took {elapsed:?}, expected <100ms"
    );
    assert_eq!(
        snap.git_subprocesses, 0,
        "cached Repositories paint must spawn 0 git subprocesses"
    );
    assert_eq!(
        snap.project_fs_accesses, 0,
        "cached Repositories paint must make 0 project FS accesses"
    );

    view.read_with(cx, |this, _| {
        let rt = this.jobs.project(project.id).expect("project runtime");
        assert!(!rt.is_any_busy());
        assert_eq!(rt.repos().len(), 29);
    });
    // D6 guard: setting a cached selected repository + re-painting must still run zero subprocesses/FS IO.
    view.update(cx, |this, cx| {
        let first_key = project.selected_repo_keys().into_iter().next().unwrap();
        this.jobs.project_mut(project.id).selected_repository = Some(first_key);
        cx.notify();
    });
    reset_trace_counters();
    vcx.run_until_parked();
    let snap2 = thread_trace_snapshot();
    assert_eq!(
        snap2.git_subprocesses, 0,
        "D6: paint after selecting cached repo must run 0 subprocesses"
    );
    assert_eq!(
        snap2.project_fs_accesses, 0,
        "D6: paint after selecting cached repo must run 0 project FS accesses"
    );
}

#[test]
fn t3_fingerprint_hit_runs_zero_subprocesses_and_miss_re_inspects_across_loose_worktree_and_reftable()
 {
    let temp = tempfile::tempdir().unwrap();
    let loose_dir = temp.path().join("loose");
    init_local_repo(&loose_dir, &[]);

    let base_for_wt = temp.path().join("base-wt");
    init_local_repo(&base_for_wt, &[]);
    let worktree_dir = temp.path().join("worktree-checkout");
    git_run(
        &base_for_wt,
        &[
            "worktree",
            "add",
            "-b",
            "feature-main",
            worktree_dir.to_str().unwrap(),
        ],
    );
    assert!(
        worktree_dir.join(".git").is_file(),
        "worktree must have .git file"
    );

    let reftable_dir = temp.path().join("reftable");
    init_local_repo(&reftable_dir, &["--ref-format=reftable"]);

    let cases = [
        ("loose", loose_dir.clone(), "main"),
        ("worktree", worktree_dir.clone(), "feature-main"),
        ("reftable", reftable_dir.clone(), "main"),
    ];

    let icon_map = HashMap::new();
    for (name, dir, branch) in cases {
        let target = RepositoryTarget {
            project_root: temp.path().to_path_buf(),
            key: RepoKey::new("local", "local", "owner", name),
            source_index: 0,
            repo_index: 0,
            provider: "local".into(),
            account: "owner".into(),
            name: name.into(),
            url: dir.to_string_lossy().into_owned(),
            branch: branch.into(),
            credential_ref: None,
            endpoint: None,
            path: dir.clone(),
        };

        // Initial uncached inspect captures fingerprint.
        let (first_rec, timed_out) = revalidate_or_inspect_target(
            1,
            &target,
            None,
            false,
            &icon_map,
            Duration::from_secs(10),
        );
        assert!(!timed_out);
        assert!(
            first_rec.fingerprint.is_some(),
            "{name}: fingerprint missing"
        );
        let first_sha = first_rec.head_sha.clone().expect("head sha");

        // Unchanged repo with check_dirty_tracked = false -> 0 git subprocesses!
        reset_trace_counters();
        let (hit_rec, _) = revalidate_or_inspect_target(
            1,
            &target,
            Some(&first_rec),
            false,
            &icon_map,
            Duration::from_secs(10),
        );
        let hit_snap = thread_trace_snapshot();
        assert_eq!(
            hit_snap.git_subprocesses, 0,
            "{name}: unchanged repo revalidation must run 0 git subprocesses"
        );
        assert_eq!(hit_rec.head_sha.as_deref(), Some(first_sha.as_str()));

        // Advance branch HEAD -> fingerprint miss triggers ref re-inspection & new SHA.
        commit_file(&dir, "change.txt", "v2\n");
        reset_trace_counters();
        let (miss_rec, _) = revalidate_or_inspect_target(
            1,
            &target,
            Some(&hit_rec),
            false,
            &icon_map,
            Duration::from_secs(10),
        );
        let miss_snap = thread_trace_snapshot();
        assert!(
            miss_snap.git_subprocesses >= 1,
            "{name}: fingerprint miss must re-inspect refs"
        );
        assert_ne!(
            miss_rec.head_sha.as_deref(),
            Some(first_sha.as_str()),
            "{name}: head_sha must update after commit"
        );
    }
}

#[test]
fn t6_slow_status_timeout_marks_status_slow_skipped_and_aimd_drops_concurrency() {
    let temp = tempfile::tempdir().unwrap();
    let repo_dir = temp.path().join("slow-repo");
    init_local_repo(&repo_dir, &[]);
    let target = RepositoryTarget {
        project_root: temp.path().to_path_buf(),
        key: RepoKey::new("local", "local", "owner", "slow-repo"),
        source_index: 0,
        repo_index: 0,
        provider: "local".into(),
        account: "owner".into(),
        name: "slow-repo".into(),
        url: repo_dir.to_string_lossy().into_owned(),
        branch: "main".into(),
        credential_ref: None,
        endpoint: None,
        path: repo_dir.clone(),
    };
    let icon_map = HashMap::new();
    let (baseline, _) =
        revalidate_or_inspect_target(42, &target, None, false, &icon_map, Duration::from_secs(10));

    // Force dirty_tracked timeout on a fingerprint-hit repo -> keeps valid state + flags status_slow_skipped.
    let (slow_rec, timed_out) = revalidate_or_inspect_target(
        42,
        &target,
        Some(&baseline),
        true,
        &icon_map,
        Duration::from_nanos(1),
    );
    assert!(timed_out);
    assert!(slow_rec.status_slow_skipped);
    assert_eq!(slow_rec.head_sha, baseline.head_sha);

    // Verify AIMD limiter drops from 2 -> 1 and persists via RepoCache.
    let cache = RepoCache::open_at(&temp.path().join("cache.sqlite3")).unwrap();
    let limiter = VolumeConcurrencyLimiter::new();
    let dev = crate::modules::scheduler_service::volume_dev_for_path(&repo_dir);
    assert_eq!(limiter.current_limit(dev, false, Some(&cache)), 2);
    limiter.record_sample(dev, false, 12_000.0, true, Some(&cache));
    assert_eq!(limiter.current_limit(dev, false, Some(&cache)), 1);

    // New limiter instance reads persisted limit = 1 from SQLite cache.
    let limiter2 = VolumeConcurrencyLimiter::new();
    assert_eq!(limiter2.current_limit(dev, false, Some(&cache)), 1);
}

#[test]
fn coalescer_dedupes_focus_events_and_probe_detects_remote_sha_without_fetching_objects() {
    let mut coalescer = TriggerCoalescer::default();
    assert!(coalescer.request(7, TriggerKind::Focus, Duration::from_secs(30)));
    // Duplicate while active or inside cooldown is skipped.
    assert!(!coalescer.request(7, TriggerKind::Focus, Duration::from_secs(30)));
    coalescer.complete(7, TriggerKind::Focus);
    assert!(!coalescer.request(7, TriggerKind::Focus, Duration::from_secs(30)));
    // Manual check is distinct.
    assert!(coalescer.request(7, TriggerKind::ManualCheck, Duration::from_secs(30)));

    let temp = tempfile::tempdir().unwrap();
    let bare_remote = temp.path().join("remote.git");
    std::fs::create_dir_all(&bare_remote).unwrap();
    git_run(&bare_remote, &["init", "--bare", "-b", "main"]);

    let seed = temp.path().join("seed");
    init_local_repo(&seed, &[]);
    git_run(
        &seed,
        &["remote", "add", "origin", bare_remote.to_str().unwrap()],
    );
    git_run(&seed, &["push", "-u", "origin", "main"]);

    let local_clone = temp.path().join("local-clone");
    git_run(
        temp.path(),
        &[
            "clone",
            bare_remote.to_str().unwrap(),
            local_clone.to_str().unwrap(),
        ],
    );

    let target = RepositoryTarget {
        project_root: temp.path().to_path_buf(),
        key: RepoKey::new("local", "local", "owner", "local-clone"),
        source_index: 0,
        repo_index: 0,
        provider: "local".into(),
        account: "owner".into(),
        name: "local-clone".into(),
        url: bare_remote.to_string_lossy().into_owned(),
        branch: "main".into(),
        credential_ref: None,
        endpoint: None,
        path: local_clone.clone(),
    };
    let icon_map = HashMap::new();
    let (mut rec, _) =
        revalidate_or_inspect_target(9, &target, None, false, &icon_map, Duration::from_secs(10));

    // Push a second commit to bare_remote without fetching in local_clone.
    commit_file(&seed, "upstream.txt", "new upstream commit\n");
    git_run(&seed, &["push", "origin", "main"]);

    let probe = TieredRemoteProbe::new();
    let probed = probe.probe_batch(
        &[ProbeTarget {
            key: target.key.clone(),
            clone_url: target.url.clone(),
            default_branch: target.branch.clone(),
            credential_ref: None,
            endpoint: None,
        }],
        None,
        &AtomicBool::new(false),
    );
    assert_eq!(probed.len(), 1);
    rec.probed_remote_sha = probed[0].remote_sha.clone();
    assert!(rec.has_probed_update());
    assert_eq!(rec.effective_clone_status(), CloneStatus::Behind);
    assert_eq!(
        git_run(&local_clone, &["rev-list", "--count", "HEAD..origin/main"]),
        "0",
        "probe must not fetch upstream objects into local origin/main"
    );
}

#[gpui_kit::test]
async fn c1_c7_ten_focus_events_in_5s_launch_at_most_one_visible_batch_and_interval_loop_runs_under_fake_clock(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let project = synthetic_project(temp.path(), 20);
    let fake_clock = Arc::new(crate::modules::scheduler_service::FakeClock::new(1_000_000));
    let config = crate::app::SchedulerConfig {
        clock: fake_clock.clone(),
        focus_cooldown: Duration::from_secs(60),
        check_interval: Duration::from_secs(15 * 60),
        startup_delay: Duration::from_millis(200),
        auto_start: true,
    };
    let (window, view) = cx.update(|cx| {
        gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| ReleaseDesk::new_with_config(config.clone(), window, cx))
        })
        .unwrap()
    });
    let vcx = VisualTestContext::from_window(window, cx);

    view.update(cx, |this, cx| {
        this.projects = vec![project.clone()];
        this.selected_project_id = Some(project.id);
        this.tab = crate::state::WorkspaceTab::ProjectHub;
        this.project_section = ProjectSection::Repositories;
        // Also select the last repository (index 19, off-screen in the virtual list)
        // so the test proves Focus scopes to `selected ∪ visible`, not all 20.
        let last_key = project.repo_key(&project.sources[0], &project.sources[0].repositories[19]);
        this.select_repository(last_key, cx);
        this.scheduler_batches_started = 0;
        this.trigger_coalescer =
            crate::modules::scheduler_service::TriggerCoalescer::new(fake_clock.clone());
        cx.notify();
    });
    vcx.run_until_parked();

    // Advance GPUI fake background clock past startup_delay -> Startup scheduler fires once.
    vcx.background_executor
        .advance_clock(Duration::from_millis(250));
    vcx.run_until_parked();
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(20));
        vcx.background_executor
            .advance_clock(Duration::from_millis(110));
        vcx.run_until_parked();
        if view.read_with(cx, |this, _| {
            !this
                .jobs
                .project(project.id)
                .is_some_and(|r| r.is_any_busy())
        }) {
            break;
        }
    }
    view.update(cx, |this, _| {
        assert_eq!(
            this.scheduler_batches_started, 1,
            "start_scheduler_loop startup trigger must run in tests too"
        );
        this.scheduler_batches_started = 0;
    });

    // Fire 10 focus events within 5 seconds on fake clock.
    view.update(cx, |this, cx| {
        let mut expected_scoped = this.visible_repo_keys.lock().unwrap().clone();
        if expected_scoped.is_empty() {
            for repo in project.sources[0].repositories.iter().take(6) {
                expected_scoped.insert(project.repo_key(&project.sources[0], repo));
            }
        }
        if let Some(sel) = this
            .jobs
            .project(project.id)
            .and_then(|r| r.selected_repository.clone())
        {
            expected_scoped.insert(sel);
        }
        for step in 0..10 {
            if step > 0 {
                fake_clock.advance(Duration::from_millis(500));
            }
            this.on_window_focus(cx);
        }
        assert_eq!(
            this.scheduler_batches_started, 1,
            "10 focus events in 5s must launch at most 1 batch"
        );
        let rt = this.jobs.project(project.id).unwrap();
        assert!(
            rt.check_total > 0 && rt.check_total < 20,
            "focus batch must NOT scan all 20 repos, got {}",
            rt.check_total
        );
        assert_eq!(
            rt.check_total,
            expected_scoped.len(),
            "focus batch must cover selected ∪ currently visible rows"
        );
    });

    // Wait for focus batch to settle.
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(20));
        vcx.background_executor
            .advance_clock(Duration::from_millis(110));
        vcx.run_until_parked();
        if view.read_with(cx, |this, _| {
            !this
                .jobs
                .project(project.id)
                .is_some_and(|r| r.is_any_busy())
        }) {
            break;
        }
    }

    // Advance FakeClock past 60s -> next Focus can trigger cleanly.
    fake_clock.advance(Duration::from_secs(61));
    view.update(cx, |this, cx| {
        this.on_window_focus(cx);
        assert_eq!(this.scheduler_batches_started, 2);
    });
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(20));
        vcx.background_executor
            .advance_clock(Duration::from_millis(110));
        vcx.run_until_parked();
        if view.read_with(cx, |this, _| {
            !this
                .jobs
                .project(project.id)
                .is_some_and(|r| r.is_any_busy())
        }) {
            break;
        }
    }

    // Advance both FakeClock & GPUI executor past 15m interval -> Interval trigger fires cleanly.
    fake_clock.advance(Duration::from_secs(15 * 60 + 5));
    vcx.background_executor
        .advance_clock(Duration::from_secs(15 * 60 + 5));
    vcx.run_until_parked();
    view.update(cx, |this, _| {
        assert_eq!(
            this.scheduler_batches_started, 3,
            "start_scheduler_loop interval trigger must fire after check_interval"
        );
    });
}

#[gpui_kit::test]
async fn c7_desktop_ui_menus_navigation_dismiss_and_always_visible_scrollbars(
    cx: &mut TestAppContext,
) {
    use gpui_kit::component::ActiveTheme as _;

    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::menu::install(cx);
    });

    let menu_count = cx.update(|cx| gpui_kit::base::GlobalState::global(cx).app_menus().len());
    let expected_menu_count = if cfg!(target_os = "macos") { 6 } else { 5 };
    assert_eq!(
        menu_count, expected_menu_count,
        "desktop menu bar must install Release Desk + File (macOS) or File, Edit, View, Tools, Window menus"
    );

    let temp = tempfile::tempdir().unwrap();
    let project = synthetic_project(temp.path(), 3);
    let config = crate::app::SchedulerConfig {
        auto_start: false,
        ..Default::default()
    };
    let (window, view) = cx.update(|cx| {
        gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| ReleaseDesk::new_with_config(config, window, cx))
        })
        .unwrap()
    });
    let mut vcx = VisualTestContext::from_window(window, cx);
    vcx.run_until_parked();

    // ScrollbarMode::Always is enforced by apply_appearance so scrollbars remain visible.
    view.read_with(cx, |_, cx| {
        assert_eq!(
            cx.theme().scrollbar_mode,
            gpui_kit::component::scroll::ScrollbarMode::Always
        );
    });

    // Menu actions navigate and GoBack restores prior view.
    view.update(cx, |this, cx| {
        this.projects = vec![project.clone()];
        this.selected_project_id = Some(project.id);
        this.source_dialog = crate::views::project_sources::SourceDialog::Select(0);
        this.dismiss_active_dialog(cx);
        assert_eq!(
            this.source_dialog,
            crate::views::project_sources::SourceDialog::Closed,
            "DismissDialog / Esc must close active source dialog"
        );
        this.selected_store_image = Some(1);
        this.dismiss_active_dialog(cx);
        assert_eq!(this.selected_store_image, None);
    });

    vcx.dispatch_action(crate::menu::NavAppStore);
    vcx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(this.tab, crate::state::WorkspaceTab::AppStore);
    });

    vcx.dispatch_action(crate::menu::NavSettings);
    vcx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(this.tab, crate::state::WorkspaceTab::Settings);
    });

    vcx.dispatch_action(crate::menu::GoBack);
    vcx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(this.tab, crate::state::WorkspaceTab::AppStore);
    });
}

#[gpui_kit::test]
async fn bug4_fetch_behind_then_pull_syncs_status_cache_presentation_and_commits(
    cx: &mut TestAppContext,
) {
    use super::phase3_clone_and_state_tests::{git, init_remote, make_repo, test_project};
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let seed = temp.path().join("seed");
    init_remote(&seed);
    let bare = temp.path().join("remote.git");
    git(
        temp.path(),
        &[
            "clone",
            "--bare",
            seed.to_str().unwrap(),
            bare.to_str().unwrap(),
        ],
    );
    let project = test_project(
        temp.path(),
        vec![make_repo("app", bare.to_string_lossy().into_owned())],
    );
    let local = project.directory.join("owner").join("app");
    std::fs::create_dir_all(local.parent().unwrap()).unwrap();
    git(
        temp.path(),
        &[
            "clone",
            "-b",
            "main",
            bare.to_str().unwrap(),
            local.to_str().unwrap(),
        ],
    );

    // Push a second commit from seed into bare so local is 1 commit behind.
    std::fs::write(seed.join("CHANGELOG.md"), "v2\n").unwrap();
    git(&seed, &["add", "CHANGELOG.md"]);
    git(&seed, &["commit", "-m", "second remote commit"]);
    git(&seed, &["push", bare.to_str().unwrap(), "main"]);

    let cache = std::sync::Arc::new(
        crate::modules::repo_cache::RepoCache::open_at(&temp.path().join("repo-cache.sqlite"))
            .unwrap(),
    );
    let config = crate::app::SchedulerConfig {
        auto_start: false,
        ..Default::default()
    };
    let (window, view) = cx.update(|cx| {
        gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| ReleaseDesk::new_with_config(config, window, cx))
        })
        .unwrap()
    });
    let mut vcx = VisualTestContext::from_window(window, cx);
    let key = RepoKey::new("github", "github.com", "owner", "app");

    view.update(cx, |this, cx| {
        this.repo_cache = Some(cache.clone());
        this.projects = vec![project.clone()];
        this.selected_project_id = Some(project.id);
        this.select_repository(key.clone(), cx);
    });

    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(20));
        vcx.background_executor
            .advance_clock(Duration::from_millis(60));
        vcx.run_until_parked();
        if view.read_with(cx, |this, _| {
            this.jobs
                .project(project.id)
                .is_some_and(|s| s.repo(&key).is_some_and(|e| e.is_cloned()))
        }) {
            break;
        }
    }
    view.read_with(cx, |this, _| {
        let state = this.jobs.project(project.id).unwrap();
        let entry = state.repo(&key).expect("repo entry present");
        assert!(entry.is_cloned());
        assert!(entry.presentation().present && !entry.presentation().recent_commits.is_empty());
        crate::controllers::job_registry::assert_repo_state_invariants(
            &project,
            state,
            Some(&cache),
        );
    });

    // Fetch via check_one_repository -> status & cache must reflect Behind with 1 behind.
    let _ = vcx.update_window(window, |_, _, cx| {
        view.update(cx, |this, cx| {
            this.check_one_repository(key.clone(), cx);
        });
    });
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(20));
        vcx.background_executor
            .advance_clock(Duration::from_millis(100));
        vcx.run_until_parked();
        if view.read_with(cx, |this, _| {
            !this
                .jobs
                .project(project.id)
                .is_some_and(|s| s.is_any_busy())
        }) {
            break;
        }
    }
    view.read_with(cx, |this, _| {
        let state = this.jobs.project(project.id).unwrap();
        let entry = state.repo(&key).unwrap();
        let st = entry.status();
        assert_eq!(st.state.as_ref().unwrap().status, CloneStatus::Behind);
        assert!(st.fetched);
        let rec = entry.record();
        assert_eq!(rec.effective_clone_status(), CloneStatus::Behind);
        assert_eq!(rec.behind_count, Some(1));
        assert!(
            entry.presentation().present && !entry.presentation().recent_commits.is_empty(),
            "check_one_repository must preserve presentation and commits"
        );
        crate::controllers::job_registry::assert_repo_state_invariants(
            &project,
            state,
            Some(&cache),
        );
    });

    // Pull via enqueue_repository_pull -> unified entry & SQLite update to Current!
    let _ = vcx.update_window(window, |_, window, cx| {
        view.update(cx, |this, cx| {
            this.enqueue_repository_pull(key.clone(), window, cx);
        });
    });
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(20));
        vcx.background_executor
            .advance_clock(Duration::from_millis(60));
        vcx.run_until_parked();
        if view.read_with(cx, |this, _| {
            !this
                .jobs
                .project(project.id)
                .is_some_and(|s| s.active_pull_queue || s.is_any_busy())
        }) {
            break;
        }
    }
    view.read_with(cx, |this, _| {
        let state = this.jobs.project(project.id).unwrap();
        let entry = state.repo(&key).expect("entry present");
        let st = entry.status();
        assert!(st.destination.is_git_repo());
        assert_eq!(st.state.as_ref().unwrap().status, CloneStatus::Current);
        assert!(st.fetched);
        let rec = entry.record();
        assert_eq!(rec.effective_clone_status(), CloneStatus::Current);
        assert!(!rec.has_probed_update());
        assert_eq!(rec.behind_count, Some(0));
        assert_eq!(rec.ahead_count, Some(0));
        assert!(rec.destination.is_git_repo());
        let pres = entry.presentation();
        assert!(pres.present);
        assert!(
            pres.recent_commits
                .iter()
                .any(|c| c.message.contains("second remote commit")),
            "pulled commit should appear in detail commits: {:?}",
            pres.recent_commits
        );
        crate::controllers::job_registry::assert_repo_state_invariants(
            &project,
            state,
            Some(&cache),
        );
    });
    let persisted = cache.load_project_repos(project.id);
    let stored = persisted.get(&key).expect("SQLite record persisted");
    assert_eq!(stored.effective_clone_status(), CloneStatus::Current);
    assert!(
        stored
            .recent_commits
            .iter()
            .any(|c| c.message.contains("second remote commit"))
    );
}

#[gpui_kit::test]
async fn d4_model_based_sequence_and_fixed_scenarios(cx: &mut TestAppContext) {
    use super::phase3_clone_and_state_tests::{git, init_remote, make_repo, test_project};
    use crate::controllers::job_registry::assert_repo_state_invariants;
    use crate::modules::scheduler_service::{FakeClock, TriggerKind};

    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("d4-cache.sqlite");
    let cache =
        std::sync::Arc::new(crate::modules::repo_cache::RepoCache::open_at(&db_path).unwrap());

    let seed_a = temp.path().join("seed-a");
    let seed_b = temp.path().join("seed-b");
    let seed_c = temp.path().join("seed-c");
    init_remote(&seed_a);
    init_remote(&seed_b);
    init_remote(&seed_c);

    let bare_a = temp.path().join("bare-a.git");
    let bare_b = temp.path().join("bare-b.git");
    let bare_c = temp.path().join("bare-c.git");
    for (seed, bare) in [(&seed_a, &bare_a), (&seed_b, &bare_b), (&seed_c, &bare_c)] {
        git(
            temp.path(),
            &[
                "clone",
                "--bare",
                seed.to_str().unwrap(),
                bare.to_str().unwrap(),
            ],
        );
    }

    let mut proj1 = test_project(
        &temp.path().join("p1"),
        vec![
            make_repo("alpha", bare_a.to_string_lossy().into_owned()),
            make_repo("beta", bare_b.to_string_lossy().into_owned()),
        ],
    );
    proj1.id = 440_001;
    let mut proj2 = test_project(
        &temp.path().join("p2"),
        vec![make_repo("gamma", bare_c.to_string_lossy().into_owned())],
    );
    proj2.id = 440_002;

    let alpha_path = proj1.directory.join("owner").join("alpha");
    let beta_path = proj1.directory.join("owner").join("beta");
    let gamma_path = proj2.directory.join("owner").join("gamma");
    for (bare, local) in [
        (&bare_a, &alpha_path),
        (&bare_b, &beta_path),
        (&bare_c, &gamma_path),
    ] {
        std::fs::create_dir_all(local.parent().unwrap()).unwrap();
        git(
            temp.path(),
            &[
                "clone",
                "-b",
                "main",
                bare.to_str().unwrap(),
                local.to_str().unwrap(),
            ],
        );
    }

    let fake_clock = std::sync::Arc::new(FakeClock::new(10_000));
    let make_config = || crate::app::SchedulerConfig {
        clock: fake_clock.clone(),
        focus_cooldown: Duration::from_secs(10),
        check_interval: Duration::from_secs(600),
        startup_delay: Duration::from_secs(600),
        auto_start: false,
    };
    let open_window_view = |cx: &mut TestAppContext| {
        let config = make_config();
        let (window, view) = cx.update(|cx| {
            gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| ReleaseDesk::new_with_config(config, window, cx))
            })
            .unwrap()
        });
        let vcx = VisualTestContext::from_window(window, cx);
        (window, view, vcx)
    };
    let pump_until_idle = |vcx: &mut VisualTestContext,
                           cx: &mut TestAppContext,
                           view: &gpui_kit::Entity<ReleaseDesk>,
                           pid: u128| {
        for _ in 0..120 {
            std::thread::sleep(Duration::from_millis(15));
            vcx.background_executor
                .advance_clock(Duration::from_millis(80));
            vcx.run_until_parked();
            if view.read_with(cx, |this, _| {
                !this.jobs.project(pid).is_some_and(|s| s.is_any_busy())
            }) {
                break;
            }
        }
    };
    let verify_ground_truth =
        |view: &gpui_kit::Entity<ReleaseDesk>, cx: &mut TestAppContext, proj: &WorkspaceProject| {
            view.read_with(cx, |this, _| {
                let rt = this.jobs.project(proj.id).expect("project runtime");
                assert_repo_state_invariants(proj, rt, Some(&cache));
                for src in &proj.sources {
                    for repo in &src.repositories {
                        if !repo.selected {
                            continue;
                        }
                        let key = proj.repo_key(src, repo);
                        let path = crate::repository_git::resolve_target_path(
                            &proj.directory,
                            proj.disk_layout,
                            crate::repository_git::repository_owner(src, repo),
                            &repo.name,
                        );
                        let actual_kind =
                            release_desk_git::classify_destination(&proj.directory, &path);
                        if let Some(entry) = rt.repo(&key) {
                            if actual_kind == release_desk_git::DestinationKind::GitRepo {
                                assert!(entry.is_cloned(), "{} must stay cloned", key.name);
                                let head = git(&path, &["rev-parse", "--verify", "HEAD"]);
                                if let Some(ref rec_head) = entry.record().head_sha {
                                    assert_eq!(rec_head, &head, "HEAD mismatch for {}", key.name);
                                }
                                let dirty_now =
                                    !git(&path, &["status", "--porcelain=v1", "-uno"]).is_empty();
                                if dirty_now && entry.record().dirty_tracked == Some(true) {
                                    assert_eq!(
                                        entry.record().effective_clone_status(),
                                        CloneStatus::Dirty
                                    );
                                    assert!(!entry.can_pull());
                                }
                            } else if entry.record().destination
                                == release_desk_git::DestinationKind::EmptyDir
                            {
                                assert!(entry.is_incomplete());
                            }
                        }
                    }
                }
            });
        };

    let key_a = proj1.repo_key(&proj1.sources[0], &proj1.sources[0].repositories[0]);
    let key_b = proj1.repo_key(&proj1.sources[0], &proj1.sources[0].repositories[1]);

    let (mut window, mut view, mut vcx) = open_window_view(cx);
    view.update(cx, |this, cx| {
        this.repo_cache = Some(cache.clone());
        this.projects = vec![proj1.clone(), proj2.clone()];
        this.selected_project_id = Some(proj1.id);
        this.check_repository_updates(true, cx);
    });
    pump_until_idle(&mut vcx, cx, &view, proj1.id);
    view.update(cx, |this, cx| {
        this.select_repository(key_a.clone(), cx);
    });
    pump_until_idle(&mut vcx, cx, &view, proj1.id);
    vcx.run_until_parked();
    verify_ground_truth(&view, cx, &proj1);

    // Fixed Scenario 1: Behind -> Pull via update queue -> close dialog -> select repo:
    // commits present, "Up to date", counts decremented; repeat after restart.
    let mut commit_seq = 1usize;
    let mut push_commit = |seed: &Path, msg: &str| {
        commit_seq += 1;
        std::fs::write(seed.join(format!("f{commit_seq}.txt")), format!("{msg}\n")).unwrap();
        git(seed, &["add", "."]);
        git(seed, &["commit", "-m", msg]);
        let bare = match seed {
            p if p == seed_a => &bare_a,
            p if p == seed_b => &bare_b,
            _ => &bare_c,
        };
        git(seed, &["push", bare.to_str().unwrap(), "main"]);
    };

    push_commit(&seed_a, "d4 fixed queue pull commit");
    let _ = vcx.update_window(window, |_, _, cx| {
        view.update(cx, |this, cx| {
            this.check_one_repository(key_a.clone(), cx);
        });
    });
    pump_until_idle(&mut vcx, cx, &view, proj1.id);
    verify_ground_truth(&view, cx, &proj1);

    let _ = vcx.update_window(window, |_, window, cx| {
        view.update(cx, |this, cx| {
            this.enqueue_available_repository_pulls(window, cx);
            this.git_update_queue_open = true;
        });
    });
    pump_until_idle(&mut vcx, cx, &view, proj1.id);
    view.update(cx, |this, cx| {
        this.git_update_queue_open = false;
        this.select_repository(key_a.clone(), cx);
    });
    pump_until_idle(&mut vcx, cx, &view, proj1.id);
    view.read_with(cx, |this, _| {
        let rt = this.jobs.project(proj1.id).unwrap();
        let entry = rt.repo(&key_a).unwrap();
        assert_eq!(
            entry.record().effective_clone_status(),
            CloneStatus::Current
        );
        assert!(entry.status().fetched);
        assert!(
            entry
                .presentation()
                .recent_commits
                .iter()
                .any(|c| c.message.contains("d4 fixed queue pull commit"))
        );
        let counts = crate::controllers::job_registry::ProjectSummaryCounts::from_repos(
            proj1.selected_repo_keys().iter(),
            rt.repos(),
        );
        assert_eq!(counts.updates_count, 0);
        assert_eq!(counts.pull_count, 0);
    });
    verify_ground_truth(&view, cx, &proj1);

    // Simulated restart: drop old window/view state completely and hydrate a new ReleaseDesk from SQLite.
    let (window_r, view_r, mut vcx_r) = open_window_view(cx);
    view_r.update(cx, |this, cx| {
        this.repo_cache = Some(cache.clone());
        this.projects = vec![proj1.clone(), proj2.clone()];
        this.selected_project_id = Some(proj1.id);
        this.hydrate_project_from_cache(proj1.id);
        this.select_repository(key_a.clone(), cx);
    });
    pump_until_idle(&mut vcx_r, cx, &view_r, proj1.id);
    view_r.read_with(cx, |this, _| {
        let rt = this.jobs.project(proj1.id).unwrap();
        let entry = rt.repo(&key_a).unwrap();
        assert_eq!(
            entry.record().effective_clone_status(),
            CloneStatus::Current
        );
        assert!(
            entry
                .presentation()
                .recent_commits
                .iter()
                .any(|c| c.message.contains("d4 fixed queue pull commit"))
        );
    });
    verify_ground_truth(&view_r, cx, &proj1);
    window = window_r;
    view = view_r;
    vcx = vcx_r;

    // Fixed Scenario 2: Behind -> check-only / auto-fetch / probe paths keep detail & commits intact.
    push_commit(&seed_a, "d4 fixed check commit");
    let _ = vcx.update_window(window, |_, _, cx| {
        view.update(cx, |this, cx| {
            this.check_one_repository(key_a.clone(), cx);
            this.select_repository(key_a.clone(), cx);
        });
    });
    pump_until_idle(&mut vcx, cx, &view, proj1.id);
    view.read_with(cx, |this, _| {
        let entry = this.jobs.project(proj1.id).unwrap().repo(&key_a).unwrap();
        assert_eq!(entry.record().effective_clone_status(), CloneStatus::Behind);
        assert!(!entry.presentation().recent_commits.is_empty());
    });

    push_commit(&seed_b, "d4 fixed probe and autofetch commit");
    fake_clock.advance(Duration::from_secs(30));
    view.update(cx, |this, cx| {
        this.settings.auto_fetch_projects.remove(&proj1.id);
        this.schedule_revalidation(proj1.id, TriggerKind::Focus, cx);
    });
    pump_until_idle(&mut vcx, cx, &view, proj1.id);
    view.update(cx, |this, cx| {
        this.select_repository(key_b.clone(), cx);
    });
    pump_until_idle(&mut vcx, cx, &view, proj1.id);
    verify_ground_truth(&view, cx, &proj1);

    fake_clock.advance(Duration::from_secs(35));
    view.update(cx, |this, cx| {
        this.settings.auto_fetch_projects.insert(proj1.id);
        this.schedule_revalidation(proj1.id, TriggerKind::Interval, cx);
    });
    pump_until_idle(&mut vcx, cx, &view, proj1.id);
    view.update(cx, |this, cx| {
        this.select_repository(key_b.clone(), cx);
    });
    pump_until_idle(&mut vcx, cx, &view, proj1.id);
    view.read_with(cx, |this, _| {
        let entry = this.jobs.project(proj1.id).unwrap().repo(&key_b).unwrap();
        assert!(entry.is_cloned());
        assert!(!entry.presentation().recent_commits.is_empty());
    });
    verify_ground_truth(&view, cx, &proj1);

    // Seeded randomized sequence over remaining operations (push, dirty/clean edit, fetch, focus,
    // single pull, queue pull, remove/retry incomplete dir, toggle repo, switch project, restart).
    let mut rng: u64 = 0x00D4_5EED_2026_1126_u64;
    let mut next_u64 = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };

    let incomplete_path = proj1.directory.join("owner").join("delta");
    for step in 0..18 {
        match next_u64() % 11 {
            0 => {
                push_commit(&seed_a, &format!("seq commit alpha {step}"));
            }
            1 => {
                push_commit(&seed_b, &format!("seq commit beta {step}"));
            }
            2 => {
                std::fs::write(beta_path.join("README.md"), format!("dirty {step}\n")).unwrap();
            }
            3 => {
                git(&beta_path, &["checkout", "--", "README.md"]);
            }
            4 => {
                view.update(cx, |this, cx| {
                    this.check_repository_updates(false, cx);
                });
                pump_until_idle(&mut vcx, cx, &view, proj1.id);
            }
            5 => {
                fake_clock.advance(Duration::from_secs(35));
                let enable_af = next_u64().is_multiple_of(2);
                view.update(cx, |this, cx| {
                    if enable_af {
                        this.settings.auto_fetch_projects.insert(proj1.id);
                    } else {
                        this.settings.auto_fetch_projects.remove(&proj1.id);
                    }
                    this.schedule_revalidation(proj1.id, TriggerKind::Focus, cx);
                });
                pump_until_idle(&mut vcx, cx, &view, proj1.id);
            }
            6 => {
                let _ = vcx.update_window(window, |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.enqueue_repository_pull(key_a.clone(), window, cx);
                    });
                });
                pump_until_idle(&mut vcx, cx, &view, proj1.id);
            }
            7 => {
                let _ = vcx.update_window(window, |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.enqueue_available_repository_pulls(window, cx);
                    });
                });
                pump_until_idle(&mut vcx, cx, &view, proj1.id);
            }
            8 => {
                // Toggle incomplete-clone folder (EmptyDir), inspect, then remove & re-toggle off.
                let _ = std::fs::create_dir_all(&incomplete_path);
                let mut extra_repo = make_repo("delta", bare_a.to_string_lossy().into_owned());
                extra_repo.selected = true;
                proj1.sources[0].repositories.push(extra_repo);
                let valid = proj1.selected_repo_keys();
                view.update(cx, |this, cx| {
                    this.projects[0] = proj1.clone();
                    this.workspace_revision = this.workspace_revision.wrapping_add(1);
                    this.jobs.project_mut(proj1.id).retain_valid_keys(&valid);
                    let _ = cache.retain_project_keys(proj1.id, &valid);
                    this.check_repository_updates(true, cx);
                });
                pump_until_idle(&mut vcx, cx, &view, proj1.id);
                proj1.sources[0].repositories.retain(|r| r.name != "delta");
                let _ = std::fs::remove_dir_all(&incomplete_path);
                let valid = proj1.selected_repo_keys();
                view.update(cx, |this, _| {
                    this.projects[0] = proj1.clone();
                    this.workspace_revision = this.workspace_revision.wrapping_add(1);
                    this.jobs.project_mut(proj1.id).retain_valid_keys(&valid);
                    let _ = cache.retain_project_keys(proj1.id, &valid);
                });
            }
            9 => {
                // Switch project & back cleanly.
                view.update(cx, |this, cx| {
                    this.selected_project_id = Some(proj2.id);
                    this.hydrate_project_from_cache(proj2.id);
                    this.check_repository_updates(true, cx);
                });
                pump_until_idle(&mut vcx, cx, &view, proj2.id);
                verify_ground_truth(&view, cx, &proj2);
                view.update(cx, |this, cx| {
                    this.selected_project_id = Some(proj1.id);
                    this.hydrate_project_from_cache(proj1.id);
                    this.select_repository(key_a.clone(), cx);
                });
                pump_until_idle(&mut vcx, cx, &view, proj1.id);
            }
            _ => {
                // Full memory wipe + SQLite restart.
                let (w2, v2, mut vcx2) = open_window_view(cx);
                v2.update(cx, |this, cx| {
                    this.repo_cache = Some(cache.clone());
                    this.projects = vec![proj1.clone(), proj2.clone()];
                    this.selected_project_id = Some(proj1.id);
                    this.hydrate_project_from_cache(proj1.id);
                    this.select_repository(key_a.clone(), cx);
                });
                pump_until_idle(&mut vcx2, cx, &v2, proj1.id);
                window = w2;
                view = v2;
                vcx = vcx2;
            }
        }
        verify_ground_truth(&view, cx, &proj1);
    }
}
