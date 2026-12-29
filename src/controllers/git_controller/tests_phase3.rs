use crate::app::ReleaseDesk;
use crate::controllers::job_registry::{
    CloneBatchSummary, JobRegistry, ProjectJobKind, ToastSeverity, WorkerDropGuard,
};
use crate::controllers::job_registry::{RepoClonePhase, RepoUpdate, RepoUpdateKind};
use crate::workspace::{ProjectSection, ProviderChoice, WorkspaceProject};
use crate::workspace_sources::{RepoKey, RepositoryListMode, SourceRepository, WorkspaceSource};
use gpui_kit::{AppContext as _, TestAppContext, VisualTestContext};
use release_desk_core::project::DiskLayout;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

pub(super) fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("git installed");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

pub(super) fn init_remote(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-b", "main"]);
    git(dir, &["config", "user.email", "test@example.invalid"]);
    git(dir, &["config", "user.name", "Test"]);
    std::fs::write(dir.join("README.md"), "hi\n").unwrap();
    git(dir, &["add", "README.md"]);
    git(dir, &["commit", "-m", "init"]);
}

pub(super) fn test_project(root: &Path, repos: Vec<SourceRepository>) -> WorkspaceProject {
    let dir = root.join("project");
    std::fs::create_dir_all(&dir).unwrap();
    WorkspaceProject {
        id: 999_001,
        name: "Phase3Project".into(),
        directory: dir,
        provider: ProviderChoice::GitHub,
        account: "owner".into(),
        custom_host: None,
        credential_ref: None,
        disk_layout: DiskLayout::Grouped,
        sources: vec![WorkspaceSource {
            handle: "owner".into(),
            display_name: None,
            avatar_url: None,
            bio: None,
            provider: "github".into(),
            repositories: repos,
        }],
        repository_list_mode: RepositoryListMode::Grouped,
    }
}

pub(super) fn make_repo(name: &str, url: String) -> SourceRepository {
    SourceRepository {
        name: name.into(),
        full_name: format!("owner/{name}"),
        description: None,
        stars: 0,
        forks: 0,
        primary_language: None,
        is_private: false,
        is_fork: false,
        clone_url: url,
        default_branch: "main".into(),
        selected: true,
    }
}

#[gpui_kit::test]
async fn revision_bump_mid_clone_never_sticks_busy_and_allows_later_inspect_and_check(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let remote = temp.path().join("remote-one");
    init_remote(&remote);
    let project = test_project(
        temp.path(),
        vec![make_repo("one", remote.to_string_lossy().into_owned())],
    );

    let (window, view) = cx.update(|cx| {
        gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| ReleaseDesk::new(window, cx))
        })
        .unwrap()
    });
    let mut vcx = VisualTestContext::from_window(window, cx);

    let _ = vcx.update_window(window, |_, window, cx| {
        view.update(cx, |this, cx| {
            this.projects = vec![project.clone()];
            this.selected_project_id = Some(project.id);
            this.project_section = ProjectSection::Sources;
            this.execute_clone_plan(0, window, cx);
            assert!(
                this.jobs
                    .project(project.id)
                    .is_some_and(|s| s.is_clone_busy())
            );
            // Mutate workspace_revision while clone is active.
            this.workspace_revision = this.workspace_revision.wrapping_add(1);
        });
    });

    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(25));
        vcx.background_executor
            .advance_clock(Duration::from_millis(60));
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
        assert!(
            !state.is_clone_busy(),
            "clone job must clear even when workspace_revision changes mid-flight"
        );
        assert!(!state.is_inspect_or_check_busy());
        let key = RepoKey::new("github", "github.com", "owner", "one");
        assert!(
            state.repo(&key).is_some(),
            "post-clone incremental inspect must populate status even after revision bump"
        );
    });

    // Subsequent check_repository_updates must NOT be blocked!
    view.update(cx, |this, cx| {
        this.check_repository_updates(true, cx);
        let state = this.jobs.project(project.id).unwrap();
        assert!(
            state.is_inspect_or_check_busy(),
            "later inspect/check must start normally after revision-bumped clone"
        );
    });

    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(25));
        vcx.background_executor
            .advance_clock(Duration::from_millis(50));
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
        assert!(!this.jobs.project(project.id).unwrap().is_any_busy());
    });
}

