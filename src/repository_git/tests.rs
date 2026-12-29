use crate::repository_git::cache::run_dirty_check_with_stale_policy;
use crate::repository_git::paths::{safe_component, safe_namespace};

use crate::repository_git::{
    DestinationKind, RepoKey, RepositoryStatus, can_pull, delete_repository_checkout,
    resolve_target_path,
};
use release_desk_git::{CloneState, CloneStatus};

#[test]
fn batch_pull_requires_fresh_behind_status() {
    for (state, fetched, expected) in [
        (CloneStatus::Behind, true, true),
        (CloneStatus::Behind, false, false),
        (CloneStatus::Current, true, false),
        (CloneStatus::Dirty, true, false),
    ] {
        let status = RepositoryStatus {
            key: RepoKey::new("github", "github.com", "owner", "repo"),
            destination: DestinationKind::GitRepo,
            state: Ok(CloneState {
                status: state,
                branch: None,
                local_revision: None,
                remote_revision: None,
                message: None,
            }),
            fetched,
        };
        assert_eq!(can_pull(&status), expected);
    }
}

#[test]
fn rejects_path_traversal() {
    for invalid in ["", ".", "..", "../outside", "/tmp", "a/b"] {
        assert!(!safe_component(invalid));
    }
    assert!(safe_component("repo-name"));
    assert!(safe_namespace("group/subgroup"));
    assert!(!safe_namespace("group/../outside"));
    assert!(!safe_namespace("group/evil\\name"));
}

#[test]
fn existing_repository_at_project_root_is_detected_as_the_checkout() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let root = temp.path().join("lightcraft");
    std::fs::create_dir_all(root.join(".git")).expect("repository metadata directory");

    let resolved = resolve_target_path(
        &root,
        release_desk_core::project::DiskLayout::Grouped,
        "storytold",
        "lightcraft",
    );

    assert_eq!(resolved, root);
}

#[test]
fn checkout_deletion_is_limited_to_a_child_directory() {
    let temp = tempfile::tempdir().expect("temporary directory");
    let root = temp.path().join("project");
    let checkout = root.join("repo");
    std::fs::create_dir_all(&checkout).expect("checkout directory");
    std::fs::write(checkout.join("README.md"), "repository").expect("checkout file");
    std::fs::write(root.join("project.txt"), "keep").expect("project file");

    delete_repository_checkout(&root, &checkout).expect("delete checkout");

    assert!(!checkout.exists());
    assert!(root.join("project.txt").exists());
    assert!(delete_repository_checkout(&root, &root).is_err());
}

