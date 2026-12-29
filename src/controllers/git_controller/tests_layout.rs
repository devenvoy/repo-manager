use crate::app::ReleaseDesk;
use crate::controllers::git_controller::phase4_cache_and_scheduler_tests::synthetic_project;
use crate::controllers::job_registry::{RepoUpdate, RepoUpdateKind};
use crate::git_update_queue::{GitUpdateJob, GitUpdateStatus};
use crate::modules::repo_cache::{CachedRepoRecord, StoredCommit};
use crate::release_queue::{DownloadJob, DownloadStatus};
use crate::workspace::ProjectSection;
use crate::workspace_releases::{ReleasePresentation, ReleaseViewState, RepositoryReleases};
use crate::workspace_sources::RepoKey;
use gpui_kit::{
    AppContext as _, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext, point, px,
    size,
};
use release_desk_store::workspace_releases::{LocalAssetState, WorkspaceAsset, WorkspaceRelease};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[gpui_kit::test]
async fn step_f_queue_dialogs_bounds_and_scroll_isolation_across_counts_and_small_window(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let project = synthetic_project(temp.path(), 15);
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
    vcx.simulate_resize(size(px(700.), px(500.)));

    let long_err = "Failed because upstream remote rejected fast-forward while local index was locked across extended mirror verification path /very/long/repository/nested/path/exceeding/dialog/width";

    // 1. Update queue dialog at 700x500 with 0, 1, 3, and 30 rows + long error text.
    for count in [0usize, 1, 3, 30] {
        view.update(cx, |this, cx| {
            this.projects = vec![project.clone()];
            this.selected_project_id = Some(project.id);
            this.project_section = ProjectSection::Repositories;
            this.git_update_project_id = Some(project.id);
            this.git_update_queue_open = true;
            this.git_update_queue_scroll
                .set_offset(point(px(0.), px(0.)));
            this.git_update_queue = (0..count)
                .map(|i| GitUpdateJob {
                    key: format!("upd-{i}"),
                    repository: format!("repo-{i:02}"),
                    status: if i == 0 {
                        GitUpdateStatus::Failed(long_err.into())
                    } else {
                        GitUpdateStatus::Running("Pulling objects".into())
                    },
                    cancel: Arc::new(AtomicBool::new(false)),
                })
                .collect();
            cx.notify();
        });
        vcx.run_until_parked();

        let dlg = vcx
            .debug_bounds("git-update-queue-dialog")
            .expect("update queue dialog bounds");
        let vp = vcx
            .debug_bounds("git-update-queue-rows-viewport")
            .expect("update queue rows viewport bounds");
        assert!(
            vp.size.height > px(0.),
            "update queue rows viewport collapsed at count={count}: {vp:?}"
        );
        assert!(
            dlg.origin.x >= px(0.)
                && dlg.origin.y >= px(0.)
                && dlg.right() <= px(700.5)
                && dlg.bottom() <= px(500.5),
            "update queue dialog overflows 700x500 window at count={count}: {dlg:?}"
        );

        if count == 30 {
            view.read_with(cx, |this, _| {
                assert!(
                    this.git_update_queue_scroll.max_offset().y > px(0.),
                    "30-row update queue must be scrollable"
                );
            });
            let center = point(
                vp.origin.x + vp.size.width / 2.0,
                vp.origin.y + vp.size.height / 2.0,
            );
            vcx.simulate_event(ScrollWheelEvent {
                position: center,
                delta: ScrollDelta::Pixels(point(px(0.), px(-120.))),
                ..Default::default()
            });
            vcx.run_until_parked();
            view.read_with(cx, |this, _| {
                assert!(
                    this.git_update_queue_scroll.offset().y < px(0.),
                    "wheel over update queue list must scroll it"
                );
            });
        }
    }

    // 2. Release download queue dialog + background wheel isolation in 700x500 window.
    let release_repos: Vec<_> = (0..18)
        .map(|i| RepositoryReleases {
            provider: "github".into(),
            owner: "owner".into(),
            repository: format!("app-{i:02}"),
            result: Ok(vec![WorkspaceRelease {
                tag_name: "v1.0.0".into(),
                description: Some("Release notes line".into()),
                is_draft: false,
                is_prerelease: Some(false),
                published_at: Some("2026-11-20T00:00:00Z".into()),
                assets: vec![WorkspaceAsset {
                    name: format!("app-{i:02}.dmg"),
                    download_url: format!("https://example.invalid/app-{i:02}.dmg"),
                    size: Some(10_000_000),
                }],
            }]),
        })
        .collect();
    let release_pres = vec![
        ReleasePresentation {
            icon_path: None,
            latest_tag: Some("v1.0.0".into()),
            published_at: Some("2026-11-20T00:00:00Z".into()),
            asset: Some(WorkspaceAsset {
                name: "app.dmg".into(),
                download_url: "https://example.invalid/app.dmg".into(),
                size: Some(10_000_000),
            }),
            downloaded: None,
            local_state: LocalAssetState::Missing,
            update_available: false,
            is_prerelease: false,
            archived_file: None,
        };
        release_repos.len()
    ];

    let expected_ext = view.read_with(cx, |this, _| this.settings.installer_extension.clone());
    for count in [0usize, 1, 3, 30] {
        view.update(cx, |this, cx| {
            this.git_update_queue_open = false;
            this.project_section = ProjectSection::Releases;
            this.release_state = ReleaseViewState::Loaded {
                repositories: release_repos.clone(),
                presentations: release_pres.clone(),
                extension: expected_ext.clone(),
            };
            this.release_queue_open = true;
            this.release_scroll_handle.set_offset(point(px(0.), px(0.)));
            this.release_queue_scroll.set_offset(point(px(0.), px(0.)));
            this.release_queue = (0..count)
                .map(|i| DownloadJob {
                    key: format!("dl-{i}"),
                    project_id: project.id,
                    repository: format!("app-{i:02}"),
                    asset: format!("app-{i:02}.dmg"),
                    status: if i == 0 {
                        DownloadStatus::Failed(long_err.into())
                    } else {
                        DownloadStatus::Downloading
                    },
                    received: 2_000_000,
                    total: Some(10_000_000),
                    cancel: Arc::new(AtomicBool::new(false)),
                })
                .collect();
            cx.notify();
        });
        vcx.run_until_parked();

        let dlg = vcx
            .debug_bounds("release-queue-dialog")
            .expect("release queue dialog bounds");
        let vp = vcx
            .debug_bounds("release-queue-rows-viewport")
            .expect("release queue rows viewport bounds");
        assert!(
            vp.size.height > px(0.),
            "release queue rows viewport collapsed at count={count}: {vp:?}"
        );
        assert!(
            dlg.origin.x >= px(0.)
                && dlg.origin.y >= px(0.)
                && dlg.right() <= px(700.5)
                && dlg.bottom() <= px(500.5),
            "release queue dialog overflows 700x500 window at count={count}: {dlg:?}"
        );

        if count == 30 {
            // Wheel over backdrop outside dialog must NOT scroll underlying release list.
            let backdrop_pt = point(px(12.), px(12.));
            assert!(
                !dlg.contains(&backdrop_pt),
                "test point {backdrop_pt:?} should be outside dialog {dlg:?}"
            );
            vcx.simulate_event(ScrollWheelEvent {
                position: backdrop_pt,
                delta: ScrollDelta::Pixels(point(px(0.), px(-150.))),
                ..Default::default()
            });
            vcx.run_until_parked();
            view.read_with(cx, |this, _| {
                assert_eq!(
                    this.release_scroll_handle.offset().y,
                    px(0.),
                    "wheel over backdrop leaked to underlying release list!"
                );
            });

            // Wheel inside queue rows MUST scroll queue list and leave background at 0.
            let list_pt = point(
                vp.origin.x + vp.size.width / 2.0,
                vp.origin.y + vp.size.height / 2.0,
            );
            vcx.simulate_event(ScrollWheelEvent {
                position: list_pt,
                delta: ScrollDelta::Pixels(point(px(0.), px(-150.))),
                ..Default::default()
            });
            vcx.run_until_parked();
            view.read_with(cx, |this, _| {
                assert!(
                    this.release_queue_scroll.offset().y < px(0.),
                    "wheel inside release queue dialog list must scroll the dialog list"
                );
                assert_eq!(
                    this.release_scroll_handle.offset().y,
                    px(0.),
                    "background release list must remain stationary while scrolling dialog list"
                );
            });
        }
    }
}