#[gpui_kit::test]
async fn execute_clone_plan_surfaces_real_errors_leaves_no_empty_dirs_and_preserves_existing_repos(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let good_remote = temp.path().join("good-remote");
    init_remote(&good_remote);
    let second_remote = temp.path().join("second-remote");
    init_remote(&second_remote);
    let bad_remote = temp.path().join("missing-remote");
    let project = test_project(
        temp.path(),
        vec![
            make_repo("already", good_remote.to_string_lossy().into_owned()),
            make_repo("fresh", second_remote.to_string_lossy().into_owned()),
            make_repo("broken", bad_remote.to_string_lossy().into_owned()),
        ],
    );

    let already_path = project.directory.join("owner").join("already");
    std::fs::create_dir_all(already_path.parent().unwrap()).unwrap();
    git(
        temp.path(),
        &[
            "clone",
            good_remote.to_str().unwrap(),
            already_path.to_str().unwrap(),
        ],
    );

    let (window, view) = cx.update(|cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| ReleaseDesk::new(window, cx))
        })
        .unwrap()
    });
    let mut vcx = VisualTestContext::from_window(window, cx);

    let already_key = RepoKey::new("github", "github.com", "owner", "already");
    let fresh_key = RepoKey::new("github", "github.com", "owner", "fresh");
    let broken_key = RepoKey::new("github", "github.com", "owner", "broken");

    let _ = vcx.update_window(window, |_, window, cx| {
        view.update(cx, |this, cx| {
            this.projects = vec![project.clone()];
            this.selected_project_id = Some(project.id);
            // Seed status for `already` so we verify execute_clone_plan preserves existing entries!
            let inspected =
                crate::repository_git::inspect(&crate::repository_git::RepositoryTarget {
                    key: already_key.clone(),
                    source_index: 0,
                    repo_index: 0,
                    name: "already".into(),
                    url: good_remote.to_string_lossy().into_owned(),
                    branch: "main".into(),
                    path: already_path.clone(),
                    project_root: project.directory.clone(),
                    credential_ref: None,
                    provider: "github".into(),
                    account: "owner".into(),
                    endpoint: None,
                });
            let rec = crate::repository_git::record_from_status(
                project.id,
                &crate::repository_git::RepositoryTarget {
                    key: already_key.clone(),
                    source_index: 0,
                    repo_index: 0,
                    name: "already".into(),
                    url: good_remote.to_string_lossy().into_owned(),
                    branch: "main".into(),
                    path: already_path.clone(),
                    project_root: project.directory.clone(),
                    credential_ref: None,
                    provider: "github".into(),
                    account: "owner".into(),
                    endpoint: None,
                },
                &inspected,
                None,
                &std::collections::HashMap::new(),
                false,
            );
            this.apply_repo_update(
                project.id,
                already_key.clone(),
                RepoUpdate::replace(rec, RepoUpdateKind::Inspect),
            );
            this.project_section = ProjectSection::Sources;
            this.execute_clone_plan(0, window, cx);
            assert_eq!(this.project_section, ProjectSection::Repositories);
        });
    });

    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(25));
        vcx.background_executor
            .advance_clock(Duration::from_millis(60));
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
        assert!(!state.is_any_busy());
        // Existing `already` status preserved!
        assert!(state.repo(&already_key).is_some());
        // Newly cloned `fresh` was incrementally inspected and populated!
        assert!(state.repo(&fresh_key).is_some());
        assert!(
            state
                .repo(&fresh_key)
                .is_some_and(|e| e.presentation().present)
        );
        // `broken` failed cleanly without leaving an empty folder!
        assert!(!project.directory.join("owner").join("broken").exists());
        assert!(matches!(
            state.clone_states.get(&broken_key),
            Some(RepoClonePhase::Failed(_))
        ));
        // Structured toast is Warning (1 succeeded, 1 failed), NOT Success/Info!
        let toast = this.last_toast.as_ref().expect("structured toast present");
        assert_eq!(toast.severity, ToastSeverity::Warning);
        assert!(toast.text.contains("failed"), "toast: {}", toast.text);
    });
}