#[test]
fn incomplete_removal_rules_protect_user_files_wrong_root_and_symlinks() {
    use super::{destination_allows_auto_remove, move_dir_to_trash_in, remove_incomplete_checkout};

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    let trash = temp.path().join("trash");
    std::fs::create_dir_all(&root).unwrap();

    // 1. EmptyDir -> auto-remove allowed & succeeds.
    let empty = root.join("empty");
    std::fs::create_dir(&empty).unwrap();
    assert!(destination_allows_auto_remove(&root, &empty));
    remove_incomplete_checkout(&root, &empty).unwrap();
    assert!(!empty.exists());

    // 2. `.git`-only dir (zero worktree files) -> auto-remove allowed & succeeds.
    let git_only = root.join("git-only");
    std::fs::create_dir_all(git_only.join(".git")).unwrap();
    std::fs::write(git_only.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
    assert!(destination_allows_auto_remove(&root, &git_only));
    remove_incomplete_checkout(&root, &git_only).unwrap();
    assert!(!git_only.exists());

    // 3. `.git` + worktree user file -> NEVER auto-removed!
    let git_with_worktree = root.join("git-worktree");
    std::fs::create_dir_all(git_with_worktree.join(".git")).unwrap();
    std::fs::write(git_with_worktree.join("notes.txt"), "keep me").unwrap();
    assert!(!destination_allows_auto_remove(&root, &git_with_worktree));
    assert!(remove_incomplete_checkout(&root, &git_with_worktree).is_err());
    assert!(git_with_worktree.join("notes.txt").exists());

    // 4. NonGitDir with user content -> refused by auto-remove, moved cleanly to Trash on confirm.
    let non_git = root.join("non-git-notes");
    std::fs::create_dir_all(&non_git).unwrap();
    std::fs::write(non_git.join("draft.md"), "important user data").unwrap();
    assert!(!destination_allows_auto_remove(&root, &non_git));
    assert!(remove_incomplete_checkout(&root, &non_git).is_err());
    let (preview, count) = release_desk_git::list_directory_preview(&non_git, 5);
    assert_eq!(count, 1);
    assert_eq!(preview, vec!["draft.md".to_string()]);
    move_dir_to_trash_in(&root, &non_git, Some(&trash)).unwrap();
    assert!(!non_git.exists());
    assert_eq!(
        std::fs::read_to_string(trash.join("non-git-notes").join("draft.md")).unwrap(),
        "important user data"
    );

    // 5. Partial-marked folder -> auto-remove allowed & succeeds.
    let partial = root.join("marked-leftover");
    std::fs::create_dir_all(&partial).unwrap();
    std::fs::write(partial.join("partial-data"), "tmp").unwrap();
    std::fs::write(
        partial.join(".release-desk-partial"),
        release_desk_git::format_partial_marker(999_999, 0),
    )
    .unwrap();
    assert!(destination_allows_auto_remove(&root, &partial));
    remove_incomplete_checkout(&root, &partial).unwrap();
    assert!(!partial.exists());

    // 6. WrongRoot and Symlink -> refused for both auto-remove and Trash!
    let parent_repo = root.join("parent-repo");
    std::fs::create_dir_all(&parent_repo).unwrap();
    assert!(
        std::process::Command::new("git")
            .current_dir(&parent_repo)
            .args(["init", "-b", "main"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let nested = parent_repo.join("sub");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("a.txt"), "x").unwrap();
    assert!(!destination_allows_auto_remove(&root, &nested));
    assert!(remove_incomplete_checkout(&root, &nested).is_err());
    assert!(move_dir_to_trash_in(&root, &nested, Some(&trash)).is_err());

    #[cfg(unix)]
    {
        let link = root.join("symlink-repo");
        std::os::unix::fs::symlink(temp.path(), &link).unwrap();
        assert!(!destination_allows_auto_remove(&root, &link));
        assert!(remove_incomplete_checkout(&root, &link).is_err());
        assert!(move_dir_to_trash_in(&root, &link, Some(&trash)).is_err());
        assert!(std::fs::symlink_metadata(&link).is_ok());
    }
}

#[test]
fn duplicate_repo_across_two_sources_is_rejected_with_clear_error() {
    use crate::workspace::{ProviderChoice, WorkspaceProject};
    use crate::workspace_sources::{RepositoryListMode, SourceRepository, WorkspaceSource};
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    let repo = |name: &str, url: &str| SourceRepository {
        name: name.into(),
        full_name: format!("Owner/{name}"),
        description: None,
        stars: 0,
        forks: 0,
        primary_language: None,
        is_private: false,
        is_fork: false,
        clone_url: url.into(),
        default_branch: "main".into(),
        selected: true,
    };
    let project = WorkspaceProject {
        id: 77,
        name: "Dedupe".into(),
        directory: dir,
        provider: ProviderChoice::GitHub,
        account: "Owner".into(),
        custom_host: None,
        credential_ref: None,
        disk_layout: release_desk_core::project::DiskLayout::Grouped,
        sources: vec![
            WorkspaceSource {
                handle: "Owner".into(),
                display_name: None,
                avatar_url: None,
                bio: None,
                provider: "github".into(),
                repositories: vec![repo("Tool", "https://github.com/Owner/Tool.git")],
            },
            WorkspaceSource {
                handle: "owner".into(),
                display_name: None,
                avatar_url: None,
                bio: None,
                provider: "github".into(),
                repositories: vec![repo("tool", "https://github.com/owner/tool.git")],
            },
        ],
        repository_list_mode: RepositoryListMode::Grouped,
    };
    let err = super::targets(&project).unwrap_err();
    assert!(
        err.contains("owner/tool") && err.contains("github.com"),
        "unexpected duplicate error: {err}"
    );
}

#[cfg(unix)]
#[test]
fn c4_stale_index_policy_respects_lock_opt_in_and_6h_cooldown() {
    use release_desk_git::GitClient;
    use std::path::Path;
    use std::time::Duration;

    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let run_git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(&repo)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
    };
    run_git(&["init", "-b", "main"]);
    run_git(&["config", "user.name", "Test"]);
    run_git(&["config", "user.email", "test@example.invalid"]);
    std::fs::write(repo.join("a.txt"), "hello\n").unwrap();
    run_git(&["add", "a.txt"]);
    run_git(&["commit", "-m", "init"]);

    // 1. User config before/after refresh must stay untouched; index.lock blocks refresh.
    let lock_path = repo.join(".git/index.lock");
    std::fs::write(&lock_path, "held").unwrap();
    let client = GitClient::new();
    assert!(!client.refresh_index_if_unlocked(&repo).unwrap());
    assert!(lock_path.exists());
    std::fs::remove_file(&lock_path).unwrap();
    assert!(client.refresh_index_if_unlocked(&repo).unwrap());

    // 2. Slow-status streak -> stale_index_suspected; opt-in=false never auto-refreshes;
    //    opt-in=true refreshes at most once per 6h (21_600s).
    let slow_client = GitClient::new().with_timeout(Duration::from_nanos(1));
    let mut rec = crate::modules::repo_cache::CachedRepoRecord {
        status: release_desk_git::CloneStatus::Current,
        ..Default::default()
    };
    assert!(run_dirty_check_with_stale_policy(
        &slow_client,
        &repo,
        &mut rec,
        1_000,
        false
    ));
    assert!(rec.stale_index_suspected);
    assert_eq!(rec.last_index_refresh_at, None);

    // With auto_refresh=true and a working client (or refresh trigger), refreshes once & sets cooldown.
    // Force a slow status timeout while keeping refresh itself functional? Use timeout=None client?
    // Simulate pre-existing stale_index_suspected=true with a tiny status timeout -> still uses
    // low-io default timeout on refresh_index_if_unlocked? refresh_index_if_unlocked inherits self.timeout!
    // So verify with timeout=5s + status_slow_streak: first call clears only if refresh runs cleanly.
    rec.status_slow_streak = 2;
    rec.stale_index_suspected = true;
    // Manually check cooldown gating around last_index_refresh_at:
    rec.last_index_refresh_at = Some(1_000);
    let working_client = GitClient::new();
    // Calling with auto_refresh=true inside 6h cooldown must NOT bump last_index_refresh_at:
    run_dirty_check_with_stale_policy(&working_client, &repo, &mut rec, 5_000, true);
    assert_eq!(rec.last_index_refresh_at, Some(1_000));

    // Simulate timeout again past 6h cooldown (now = 1_000 + 22_000): refresh runs via low-IO helper.
    // Use slow status script for `status` only? Directly test helper boundary with fake slow status script:
    let fake_git = temp.path().join("fake-git");
    let real_git = [
        "/opt/homebrew/bin/git",
        "/usr/local/bin/git",
        "/usr/bin/git",
    ]
    .into_iter()
    .find(|p| Path::new(p).exists())
    .unwrap_or("git");
    std::fs::write(
            &fake_git,
            format!(
                "#!/bin/sh\nif [ \"$WARM\" = \"1\" ]; then exit 0; fi\nfor a in \"$@\"; do\n  if [ \"$a\" = \"status\" ]; then sleep 1; fi\ndone\nexec \"{real_git}\" \"$@\"\n"
            ),
        )
        .unwrap();
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut perms = std::fs::metadata(&fake_git).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&fake_git, perms).unwrap();
    }
    let _ = std::process::Command::new(&fake_git)
        .env("WARM", "1")
        .output();
    // Direct check: timeout on `status` keeps `refresh_index_if_unlocked` separate:
    let timed_client = GitClient::new()
        .with_executable(fake_git)
        .with_timeout(Duration::from_millis(80));
    rec.status_slow_streak = 1;
    rec.stale_index_suspected = false;
    // 1) Opt-in = false -> triggers Timeout -> marks stale, NO refresh:
    assert!(run_dirty_check_with_stale_policy(
        &timed_client,
        &repo,
        &mut rec,
        30_000,
        false
    ));
    assert!(rec.stale_index_suspected);
    assert_eq!(rec.last_index_refresh_at, Some(1_000));
    // 2) Opt-in = true past 6h -> runs refresh_index_if_unlocked & updates last_index_refresh_at:
    assert!(run_dirty_check_with_stale_policy(
        &timed_client,
        &repo,
        &mut rec,
        30_000,
        true
    ));
    assert!(!rec.stale_index_suspected);
    assert_eq!(rec.last_index_refresh_at, Some(30_000));
}