#[gpui_kit::test]
async fn step_f_repositories_rail_detail_non_overlapping_and_scroll_resets(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let project = synthetic_project(temp.path(), 20);
    let mut keys: Vec<RepoKey> = project.selected_repo_keys().into_iter().collect();
    keys.sort_by(|a, b| a.name.cmp(&b.name));
    let commits: Vec<StoredCommit> = (0..22)
        .map(|c| StoredCommit {
            hash: format!("{c:040x}"),
            short_hash: format!("{c:07x}"),
            author_name: "Dev".into(),
            date: "2026-11-26".into(),
            message: format!("Commit row #{c} for scroll height testing"),
        })
        .collect();
    let updates: Vec<_> = keys
        .iter()
        .map(|k| {
            (
                k.clone(),
                RepoUpdate::replace(
                    CachedRepoRecord {
                        project_id: project.id,
                        key: k.clone(),
                        destination: release_desk_git::DestinationKind::GitRepo,
                        status: release_desk_git::CloneStatus::Current,
                        branch: Some("main".into()),
                        head_sha: Some("1111111".into()),
                        remote_sha: Some("1111111".into()),
                        ahead_count: Some(0),
                        behind_count: Some(0),
                        fetched: true,
                        recent_commits: commits.clone(),
                        ..Default::default()
                    },
                    RepoUpdateKind::Inspect,
                ),
            )
        })
        .collect();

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

    view.update(cx, |this, cx| {
        this.projects = vec![project.clone()];
        this.selected_project_id = Some(project.id);
        this.project_section = ProjectSection::Repositories;
        this.apply_repo_updates_batch(project.id, updates);
        this.jobs.project_mut(project.id).selected_repository = Some(keys[0].clone());
        cx.notify();
    });

    for (w, h) in [
        (700.0f32, 500.0f32),
        (960.0f32, 720.0f32),
        (1280.0f32, 800.0f32),
    ] {
        vcx.simulate_resize(size(px(w), px(h)));
        vcx.run_until_parked();
        let rail = vcx.debug_bounds("repo-rail").expect("repo-rail bounds");
        let detail = vcx
            .debug_bounds("repo-detail-panel")
            .expect("repo-detail-panel bounds");
        assert!(rail.size.height > px(0.) && detail.size.height > px(0.));
        assert!(
            rail.right() <= detail.left() + px(0.5),
            "rail {rail:?} overlaps/overflows detail {detail:?} at {w}x{h}"
        );
        assert!(
            detail.right() <= px(w + 0.5) && detail.bottom() <= px(h + 0.5),
            "detail {detail:?} overflows window {w}x{h}"
        );
        // Active row card inside the rail must span the full rail width whenever rows fit.
        if h >= 700.0 {
            let active_row = vcx
                .debug_bounds("repo-row-active")
                .expect("active repo row bounds");
            assert!(
                active_row.size.width >= rail.size.width - px(2.0),
                "active row shrank to {:?} inside rail {:?}",
                active_row.size.width,
                rail.size.width
            );
        }
    }

    // Scroll the repository rail, select a scrolled row with a short description, and verify full width.
    let rail_after = vcx.debug_bounds("repo-rail").expect("repo-rail bounds");
    vcx.simulate_event(ScrollWheelEvent {
        position: point(
            rail_after.origin.x + rail_after.size.width / 2.0,
            rail_after.origin.y + rail_after.size.height / 2.0,
        ),
        delta: ScrollDelta::Pixels(point(px(0.), px(-900.))),
        ..Default::default()
    });
    vcx.run_until_parked();
    view.update(cx, |this, cx| {
        this.select_repository(keys[12].clone(), cx);
        this.repo_list_scroll
            .scroll_to_item(12, gpui_kit::ScrollStrategy::Center);
        cx.notify();
    });
    vcx.run_until_parked();
    let scrolled_active = vcx
        .debug_bounds("repo-row-active")
        .expect("scrolled active repo row bounds");
    assert!(
        scrolled_active.size.width >= rail_after.size.width - px(2.0),
        "scrolled active row shrank to {:?} inside rail {:?}",
        scrolled_active.size.width,
        rail_after.size.width
    );
    view.update(cx, |this, cx| {
        this.select_repository(keys[0].clone(), cx);
        this.repo_list_scroll
            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        cx.notify();
    });
    vcx.run_until_parked();

    // Scroll detail pane down on repo 0, then switch to repo 1 -> offset resets to 0.
    let detail = vcx
        .debug_bounds("repo-detail-panel")
        .expect("repo-detail-panel bounds");
    let detail_pt = point(
        detail.origin.x + detail.size.width / 2.0,
        detail.origin.y + detail.size.height / 2.0,
    );
    vcx.simulate_event(ScrollWheelEvent {
        position: detail_pt,
        delta: ScrollDelta::Pixels(point(px(0.), px(-240.))),
        ..Default::default()
    });
    vcx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(
            this.repo_detail_scroll.offset().y < px(0.),
            "repo detail pane must scroll down on wheel"
        );
    });

    view.update(cx, |this, cx| {
        this.select_repository(keys[1].clone(), cx);
    });
    vcx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert_eq!(
            this.repo_detail_scroll.offset().y,
            px(0.),
            "selecting a different repository must reset detail scroll offset to top"
        );
    });
}