#[gpui_kit::test]
async fn stable_repo_keys_prevent_index_shift_corruption_and_preserve_unmodified_entries(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let remote_a = temp.path().join("remote-a");
    let remote_b = temp.path().join("remote-b");
    init_remote(&remote_a);
    init_remote(&remote_b);
    let mut project = test_project(
        temp.path(),
        vec![
            make_repo("alpha", remote_a.to_string_lossy().into_owned()),
            make_repo("beta", remote_b.to_string_lossy().into_owned()),
        ],
    );

    let alpha_key = RepoKey::new("github", "github.com", "owner", "alpha");
    let beta_key = RepoKey::new("github", "github.com", "owner", "beta");

    let window = cx.add_window(ReleaseDesk::new);
    let view = window.root(cx).unwrap();
    view.update(cx, |this, _| {
        this.projects = vec![project.clone()];
        this.selected_project_id = Some(project.id);
        let mut rec_a = crate::modules::repo_cache::CachedRepoRecord {
            project_id: project.id,
            key: alpha_key.clone(),
            destination: release_desk_git::DestinationKind::GitRepo,
            status: release_desk_git::CloneStatus::Current,
            latest_release_tag: Some("v1.0.0-alpha".into()),
            ..Default::default()
        };
        rec_a.head_sha = Some("aaa".into());
        let mut rec_b = crate::modules::repo_cache::CachedRepoRecord {
            project_id: project.id,
            key: beta_key.clone(),
            destination: release_desk_git::DestinationKind::GitRepo,
            status: release_desk_git::CloneStatus::Current,
            latest_release_tag: Some("v2.0.0-beta".into()),
            ..Default::default()
        };
        rec_b.head_sha = Some("bbb".into());
        this.apply_repo_updates_batch(
            project.id,
            vec![
                (
                    alpha_key.clone(),
                    RepoUpdate::replace(rec_a, RepoUpdateKind::Inspect),
                ),
                (
                    beta_key.clone(),
                    RepoUpdate::replace(rec_b, RepoUpdateKind::Inspect),
                ),
            ],
        );

        // Remove "alpha" at repo_index 0; "beta" shifts to index 0, yet its key is unchanged!
        project.sources[0].repositories.remove(0);
        let valid_keys = project.selected_repo_keys();
        this.projects[0] = project.clone();
        this.jobs
            .project_mut(project.id)
            .retain_valid_keys(&valid_keys);

        let runtime = this.jobs.project(project.id).unwrap();
        assert!(runtime.repo(&alpha_key).is_none());
        assert_eq!(
            runtime
                .repo(&beta_key)
                .and_then(|e| e.presentation().version_tag.as_deref()),
            Some("v2.0.0-beta"),
            "beta keeps its exact presentation after alpha removal"
        );
    });
}

#[test]
fn worker_drop_guard_and_clone_batch_summary_behave_safely() {
    // Panic/unwind safety: WorkerDropGuard sends abort notification even on panic.
    let (tx, rx) = std::sync::mpsc::channel::<&'static str>();
    let panicked = std::panic::catch_unwind(|| {
        let guard = WorkerDropGuard::new(move || {
            let _ = tx.send("aborted");
        });
        let _keep = guard;
        panic!("simulated worker panic");
    });
    assert!(panicked.is_err());
    assert_eq!(rx.try_recv().ok(), Some("aborted"));

    // JobRegistry busy slot recovery after disconnect/abort.
    let mut registry = JobRegistry::default();
    let (job_id, _) = registry.begin_job(42, ProjectJobKind::Clone).unwrap();
    assert!(registry.begin_job(42, ProjectJobKind::Clone).is_none());
    registry.finish_job(42, job_id, ProjectJobKind::Clone);
    assert!(registry.begin_job(42, ProjectJobKind::Clone).is_some());

    // CloneBatchSummary severities.
    let k1 = RepoKey::new("github", "github.com", "o", "a");
    let k2 = RepoKey::new("github", "github.com", "o", "b");
    let all_fail = CloneBatchSummary {
        total: 1,
        failed: vec![(k1.clone(), "network error".into())],
        ..Default::default()
    };
    assert_eq!(all_fail.to_toast().severity, ToastSeverity::Error);

    let partial = CloneBatchSummary {
        total: 2,
        succeeded: vec![k1.clone()],
        failed: vec![(k2.clone(), "auth failed".into())],
        ..Default::default()
    };
    assert_eq!(partial.to_toast().severity, ToastSeverity::Warning);

    let all_ok = CloneBatchSummary {
        total: 2,
        succeeded: vec![k1, k2],
        ..Default::default()
    };
    assert_eq!(all_ok.to_toast().severity, ToastSeverity::Success);
}