#[test]
fn revalidate_and_record_from_status_populate_stale_locks_when_ok() {
    use super::{record_from_status, revalidate_or_inspect_target_with_policy};
    use std::time::Duration;

    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("owner").join("locked-repo");
    std::fs::create_dir_all(&repo).unwrap();
    let git_cmd = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(&repo)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?} failed", args);
    };
    git_cmd(&["init", "-b", "main"]);
    git_cmd(&["config", "user.name", "Test"]);
    git_cmd(&["config", "user.email", "test@example.invalid"]);
    std::fs::write(repo.join("README.md"), "hello\n").unwrap();
    git_cmd(&["add", "README.md"]);
    git_cmd(&["commit", "-m", "init"]);

    let target = crate::repository_git::RepositoryTarget {
        provider: "github".into(),
        account: "owner".into(),
        source_index: 0,
        repo_index: 0,
        key: RepoKey::new("github", "github.com", "owner", "locked-repo"),
        name: "locked-repo".into(),
        url: "https://github.com/owner/locked-repo.git".into(),
        branch: "main".into(),
        credential_ref: None,
        endpoint: None,
        project_root: temp.path().to_path_buf(),
        path: repo.clone(),
    };

    std::fs::write(repo.join(".git").join("index.lock"), "").unwrap();
    let icons = std::collections::HashMap::new();

    // 1. Fingerprint miss (`check_dirty=true`) populates `stale_locks` even though status succeeds.
    let (miss_rec, _) = revalidate_or_inspect_target_with_policy(
        1,
        &target,
        None,
        true,
        false,
        &icons,
        Duration::from_secs(5),
    );
    assert_eq!(miss_rec.stale_locks, vec!["index.lock".to_string()]);

    // 2. Fingerprint hit also surfaces `stale_locks`.
    let (hit_rec, _) = revalidate_or_inspect_target_with_policy(
        1,
        &target,
        Some(&miss_rec),
        false,
        false,
        &icons,
        Duration::from_secs(5),
    );
    assert_eq!(hit_rec.stale_locks, vec!["index.lock".to_string()]);

    // 3. `record_from_status` populates `stale_locks` on both Ok and Err outcomes.
    let st_ok = crate::repository_git::inspect(&target);
    let from_ok = record_from_status(1, &target, &st_ok, None, &icons, false);
    assert_eq!(from_ok.stale_locks, vec!["index.lock".to_string()]);

    // 4. `inspect_refs_status` reads refs cleanly without failing on working-tree lock.
    let refs_no_remote = crate::repository_git::inspect_refs_status(&target);
    let refs_state = refs_no_remote.state.expect("refs read ok");
    assert_eq!(refs_state.branch.as_deref(), Some("main"));
    assert!(refs_state.local_revision.is_some());
    assert_eq!(refs_state.status, CloneStatus::Error);

    // With `refs/remotes/origin/main` matching HEAD, `inspect_refs_status` reports `Current`.
    git_cmd(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let refs_ok = crate::repository_git::inspect_refs_status(&target);
    assert_eq!(refs_ok.state.expect("refs ok").status, CloneStatus::Current);
}