#[gpui_kit::test]
async fn manual_check_streams_live_progress_and_emits_structured_toast(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let proj_dir = temp.path().join("project");
    use crate::controllers::job_registry::ToastSeverity;
    use crate::workspace::{ProviderChoice, WorkspaceProject};
    use crate::workspace_sources::{RepositoryListMode, SourceRepository, WorkspaceSource};
    use release_desk_core::project::DiskLayout;
    use std::time::Duration;

    std::fs::create_dir_all(&proj_dir).unwrap();

    let git_in = |dir: &std::path::Path, args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };

    let mut repos = Vec::new();
    for i in 0..12usize {
        let name = format!("stream-{i:02}");
        let remote = temp.path().join(format!("remote-{i:02}.git"));
        let seed = temp.path().join(format!("seed-{i:02}"));
        let clone_dir = crate::repository_git::resolve_target_path(
            &proj_dir,
            DiskLayout::Grouped,
            "owner",
            &name,
        );
        std::fs::create_dir_all(&remote).unwrap();
        std::fs::create_dir_all(&seed).unwrap();
        git_in(&remote, &["init", "--bare"]);
        git_in(&seed, &["init", "-b", "main"]);
        git_in(&seed, &["config", "user.name", "Test"]);
        git_in(&seed, &["config", "user.email", "test@example.invalid"]);
        std::fs::write(seed.join("README.md"), format!("repo {i}\n")).unwrap();
        git_in(&seed, &["add", "README.md"]);
        git_in(&seed, &["commit", "-m", "initial"]);
        let remote_str = remote.to_string_lossy().into_owned();
        git_in(&seed, &["remote", "add", "origin", &remote_str]);
        git_in(&seed, &["push", "-u", "origin", "main"]);
        git_in(&remote, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        release_desk_git::GitClient::new()
            .sync(&remote_str, &clone_dir, "main")
            .unwrap();
        repos.push(SourceRepository {
            name: name.clone(),
            full_name: format!("owner/{name}"),
            description: None,
            stars: 0,
            forks: 0,
            primary_language: None,
            is_private: false,
            is_fork: false,
            clone_url: remote_str,
            default_branch: "main".into(),
            selected: true,
        });
    }

    let project = WorkspaceProject {
        id: 4242,
        name: "StreamCheck".into(),
        provider: ProviderChoice::GitHub,
        directory: proj_dir,
        disk_layout: DiskLayout::Grouped,
        account: "owner".into(),
        custom_host: None,
        credential_ref: None,
        repository_list_mode: RepositoryListMode::Grouped,
        sources: vec![WorkspaceSource {
            provider: "github".into(),
            handle: "owner".into(),
            display_name: None,
            avatar_url: None,
            bio: None,
            repositories: repos,
        }],
    };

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
    let vcx = VisualTestContext::from_window(window, cx);

    view.update(cx, |this, cx| {
        this.projects = vec![project.clone()];
        this.selected_project_id = Some(project.id);
        this.project_section = ProjectSection::Repositories;
        this.check_repository_updates(false, cx);
    });

    let mut saw_partial_progress = false;
    let mut prev_done = 0usize;
    for _ in 0..160 {
        std::thread::sleep(Duration::from_millis(5));
        vcx.background_executor
            .advance_clock(Duration::from_millis(100));
        vcx.run_until_parked();
        let (busy, done, total) = view.read_with(cx, |this, _| {
            let st = this.jobs.project(project.id).unwrap();
            (st.is_any_busy(), st.check_completed, st.check_total)
        });
        if busy {
            assert!(
                done >= prev_done,
                "check_completed regressed from {prev_done} to {done}"
            );
            prev_done = done;
        }
        if busy && done > 0 && done < total {
            saw_partial_progress = true;
        }
        if !busy {
            break;
        }
    }

    assert!(
        saw_partial_progress,
        "manual check should stream intermediate progress (0 < check_completed < check_total) before finishing"
    );
    view.read_with(cx, |this, _| {
        let st = this.jobs.project(project.id).unwrap();
        assert!(!st.is_any_busy());
        let toast = this.last_toast.as_ref().expect("check completion toast");
        assert_eq!(toast.severity, ToastSeverity::Success);
    });
}