#[gpui_kit::test]
async fn ui_repro_clone_close_dialog_switch_tabs_toggle_repo_and_recheck(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let remote1 = temp.path().join("r1");
    let remote2 = temp.path().join("r2");
    let remote3 = temp.path().join("r3");
    init_remote(&remote1);
    init_remote(&remote2);
    init_remote(&remote3);
    let mut r3_unselected = make_repo("three", remote3.to_string_lossy().into_owned());
    r3_unselected.selected = false;

    let project = test_project(
        temp.path(),
        vec![
            make_repo("one", remote1.to_string_lossy().into_owned()),
            make_repo("two", remote2.to_string_lossy().into_owned()),
            r3_unselected,
        ],
    );

    let (window, view) = cx.update(|cx| {
        gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| ReleaseDesk::new(window, cx))
        })
        .unwrap()
    });
    let mut vcx = VisualTestContext::from_window(window, cx);

    // 1. Open SourceDialog::Review, trigger execute_clone_plan -> modal closes & switches to Repositories.
    let _ = vcx.update_window(window, |_, window, cx| {
        view.update(cx, |this, cx| {
            this.projects = vec![project.clone()];
            this.selected_project_id = Some(project.id);
            this.project_section = ProjectSection::Sources;
            this.source_dialog = crate::views::project_sources::SourceDialog::Review(0);
            this.execute_clone_plan(0, window, cx);
            assert_eq!(
                this.source_dialog,
                crate::views::project_sources::SourceDialog::Closed
            );
            assert_eq!(this.project_section, ProjectSection::Repositories);
            assert!(
                this.jobs
                    .project(project.id)
                    .is_some_and(|s| s.is_clone_busy())
            );
        });
    });

    // 2. Switch tabs (Overview -> Repositories) and toggle another repo (bumps revision) mid-clone.
    let _ = vcx.update_window(window, |_, _, cx| {
        view.update(cx, |this, cx| {
            this.navigate_to(
                crate::app::NavLocation::Project(project.id, ProjectSection::Overview),
                cx,
            );
            // Toggle repo "three" in-memory (equivalent to user clicking checkbox without writing real settings).
            this.projects[0].sources[0].repositories[2].selected = true;
            this.workspace_revision = this.workspace_revision.wrapping_add(1);
            let valid = this.projects[0].selected_repo_keys();
            this.jobs.project_mut(project.id).retain_valid_keys(&valid);

            this.navigate_to(
                crate::app::NavLocation::Project(project.id, ProjectSection::Repositories),
                cx,
            );
        });
    });

    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(25));
        vcx.background_executor
            .advance_clock(Duration::from_millis(50));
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

    let k1 = RepoKey::new("github", "github.com", "owner", "one");
    let k2 = RepoKey::new("github", "github.com", "owner", "two");
    view.read_with(cx, |this, _| {
        let state = this.jobs.project(project.id).unwrap();
        assert!(!state.is_any_busy());
        for key in [&k1, &k2] {
            let entry = state.repo(key).expect("cloned repo inspected");
            let st = entry.status();
            assert_eq!(st.destination, release_desk_git::DestinationKind::GitRepo);
            assert_ne!(
                st.state.as_ref().unwrap().status,
                release_desk_git::CloneStatus::NotCloned,
                "cloned repo must never show NotCloned"
            );
            assert!(entry.presentation().present);
        }
    });

    // 3. Re-run both local Inspect and remote Check and verify both still run cleanly.
    for local_only in [true, false] {
        view.update(cx, |this, cx| {
            this.check_repository_updates(local_only, cx);
            assert!(
                this.jobs
                    .project(project.id)
                    .is_some_and(|s| s.is_inspect_or_check_busy())
            );
        });
        for _ in 0..80 {
            std::thread::sleep(Duration::from_millis(25));
            vcx.background_executor
                .advance_clock(Duration::from_millis(50));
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
            assert!(!state.is_any_busy());
            if !local_only {
                assert!(state.repo(&k1).is_some_and(|e| e.status().fetched));
                assert!(state.repo(&k2).is_some_and(|e| e.status().fetched));
            }
        });
    }
}

#[gpui_kit::test]
async fn duplicate_source_toggle_is_rejected_with_clear_message(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let mut project = test_project(
        temp.path(),
        vec![make_repo("dup", "https://github.com/Owner/Dup.git".into())],
    );
    let mut second_repo = make_repo("dup", "https://github.com/owner/dup.git".into());
    second_repo.selected = false;
    project.sources.push(WorkspaceSource {
        handle: "owner".into(),
        display_name: None,
        avatar_url: None,
        bio: None,
        provider: "github".into(),
        repositories: vec![second_repo],
    });

    let (_window, view) = cx.update(|cx| {
        gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| ReleaseDesk::new(window, cx))
        })
        .unwrap()
    });
    view.update(cx, |this, cx| {
        this.projects = vec![project.clone()];
        this.selected_project_id = Some(project.id);
        this.toggle_source_repo(1, 0, cx);
        assert!(
            !this.projects[0].sources[1].repositories[0].selected,
            "duplicate selection across sources must be rejected"
        );
        let toast = this.last_toast.as_ref().expect("warning toast expected");
        assert_eq!(toast.severity, ToastSeverity::Warning);
        assert!(toast.text.contains("already selected"));
    });
}