#[test]
fn fingerprint_hit_clears_stale_dirty_status_when_worktree_becomes_clean() {
    use crate::repository_git::revalidate_or_inspect_target_with_policy;
    use std::time::Duration;
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("owner").join("cleaned-repo");
    std::fs::create_dir_all(&repo).unwrap();
    let git_cmd = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(&repo)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?} failed", args);
    };
    git_cmd(&["init", "-b", "main"]);
    git_cmd(&["config", "user.name", "Test"]);
    git_cmd(&["config", "user.email", "test@example.invalid"]);
    std::fs::write(repo.join("README.md"), "hello\n").unwrap();
    git_cmd(&["add", "README.md"]);
    git_cmd(&["commit", "-m", "init"]);
    git_cmd(&["update-ref", "refs/remotes/origin/main", "HEAD"]);

    let target = crate::repository_git::RepositoryTarget {
        provider: "github".into(),
        account: "owner".into(),
        source_index: 0,
        repo_index: 0,
        key: RepoKey::new("github", "github.com", "owner", "cleaned-repo"),
        name: "cleaned-repo".into(),
        url: "https://github.com/owner/cleaned-repo.git".into(),
        branch: "main".into(),
        credential_ref: None,
        endpoint: None,
        project_root: temp.path().to_path_buf(),
        path: repo.clone(),
    };
    let icons = std::collections::HashMap::new();

    let (mut cached, _) = revalidate_or_inspect_target_with_policy(
        1,
        &target,
        None,
        true,
        false,
        &icons,
        Duration::from_secs(5),
    );
    cached.status = CloneStatus::Dirty;
    cached.dirty_tracked = Some(true);
    cached.has_untracked = Some(false);
    cached.error_message = Some("1 modified/deleted tracked file".into());

    let (rechecked, _) = revalidate_or_inspect_target_with_policy(
        1,
        &target,
        Some(&cached),
        true,
        false,
        &icons,
        Duration::from_secs(5),
    );
    assert_eq!(rechecked.dirty_tracked, Some(false));
    assert_eq!(rechecked.status, CloneStatus::Current);
    assert_eq!(rechecked.error_message, None);

    std::fs::write(repo.join("local-new.txt"), "untracked\n").unwrap();
    let mut cached_untracked = cached.clone();
    cached_untracked.has_untracked = Some(true);
    let (still_dirty, _) = revalidate_or_inspect_target_with_policy(
        1,
        &target,
        Some(&cached_untracked),
        true,
        false,
        &icons,
        Duration::from_secs(5),
    );
    assert_eq!(still_dirty.status, CloneStatus::Dirty);

    std::fs::remove_file(repo.join("local-new.txt")).unwrap();
    let (cleared_untracked, _) = revalidate_or_inspect_target_with_policy(
        1,
        &target,
        Some(&still_dirty),
        true,
        false,
        &icons,
        Duration::from_secs(5),
    );
    assert_eq!(cleared_untracked.has_untracked, Some(false));
    assert_eq!(cleared_untracked.status, CloneStatus::Current);
    assert_eq!(cleared_untracked.error_message, None);
}
