use super::*;
use crate::credential::{GitCredentialContext, shell_quote};
use crate::destination::{DestinationKind, SymlinkState, classify_destination};
use crate::error::{command_error, redact_url_credentials, stdout};
use crate::partial::{PARTIAL_MARKER, PartialCloneGuard, format_partial_marker};
use crate::porcelain::PorcelainV2Summary;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
    source: PathBuf,
    remote: PathBuf,
    clone: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "release-desk-git-test-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).expect("create test directory");
        let source = root.join("source");
        let remote = root.join("remote.git");
        let clone = root.join("clone");
        git(
            &root,
            &["init", "--bare", remote.to_str().expect("UTF-8 test path")],
        );
        git(
            &root,
            &[
                "init",
                "-b",
                "main",
                source.to_str().expect("UTF-8 test path"),
            ],
        );
        git(&source, &["config", "user.name", "Test"]);
        git(&source, &["config", "user.email", "test@example.invalid"]);
        fs::write(source.join("README.md"), "initial\n").expect("write initial file");
        git(&source, &["add", "README.md"]);
        git(&source, &["commit", "-m", "initial"]);
        git(
            &source,
            &[
                "remote",
                "add",
                "origin",
                remote.to_str().expect("UTF-8 test path"),
            ],
        );
        git(&source, &["push", "-u", "origin", "main"]);
        git(&remote, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        Self {
            root,
            source,
            remote,
            clone,
        }
    }

    fn clone(&self) {
        let result = GitClient::new()
            .sync(
                self.remote.to_str().expect("UTF-8 test path"),
                &self.clone,
                "main",
            )
            .expect("clone");
        assert!(matches!(result, SyncOutcome::Cloned { .. }));
        git(&self.clone, &["config", "user.name", "Test"]);
        git(
            &self.clone,
            &["config", "user.email", "test@example.invalid"],
        );
    }

    fn push_new_commit(&self) {
        fs::write(self.source.join("remote.txt"), "remote change\n").expect("write remote file");
        git(&self.source, &["add", "remote.txt"]);
        git(&self.source, &["commit", "-m", "remote change"]);
        git(&self.source, &["push", "origin", "main"]);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn git(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .expect("run test Git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout(&output)
}

#[test]
fn absent_clone_and_clone_then_current() {
    let fixture = Fixture::new();
    let client = GitClient::new();
    assert_eq!(
        client
            .inspect(&fixture.clone, "main")
            .expect("inspect")
            .status,
        CloneStatus::NotCloned
    );
    fixture.clone();
    let state = client
        .inspect(&fixture.clone, "main")
        .expect("inspect clone");
    assert_eq!(state.status, CloneStatus::Current);
    assert_eq!(state.branch.as_deref(), Some("main"));
    assert_eq!(state.local_revision, state.remote_revision);
}

#[test]
fn fetch_and_fast_forward_clean_default_branch() {
    let fixture = Fixture::new();
    fixture.clone();
    fixture.push_new_commit();
    let client = GitClient::new();
    client.fetch(&fixture.clone).expect("fetch");
    let before = client.inspect(&fixture.clone, "main").expect("inspect");
    assert_eq!(before.status, CloneStatus::Behind);
    let outcome = client
        .sync(
            fixture.remote.to_str().expect("UTF-8 test path"),
            &fixture.clone,
            "main",
        )
        .expect("sync");
    assert!(matches!(outcome, SyncOutcome::FastForwarded { .. }));
    assert_eq!(
        client
            .inspect(&fixture.clone, "main")
            .expect("inspect")
            .status,
        CloneStatus::Current
    );
    assert!(fixture.clone.join("remote.txt").exists());
}

#[test]
fn cancellable_sync_reports_stages_and_fast_forwards_only_after_fetch() {
    let fixture = Fixture::new();
    fixture.clone();
    fixture.push_new_commit();
    let client = GitClient::new();
    let cancelled = AtomicBool::new(false);
    let mut stages = Vec::new();
    let outcome = client
        .sync_existing_cancellable(
            fixture.remote.to_str().expect("UTF-8 test path"),
            &fixture.clone,
            "main",
            &cancelled,
            |stage| stages.push(stage),
        )
        .expect("cancellable sync");

    assert!(matches!(outcome, SyncOutcome::FastForwarded { .. }));
    assert_eq!(
        stages,
        [
            "Checking local changes",
            "Fetching remote",
            "Comparing revisions",
            "Applying fast-forward"
        ]
    );
    assert_eq!(
        client
            .inspect(&fixture.clone, "main")
            .expect("inspect")
            .status,
        CloneStatus::Current
    );
}

#[test]
fn cancellable_sync_stops_before_running_git_when_cancelled() {
    let fixture = Fixture::new();
    fixture.clone();
    fixture.push_new_commit();
    let original = git(&fixture.clone, &["rev-parse", "HEAD"]);
    let cancelled = AtomicBool::new(true);
    let result = GitClient::new().sync_existing_cancellable(
        fixture.remote.to_str().expect("UTF-8 test path"),
        &fixture.clone,
        "main",
        &cancelled,
        |_| {},
    );

    assert!(matches!(result, Err(GitError::Cancelled)));
    assert_eq!(git(&fixture.clone, &["rev-parse", "HEAD"]), original);
}

#[test]
fn dirty_clone_is_not_fast_forwarded() {
    let fixture = Fixture::new();
    fixture.clone();
    let original = git(&fixture.clone, &["rev-parse", "HEAD"]);
    fs::write(fixture.clone.join("untracked.txt"), "local work\n").expect("write local file");
    fixture.push_new_commit();
    let result = GitClient::new()
        .sync(
            fixture.remote.to_str().expect("UTF-8 test path"),
            &fixture.clone,
            "main",
        )
        .expect("sync");
    assert!(matches!(
        result,
        SyncOutcome::Skipped(CloneState {
            status: CloneStatus::Dirty,
            ..
        })
    ));
    assert_eq!(git(&fixture.clone, &["rev-parse", "HEAD"]), original);
}

#[test]
fn identifies_ahead_diverged_and_detached() {
    let fixture = Fixture::new();
    fixture.clone();
    fs::write(fixture.clone.join("local.txt"), "local\n").expect("write local file");
    git(&fixture.clone, &["add", "local.txt"]);
    git(&fixture.clone, &["commit", "-m", "local change"]);
    let client = GitClient::new();
    assert_eq!(
        client
            .inspect(&fixture.clone, "main")
            .expect("inspect")
            .status,
        CloneStatus::Ahead
    );
    fixture.push_new_commit();
    client.fetch(&fixture.clone).expect("fetch");
    assert_eq!(
        client
            .inspect(&fixture.clone, "main")
            .expect("inspect")
            .status,
        CloneStatus::Diverged
    );
    git(&fixture.clone, &["checkout", "--detach"]);
    assert_eq!(
        client
            .inspect(&fixture.clone, "main")
            .expect("inspect")
            .status,
        CloneStatus::Detached
    );
}

#[test]
fn project_credentials_are_scoped_to_one_https_remote() {
    let executable = std::env::current_exe().expect("test executable");
    let context = GitCredentialContext::new(
        executable.clone(),
        "saved-account".into(),
        "https://github.com/owner/repo.git",
    )
    .expect("valid credential scope");
    let client = GitClient::new().with_credential(context);
    assert!(
        client
            .validate_credential_remote("https://github.com/owner/repo.git")
            .is_ok()
    );
    assert!(
        client
            .validate_credential_remote("https://github.com/other/repo.git")
            .is_err()
    );
    for remote in [
        "http://github.com/owner/repo.git",
        "https://user@github.com/owner/repo.git",
        "https://github.com/../repo.git",
        "https://evil.example/owner/repo.git",
    ] {
        assert!(
            GitCredentialContext::new(executable.clone(), "saved-account".into(), remote).is_err()
        );
    }
}

#[test]
fn provider_credentials_require_the_configured_host_and_repository() {
    let executable = std::env::current_exe().expect("test executable");
    let remote = "https://git.example.com/team/app.git";
    let credential = GitCredentialContext::for_provider(
        executable.clone(),
        "saved-forge-token".into(),
        remote,
        "git.example.com",
        "developer",
    )
    .expect("forge credential scope");
    let client = GitClient::new().with_credential(credential);
    assert!(client.validate_credential_remote(remote).is_ok());
    assert!(
        client
            .validate_credential_remote("https://git.example.com/other/app.git")
            .is_err()
    );
    assert!(
        GitCredentialContext::for_provider(
            executable,
            "saved-forge-token".into(),
            "https://other.example.com/team/app.git",
            "git.example.com",
            "developer",
        )
        .is_err()
    );
}

#[test]
fn rejects_unrelated_directory_and_unsafe_branch() {
    let fixture = Fixture::new();
    let unrelated = fixture.root.join("unrelated");
    fs::create_dir(&unrelated).expect("create unrelated directory");
    let client = GitClient::new();
    assert_eq!(
        client.inspect(&unrelated, "main").expect("inspect").status,
        CloneStatus::Error
    );
    assert!(matches!(
        client.sync("-bad", &fixture.clone, "main"),
        Err(GitError::InvalidInput(_))
    ));
    assert!(matches!(
        client.inspect(&fixture.clone, "--upload-pack=evil"),
        Err(GitError::InvalidInput(_))
    ));
    assert!(matches!(
        client.sync(
            "https://token@github.com/owner/repo.git",
            &fixture.clone,
            "main"
        ),
        Err(GitError::InvalidInput(_))
    ));
}

#[test]
fn refuses_to_fetch_unexpected_origin() {
    let fixture = Fixture::new();
    fixture.clone();
    let outcome = GitClient::new()
        .sync("/some/other/repository.git", &fixture.clone, "main")
        .expect("check origin");
    assert!(matches!(
        outcome,
        SyncOutcome::Skipped(CloneState {
            status: CloneStatus::Error,
            ..
        })
    ));
}

#[test]
fn verified_fetch_checks_origin_and_reports_behind_without_updating() {
    let fixture = Fixture::new();
    fixture.clone();
    fixture.push_new_commit();
    let client = GitClient::new();
    let bad = client
        .fetch_verified("/wrong", &fixture.clone, "main")
        .expect("verify");
    assert_eq!(bad.status, CloneStatus::Error);
    let state = client
        .fetch_verified(
            fixture.remote.to_str().expect("path"),
            &fixture.clone,
            "main",
        )
        .expect("fetch");
    assert_eq!(state.status, CloneStatus::Behind);
    assert!(!fixture.clone.join("remote.txt").exists());
}

#[test]
fn clone_only_refuses_existing_checkout_and_clones_into_empty_directory() {
    let fixture = Fixture::new();
    fixture.clone();
    fixture.push_new_commit();
    let client = GitClient::new();
    assert!(
        client
            .clone_only(
                fixture.remote.to_str().expect("path"),
                &fixture.clone,
                "main"
            )
            .is_err()
    );
    assert!(!fixture.clone.join("remote.txt").exists());
    let empty = fixture.root.join("empty");
    fs::create_dir(&empty).expect("empty directory");
    let outcome = client
        .clone_only(fixture.remote.to_str().expect("path"), &empty, "main")
        .expect("empty dir should be clonable");
    assert!(matches!(outcome, SyncOutcome::Cloned { .. }));
    assert!(empty.join(".git").is_dir());
    assert!(empty.join("README.md").is_file());
}

#[test]
fn destination_classifier_covers_every_path_state() {
    let fixture = Fixture::new();
    let missing = fixture.root.join("missing");
    assert_eq!(
        classify_destination(&fixture.root, &missing),
        DestinationKind::Missing
    );

    let empty = fixture.root.join("empty");
    fs::create_dir(&empty).unwrap();
    assert_eq!(
        classify_destination(&fixture.root, &empty),
        DestinationKind::EmptyDir
    );

    let non_git = fixture.root.join("nongit");
    fs::create_dir(&non_git).unwrap();
    fs::write(non_git.join("notes.txt"), "keep").unwrap();
    assert_eq!(
        classify_destination(&fixture.root, &non_git),
        DestinationKind::NonGitDir
    );

    fixture.clone();
    assert_eq!(
        classify_destination(&fixture.root, &fixture.clone),
        DestinationKind::GitRepo
    );

    let nested = fixture.clone.join("sub");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("file.txt"), "inside parent").unwrap();
    assert!(matches!(
        classify_destination(&fixture.root, &nested),
        DestinationKind::WrongRoot { .. }
    ));

    let outside = fixture.root.parent().unwrap().join("outside");
    assert!(matches!(
        classify_destination(&fixture.root, &outside),
        DestinationKind::Unreadable(_)
    ));

    #[cfg(unix)]
    {
        let broken = fixture.root.join("broken-link");
        std::os::unix::fs::symlink(fixture.root.join("nowhere"), &broken).unwrap();
        assert_eq!(
            classify_destination(&fixture.root, &broken),
            DestinationKind::Symlink(SymlinkState::Broken)
        );

        let valid = fixture.root.join("valid-link");
        std::os::unix::fs::symlink(&fixture.clone, &valid).unwrap();
        assert_eq!(
            classify_destination(&fixture.root, &valid),
            DestinationKind::Symlink(SymlinkState::Valid)
        );
    }
}

#[test]
fn atomic_clone_cleans_partial_on_failure_cancel_panic_and_handles_empty_remote() {
    let fixture = Fixture::new();
    let client = GitClient::new();
    let target = fixture.root.join("owner").join("demo");

    // Failure leaves no target dir and no .partial dir
    assert!(
        client
            .clone_atomic_cancellable(
                &fixture.root,
                "/nonexistent/remote.git",
                &target,
                "main",
                false,
                &AtomicBool::new(false),
                |_| {}
            )
            .is_err()
    );
    assert!(!target.exists());
    let parent = target.parent().unwrap();
    assert!(fs::read_dir(parent).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".partial")
    }));

    // Pre-cancelled clone leaves no .partial dir
    assert!(matches!(
        client.clone_atomic_cancellable(
            &fixture.root,
            fixture.remote.to_str().unwrap(),
            &target,
            "main",
            false,
            &AtomicBool::new(true),
            |_| {}
        ),
        Err(GitError::Cancelled)
    ));
    assert!(!target.exists());

    // Panic while PartialCloneGuard is armed cleans only marked dir
    let partial = parent.join("demo.partial-panic");
    fs::create_dir_all(&partial).unwrap();
    fs::write(partial.join(PARTIAL_MARKER), b"marker").unwrap();
    let _ = std::panic::catch_unwind(|| {
        let _guard = PartialCloneGuard::new(partial.clone());
        panic!("simulated panic");
    });
    assert!(!partial.exists());

    // Empty remote returns SyncOutcome::Cloned instead of Skipped
    let empty_remote = fixture.root.join("empty-remote.git");
    git(
        &fixture.root,
        &[
            "init",
            "--bare",
            "-b",
            "main",
            empty_remote.to_str().unwrap(),
        ],
    );
    let outcome = client
        .clone_atomic_cancellable(
            &fixture.root,
            empty_remote.to_str().unwrap(),
            &target,
            "main",
            false,
            &AtomicBool::new(false),
            |_| {},
        )
        .expect("empty remote should clone cleanly");
    assert_eq!(
        outcome,
        SyncOutcome::Cloned {
            revision: String::new()
        }
    );
    assert!(target.join(".git").is_dir());

    // Stale partial cleanup requires marker + dead PID + minimum age
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let stale_old_dead = parent.join("x.partial-dead-old");
    fs::create_dir_all(&stale_old_dead).unwrap();
    fs::write(
        stale_old_dead.join(PARTIAL_MARKER),
        format_partial_marker(999_999, now_secs.saturating_sub(600)),
    )
    .unwrap();

    let young_dead = parent.join("x.partial-dead-young");
    fs::create_dir_all(&young_dead).unwrap();
    fs::write(
        young_dead.join(PARTIAL_MARKER),
        format_partial_marker(999_999, now_secs),
    )
    .unwrap();

    let live_old = parent.join("x.partial-live-old");
    fs::create_dir_all(&live_old).unwrap();
    fs::write(
        live_old.join(PARTIAL_MARKER),
        format_partial_marker(std::process::id(), now_secs.saturating_sub(600)),
    )
    .unwrap();

    let user_dir = parent.join("user.partial-keep");
    fs::create_dir_all(&user_dir).unwrap();

    assert_eq!(
        cleanup_stale_partial_clones(std::slice::from_ref(&fixture.root)),
        1
    );
    assert!(!stale_old_dead.exists());
    assert!(young_dead.exists(), "young partial dir must not be deleted");
    assert!(
        live_old.exists(),
        "live-PID partial dir must not be deleted"
    );
    assert!(user_dir.exists(), "unmarked dir must not be deleted");
}

#[cfg(unix)]
#[test]
fn timeout_and_cancel_kill_entire_git_process_group() {
    let fixture = Fixture::new();
    let pid_file = fixture.root.join("child_sleep.pid");
    let alias = format!(
        "alias.hang=!sh -c 'sleep 30 & echo $! > {}; wait'",
        shell_quote(pid_file.to_str().unwrap())
    );

    // 1. Timeout kills parent AND spawned `sleep 30` grandchild.
    let timed = GitClient::new().with_timeout(Duration::from_millis(250));
    let err = timed
        .run(Some(&fixture.root), "test timeout", ["-c", &alias, "hang"])
        .unwrap_err();
    assert!(
        matches!(err, GitError::TimedOut { .. }),
        "expected TimedOut, got {err:?}"
    );
    std::thread::sleep(Duration::from_millis(80));
    let grandchild_pid: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(
        !is_pid_alive(grandchild_pid),
        "grandchild sleep process {grandchild_pid} survived timeout kill!"
    );

    // 2. Cancellation kills parent AND spawned `sleep 30` grandchild.
    let _ = fs::remove_file(&pid_file);
    let cancel = AtomicBool::new(false);
    let pid_file_wait = pid_file.clone();
    std::thread::scope(|s| {
        s.spawn(|| {
            for _ in 0..50 {
                if pid_file_wait.exists() {
                    std::thread::sleep(Duration::from_millis(50));
                    cancel.store(true, Ordering::Release);
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let client = GitClient::new().with_timeout(Duration::from_secs(10));
        let res = client.run_cancellable(
            Some(&fixture.root),
            "test cancel",
            ["-c", &alias, "hang"],
            &cancel,
        );
        assert!(matches!(res, Err(GitError::Cancelled)), "got {res:?}");
    });
    std::thread::sleep(Duration::from_millis(80));
    let cancelled_pid: u32 = fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(
        !is_pid_alive(cancelled_pid),
        "grandchild sleep process {cancelled_pid} survived cancel kill!"
    );
}

#[test]
fn redacts_url_credentials_in_logs() {
    let raw = "fatal: could not access 'https://alice:ghp_secret123@github.com/org/repo.git/'";
    let clean = redact_url_credentials(raw);
    assert!(!clean.contains("alice"));
    assert!(!clean.contains("ghp_secret123"));
    assert!(clean.contains("https://<redacted>@github.com/org/repo.git/"));
}

#[test]
fn parses_git_clone_progress_percent() {
    let p = parse_git_progress("Receiving objects:  45% (10/22), 1.2 MiB | 3.0 MiB/s").unwrap();
    assert_eq!(p.percent, Some(45));
    assert!(parse_git_progress("   ").is_none());
}

#[test]
fn clone_only_creates_new_checkout() {
    let fixture = Fixture::new();
    let result = GitClient::new()
        .clone_only(
            fixture.remote.to_str().expect("path"),
            &fixture.clone,
            "main",
        )
        .expect("clone");
    assert!(matches!(result, SyncOutcome::Cloned { .. }));
}

#[test]
fn sync_existing_does_not_clone_missing_directory() {
    let fixture = Fixture::new();
    let outcome = GitClient::new()
        .sync_existing(
            fixture.remote.to_str().expect("path"),
            &fixture.clone,
            "main",
        )
        .expect("sync");
    assert!(matches!(
        outcome,
        SyncOutcome::Skipped(CloneState {
            status: CloneStatus::NotCloned,
            ..
        })
    ));
    assert!(!fixture.clone.exists());
}

#[test]
fn empty_checkout_is_not_an_update_error() {
    let fixture = Fixture::new();
    let empty = fixture.root.join("empty-checkout");
    git(
        &fixture.root,
        &["init", "-b", "main", empty.to_str().unwrap()],
    );
    let state = GitClient::new().inspect(&empty, "main").unwrap();
    assert_eq!(state.status, CloneStatus::Current);
    assert!(state.local_revision.is_none());
    assert!(state.message.unwrap().contains("no commits"));
}

#[test]
fn existing_unborn_branch_can_start_from_verified_origin() {
    let fixture = Fixture::new();
    let empty = fixture.root.join("empty-checkout");
    git(
        &fixture.root,
        &["init", "-b", "main", empty.to_str().unwrap()],
    );
    git(
        &empty,
        &["remote", "add", "origin", fixture.remote.to_str().unwrap()],
    );
    let outcome = GitClient::new()
        .sync_existing(fixture.remote.to_str().unwrap(), &empty, "main")
        .unwrap();
    assert!(matches!(outcome, SyncOutcome::FastForwarded { .. }));
    assert_eq!(
        GitClient::new().inspect(&empty, "main").unwrap().status,
        CloneStatus::Current
    );
    assert!(empty.join("README.md").is_file());
}

#[test]
fn alternate_branch_is_preserved() {
    let fixture = Fixture::new();
    fixture.clone();
    git(&fixture.clone, &["switch", "-c", "topic"]);
    fixture.push_new_commit();
    let outcome = GitClient::new()
        .sync(
            fixture.remote.to_str().expect("UTF-8 test path"),
            &fixture.clone,
            "main",
        )
        .expect("sync");
    assert!(matches!(
        outcome,
        SyncOutcome::Skipped(CloneState {
            status: CloneStatus::OtherBranch,
            ..
        })
    ));
    assert_eq!(git(&fixture.clone, &["branch", "--show-current"]), "topic");
}

#[test]
fn recent_commits_returns_log_entries() {
    let fixture = Fixture::new();
    fixture.clone();
    let commits = GitClient::new()
        .recent_commits(&fixture.clone, 10)
        .expect("recent commits");
    assert!(!commits.is_empty());
    assert_eq!(commits[0].message, "initial");
    assert!(!commits[0].short_hash.is_empty());
    assert!(!commits[0].hash.is_empty());
}

#[cfg(unix)]
#[test]
fn c5_sigterm_grace_progressing_transfer_and_fetch_kill_leave_no_locks() {
    let fixture = Fixture::new();
    fixture.clone();
    fixture.push_new_commit();

    // 1. Slow progressing transfer (emits stderr bytes every 80ms for ~800ms, exceeding 400ms stall)
    // MUST NOT be killed when progress bytes keep arriving before each 400ms silence window!
    let slow_script = fixture.root.join("git-slow-progress");
    let trace_log = fixture.root.join("slow_trace.log");
    let real_git = [
        "/opt/homebrew/bin/git",
        "/usr/local/bin/git",
        "/usr/bin/git",
    ]
    .into_iter()
    .find(|p| Path::new(p).exists())
    .unwrap_or("git");
    let trace_s = trace_log.display();
    fs::write(
            &slow_script,
            format!(
                "#!/usr/bin/perl\nuse strict;\nexit 0 if $ENV{{WARM}};\nopen(my $log, '>>', \"{trace_s}\");\nselect((select($log), $|=1)[0]);\nselect(STDERR);\n$| = 1;\nprint $log \"started\\n\";\nfor my $i (1..10) {{\n  print STDERR \"remote: Compressing objects: $i\\n\";\n  print $log \"wrote $i\\n\";\n  select(undef, undef, undef, 0.08);\n}}\nprint $log \"exec git\\n\";\nexec(\"{real_git}\", @ARGV) or die $!;\n"
            ),
        )
        .unwrap();
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut perms = fs::metadata(&slow_script).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&slow_script, perms).unwrap();
    }
    // Warm macOS first-exec verification on newly created script before timed run.
    let _ = Command::new(&slow_script).env("WARM", "1").output();
    let progressing_client = GitClient {
        executable: slow_script.into_os_string(),
        stall_timeout: Some(Duration::from_millis(400)),
        ..GitClient::new()
    };
    let res = progressing_client.fetch(&fixture.clone);
    let trace_contents = fs::read_to_string(&trace_log).unwrap_or_default();
    assert!(
        res.is_ok(),
        "progressing transfer must not be killed by stall timeout, got: {res:?}; trace:\n{trace_contents}"
    );

    // 2. Stalled transfer against a local remote killed cleanly via SIGTERM -> grace -> SIGKILL leaves no lock files.
    fs::write(fixture.source.join("remote2.txt"), "remote change 2\n").unwrap();
    git(&fixture.source, &["add", "remote2.txt"]);
    git(&fixture.source, &["commit", "-m", "remote change 2"]);
    git(&fixture.source, &["push", "origin", "main"]);
    let stalled_script = fixture.root.join("git-stalled-fetch");
    fs::write(
            &stalled_script,
            format!(
                "#!/bin/sh\nif [ \"$WARM\" = \"1\" ]; then exit 0; fi\nif [ \"$1\" = \"fetch\" ]; then\n  sleep 30 & wait\n  exit 0\nfi\nexec \"{real_git}\" \"$@\"\n"
            ),
        )
        .unwrap();
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut perms = fs::metadata(&stalled_script).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&stalled_script, perms).unwrap();
    }
    let _ = Command::new(&stalled_script).env("WARM", "1").output();
    let stalled_client = GitClient {
        executable: stalled_script.into_os_string(),
        stall_timeout: Some(Duration::from_millis(120)),
        termination_grace: Duration::from_millis(120),
        ..GitClient::new()
    };
    let err = stalled_client.fetch(&fixture.clone).unwrap_err();
    assert!(matches!(err, GitError::TimedOut { .. }));
    assert!(
        detect_stale_locks(&fixture.clone).is_empty(),
        "killing a stalled fetch must leave no stale .lock files behind"
    );

    // 3. Stale lock detection finds locks without removing them until explicit confirmation.
    let lock = fixture.clone.join(".git/index.lock");
    fs::write(&lock, "").unwrap();
    let ref_lock = fixture.clone.join(".git/refs/heads/main.lock");
    fs::write(&ref_lock, "").unwrap();
    let found = detect_stale_locks(&fixture.clone);
    assert_eq!(found.len(), 2);
    assert!(lock.exists() && ref_lock.exists());
    assert_eq!(remove_stale_locks_explicit(&fixture.clone).unwrap(), 2);
    assert!(detect_stale_locks(&fixture.clone).is_empty());
}

#[test]
fn phase5_porcelain_v2_collapses_subprocesses_and_falls_back_on_custom_upstream() {
    perf::set_enabled(true);
    let fixture = Fixture::new();
    fixture.clone();
    let client = GitClient::new();

    // 1. Clean default branch tracking origin/main -> 1 subprocess total!
    let sub_before = perf::reset_subprocess_counter();
    let (state, ahead, behind, dirty) = client
        .inspect_refs_and_dirty_uno(&fixture.clone, "main")
        .unwrap();
    let (subs, _) = perf::subprocess_delta(sub_before);
    assert_eq!(state.status, CloneStatus::Current);
    assert_eq!((ahead, behind, dirty), (Some(0), Some(0), false));
    assert_eq!(subs, 1, "clean matching upstream must take 1 subprocess");

    // 2. Tracked change + untracked file -> dirty_tracked = true with -uno in 1 subprocess.
    fs::write(fixture.clone.join("untracked.tmp"), "ignore me\n").unwrap();
    let (s2, _, _, d2) = client
        .inspect_refs_and_dirty_uno(&fixture.clone, "main")
        .unwrap();
    assert!(
        !d2,
        "-uno must treat untracked-only file as clean tracked state"
    );
    assert_eq!(s2.status, CloneStatus::Current);
    fs::write(fixture.clone.join("README.md"), "modified\n").unwrap();
    let sub_before_d = perf::reset_subprocess_counter();
    let (s3, _, _, d3) = client
        .inspect_refs_and_dirty_uno(&fixture.clone, "main")
        .unwrap();
    assert!(d3);
    assert_eq!(s3.status, CloneStatus::Current);
    assert_eq!(perf::subprocess_delta(sub_before_d).0, 1);

    // 3. Unset/custom upstream falls back cleanly to rev-parse + rev-list against origin/main!
    git(&fixture.clone, &["checkout", "--", "README.md"]);
    git(&fixture.clone, &["branch", "--unset-upstream", "main"]);
    fixture.push_new_commit();
    git(&fixture.clone, &["fetch", "origin"]);
    let (s4, a4, b4, d4) = client
        .inspect_refs_and_dirty_uno(&fixture.clone, "main")
        .unwrap();
    assert_eq!(s4.status, CloneStatus::Behind);
    assert_eq!((a4, b4, d4), (Some(0), Some(1), false));

    // 4. fetch_verified on clean matching upstream uses <= 3 subprocesses (down from 12-15).
    git(&fixture.clone, &["merge", "--ff-only", "origin/main"]);
    git(
        &fixture.clone,
        &["branch", "--set-upstream-to=origin/main", "main"],
    );
    let sub_before_f = perf::reset_subprocess_counter();
    let fstate = client
        .fetch_verified(fixture.remote.to_str().unwrap(), &fixture.clone, "main")
        .unwrap();
    let (fsubs, _) = perf::subprocess_delta(sub_before_f);
    assert_eq!(fstate.status, CloneStatus::Current);
    assert!(
        fsubs <= 3,
        "fetch_verified should run <= 3 subprocesses, got {fsubs}"
    );
}

#[test]
fn d5_porcelain_v2_dirty_detached_other_no_upstream_unborn_empty_remote() {
    let fixture = Fixture::new();
    fixture.clone();
    let client = GitClient::new();
    let remote_str = fixture.remote.to_str().unwrap();

    // 1. dirty+behind: tracked edit + upstream commit -> both inspect() and inspect_refs_and_dirty_uno()
    // MUST report remote_revision and ahead=Some(0), behind=Some(1) against origin/main.
    fixture.push_new_commit();
    git(&fixture.clone, &["fetch", "origin"]);
    fs::write(fixture.clone.join("README.md"), "dirty edit\n").unwrap();
    let (st_uno, a_uno, b_uno, dirty_uno) = client
        .inspect_refs_and_dirty_uno(&fixture.clone, "main")
        .unwrap();
    assert_eq!(st_uno.status, CloneStatus::Behind);
    assert_eq!((a_uno, b_uno, dirty_uno), (Some(0), Some(1), true));
    let (st_full, a_full, b_full, dirty_full) = client
        .inspect_porcelain_v2_inner(&fixture.clone, "main", true, true, None, false)
        .unwrap();
    assert_eq!(st_full.status, CloneStatus::Dirty);
    assert_eq!((a_full, b_full, dirty_full), (Some(0), Some(1), true));
    assert!(st_full.remote_revision.is_some());

    // 2. dirty+ahead: clean ff, make 1 local ahead commit + tracked edit.
    git(&fixture.clone, &["checkout", "--", "README.md"]);
    git(&fixture.clone, &["merge", "--ff-only", "origin/main"]);
    fs::write(fixture.clone.join("local.txt"), "local ahead\n").unwrap();
    git(&fixture.clone, &["add", "local.txt"]);
    git(&fixture.clone, &["commit", "-m", "local ahead"]);
    fs::write(fixture.clone.join("README.md"), "dirty ahead\n").unwrap();
    let (st_ua, a_ua, b_ua, dirty_ua) = client
        .inspect_refs_and_dirty_uno(&fixture.clone, "main")
        .unwrap();
    assert_eq!(st_ua.status, CloneStatus::Ahead);
    assert_eq!((a_ua, b_ua, dirty_ua), (Some(1), Some(0), true));
    let (st_fa, a_fa, b_fa, dirty_fa) = client
        .inspect_porcelain_v2_inner(&fixture.clone, "main", true, true, None, false)
        .unwrap();
    assert_eq!(st_fa.status, CloneStatus::Dirty);
    assert_eq!((a_fa, b_fa, dirty_fa), (Some(1), Some(0), true));

    // 3. detached HEAD (at HEAD~1 while origin/main is 1 behind HEAD -> 0 ahead, 0 behind origin/main)
    git(&fixture.clone, &["checkout", "--", "README.md"]);
    git(&fixture.clone, &["checkout", "--detach", "origin/main"]);
    let (st_det, a_det, b_det, _) = client
        .inspect_refs_and_dirty_uno(&fixture.clone, "main")
        .unwrap();
    assert_eq!(st_det.status, CloneStatus::Detached);
    assert!(st_det.branch.is_none());
    assert_eq!((a_det, b_det), (Some(0), Some(0)));

    // 4. non-default branch WITH its own tracked upstream `origin/feature` at +0 -0,
    // while `origin/main` moved ahead by 1 -> MUST measure against origin/main (behind=1), NOT origin/feature!
    git(&fixture.clone, &["switch", "-c", "feature"]);
    git(&fixture.clone, &["push", "-u", "origin", "feature"]);
    fs::write(fixture.source.join("remote2.txt"), "remote change 2\n").unwrap();
    git(&fixture.source, &["add", "remote2.txt"]);
    git(&fixture.source, &["commit", "-m", "remote change 2"]);
    git(&fixture.source, &["push", "origin", "main"]);
    git(&fixture.clone, &["fetch", "origin"]);
    let (st_oth, a_oth, b_oth, _) = client
        .inspect_refs_and_dirty_uno(&fixture.clone, "main")
        .unwrap();
    assert_eq!(st_oth.status, CloneStatus::OtherBranch);
    assert_eq!(st_oth.branch.as_deref(), Some("feature"));
    assert_eq!((a_oth, b_oth), (Some(0), Some(1)));

    // 5. no upstream on default branch `main` (reset main back to origin/main~1 and unset upstream)
    git(&fixture.clone, &["switch", "main"]);
    git(&fixture.clone, &["reset", "--hard", "origin/main~1"]);
    git(&fixture.clone, &["branch", "--unset-upstream", "main"]);
    let (st_nou, a_nou, b_nou, _) = client
        .inspect_refs_and_dirty_uno(&fixture.clone, "main")
        .unwrap();
    assert_eq!(st_nou.status, CloneStatus::Behind);
    assert_eq!((a_nou, b_nou), (Some(0), Some(1)));

    // 6. unborn branch with non-empty remote
    let unborn = fixture.root.join("unborn");
    git(
        &fixture.root,
        &["init", "-b", "main", unborn.to_str().unwrap()],
    );
    git(&unborn, &["remote", "add", "origin", remote_str]);
    git(&unborn, &["fetch", "origin"]);
    let (st_unb, a_unb, b_unb, _) = client.inspect_refs_and_dirty_uno(&unborn, "main").unwrap();
    assert_eq!(st_unb.status, CloneStatus::Error);
    assert!(st_unb.local_revision.is_none());
    assert!(st_unb.remote_revision.is_some());
    assert_eq!((a_unb, b_unb), (None, None));

    // 7a. empty remote + unborn local checkout
    let empty_local = fixture.root.join("empty-local");
    let empty_remote = fixture.root.join("empty-remote");
    git(
        &fixture.root,
        &["init", "--bare", empty_remote.to_str().unwrap()],
    );
    git(
        &fixture.root,
        &["init", "-b", "main", empty_local.to_str().unwrap()],
    );
    git(
        &empty_local,
        &["remote", "add", "origin", empty_remote.to_str().unwrap()],
    );
    let _ = client.fetch(&empty_local);
    let (st_emp, a_emp, b_emp, _) = client
        .inspect_refs_and_dirty_uno(&empty_local, "main")
        .unwrap();
    assert_eq!(st_emp.status, CloneStatus::Current);
    assert_eq!((a_emp, b_emp), (None, None));

    // 7b. committed local + empty remote -> Error ("online branch main is unavailable"), (None, None)
    fs::write(empty_local.join("first.txt"), "one\n").unwrap();
    git(&empty_local, &["add", "first.txt"]);
    git(&empty_local, &["commit", "-m", "first"]);
    let (st_emp2, a_emp2, b_emp2, _) = client
        .inspect_refs_and_dirty_uno(&empty_local, "main")
        .unwrap();
    assert_eq!(st_emp2.status, CloneStatus::Error);
    assert!(st_emp2.local_revision.is_some());
    assert!(st_emp2.remote_revision.is_none());
    assert_eq!((a_emp2, b_emp2), (None, None));
}

#[test]
fn fast_forward_lock_preflight_redacted_stderr_and_dirty_detail_summary() {
    let fixture = Fixture::new();
    fixture.clone();
    fixture.push_new_commit();
    let remote_str = fixture.remote.to_str().unwrap();

    let client = GitClient::new();
    // 1. fast-forward and branch setup must never be killed by a fixed local timer.
    assert_eq!(client.effective_limits("fast-forward"), (None, None));
    assert_eq!(client.effective_limits("set up local branch"), (None, None));

    // 2. Stale `.git/index.lock` preflights cleanly with lock details before merge --ff-only.
    let lock = fixture.clone.join(".git").join("index.lock");
    fs::write(&lock, "").unwrap();
    let err = client
        .sync_existing_cancellable(
            remote_str,
            &fixture.clone,
            "main",
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("index.lock"),
        "expected lock error detail: {err}"
    );
    fs::remove_file(&lock).unwrap();

    // 3. Failed git stderr detail is captured and URL credentials are redacted.
    let fake_output = Output {
            status: Command::new("/usr/bin/false").status().unwrap(),
            stdout: Vec::new(),
            stderr: b"fatal: cannot access 'https://x-access-token:ghp_SECRET123@github.com/org/repo.git': failed\n".to_vec(),
        };
    let cmd_err = command_error("fetch", &fake_output).to_string();
    assert!(
        !cmd_err.contains("ghp_SECRET123"),
        "secret leaked: {cmd_err}"
    );
    assert!(
        cmd_err.contains("<redacted>@github.com"),
        "missing redaction: {cmd_err}"
    );

    // 4. PorcelainV2Summary surfaces modified file count + ORIG_HEAD note.
    let mut porcelain = String::from("# branch.oid abcdef1\n# branch.head main\n");
    for i in 0..12 {
        porcelain.push_str(&format!(
            "1 .M N... 100644 100644 100644 0000000 0000000 file_{i}.rs\n"
        ));
    }
    let parsed = PorcelainV2Summary::parse(&porcelain);
    let msg = parsed.dirty_detail_message(true);
    assert!(msg.contains("12 modified/deleted tracked files"), "{msg}");
    assert!(msg.contains("file_0.rs"), "{msg}");
    assert!(msg.contains("ORIG_HEAD"), "{msg}");
}

#[test]
fn command_error_skips_cr_progress_and_truncates_utf8_safely() {
    let progress_stderr = b"Updating files: 20% (126/602)\rUpdating files: 21% (127/602)\r\nerror: unable to unlink old 'Cargo.lock': Illegal byte sequence\nfatal: Could not reset index file to revision 'HEAD'.\n";
    let output = Output {
        status: Command::new("/usr/bin/false").status().unwrap(),
        stdout: Vec::new(),
        stderr: progress_stderr.to_vec(),
    };
    let err = command_error("fast-forward", &output).to_string();
    assert!(
        !err.contains("Updating files:"),
        "progress line leaked into error: {err}"
    );
    assert!(
        err.contains("unable to unlink old 'Cargo.lock': Illegal byte sequence"),
        "missing real error detail: {err}"
    );

    let multibyte = format!("fatal: {}", "é".repeat(250));
    let utf8_output = Output {
        status: Command::new("/usr/bin/false").status().unwrap(),
        stdout: Vec::new(),
        stderr: multibyte.into_bytes(),
    };
    let utf8_err = command_error("fetch", &utf8_output).to_string();
    assert!(utf8_err.ends_with('…'), "expected ellipsis: {utf8_err}");
}

#[test]
fn credential_and_config_isolation_only_apply_to_network_operations() {
    let executable = std::env::current_exe().expect("test executable");
    let cred = GitCredentialContext::new(
        executable,
        "saved-account".into(),
        "https://github.com/owner/repo.git",
    )
    .expect("valid credential");
    let client = GitClient::new().with_credential(cred);

    let env_map = |cmd: &Command| {
        cmd.get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|val| val.to_string_lossy().into_owned()),
                )
            })
            .collect::<std::collections::HashMap<_, _>>()
    };

    let local_cmd = client
        .command(None, "fast-forward", ["merge", "--ff-only"])
        .expect("local command");
    let local_envs = env_map(&local_cmd);
    assert!(!local_envs.contains_key("GIT_CONFIG_NOSYSTEM"));
    assert!(!local_envs.contains_key("GIT_CONFIG_GLOBAL"));
    assert!(!local_envs.contains_key("REPO_MANAGER_CREDENTIAL_REF"));

    let net_cmd = client
        .command(None, "fetch", ["fetch", "--prune", "--progress", "origin"])
        .expect("network command");
    let net_envs = env_map(&net_cmd);
    assert_eq!(
        net_envs
            .get("GIT_CONFIG_NOSYSTEM")
            .and_then(|v| v.as_deref()),
        Some("1")
    );
    assert_eq!(
        net_envs.get("GIT_CONFIG_GLOBAL").and_then(|v| v.as_deref()),
        Some("/dev/null")
    );
    assert_eq!(
        net_envs
            .get("REPO_MANAGER_CREDENTIAL_REF")
            .and_then(|v| v.as_deref()),
        Some("saved-account")
    );
}

#[test]
fn sync_existing_cancellable_skips_dirty_before_fetch_and_handles_current_without_extra_status() {
    let fixture = Fixture::new();
    fixture.clone();
    let remote_str = fixture.remote.to_str().expect("UTF-8 test path");
    let client = GitClient::new();

    // 1. Clean Current checkout runs `git status` only once (not after fetch).
    #[cfg(unix)]
    let log_path = fixture.root.join("git-calls.log");
    #[cfg(unix)]
    let counting_client = {
        use std::os::unix::fs::PermissionsExt as _;
        let wrapper = fixture.root.join("git-counter.sh");
        fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec git \"$@\"\n",
                log_path.display()
            ),
        )
        .expect("write wrapper");
        let mut perms = fs::metadata(&wrapper).expect("metadata").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&wrapper, perms).expect("chmod");
        GitClient::new().with_executable(wrapper)
    };
    #[cfg(not(unix))]
    let counting_client = client.clone();

    let cancelled = AtomicBool::new(false);
    let outcome = counting_client
        .sync_existing_cancellable(remote_str, &fixture.clone, "main", &cancelled, |_| {})
        .expect("sync current");
    assert_eq!(outcome, SyncOutcome::AlreadyCurrent);

    #[cfg(unix)]
    {
        let logged = fs::read_to_string(&log_path).expect("read git log");
        let status_calls = logged
            .lines()
            .filter(|line| line.contains("status --porcelain=v2"))
            .count();
        assert_eq!(
            status_calls, 1,
            "expected 1 status scan for AlreadyCurrent, got {status_calls}:\n{logged}"
        );
        assert!(
            logged.lines().any(|line| line.starts_with("fetch ")),
            "expected fetch to run:\n{logged}"
        );
        assert!(
            !logged
                .lines()
                .any(|line| line.contains("--no-optional-locks status")),
            "pull-time pre-fetch status should refresh index stat cache when unlocked:\n{logged}"
        );
        let _ = fs::remove_file(&log_path);
    }

    // 2. Dirty checkout is skipped before invoking `fetch`.
    fs::write(fixture.clone.join("dirty.txt"), "local edit\n").expect("write dirty");
    fixture.push_new_commit();
    let dirty_outcome = counting_client
        .sync_existing_cancellable(remote_str, &fixture.clone, "main", &cancelled, |_| {})
        .expect("sync dirty");
    assert!(matches!(
        dirty_outcome,
        SyncOutcome::Skipped(CloneState {
            status: CloneStatus::Dirty,
            ..
        })
    ));
    #[cfg(unix)]
    {
        let logged = fs::read_to_string(&log_path).expect("read git log");
        assert!(
            !logged.lines().any(|line| line.starts_with("fetch ")),
            "dirty repo should skip before fetching:\n{logged}"
        );
    }
    let _ = fs::remove_file(fixture.clone.join("dirty.txt"));

    // 3. Explicit timeout still bounds `inspect changes`.
    let fast_timeout = client.clone().with_timeout(Duration::from_nanos(1));
    assert!(matches!(
        fast_timeout.inspect(&fixture.clone, "main"),
        Err(GitError::TimedOut {
            operation: "inspect changes",
            ..
        })
    ));
}

#[cfg(unix)]
#[test]
fn inspect_for_sync_uses_no_optional_locks_when_locked_and_is_cancellable() {
    use std::os::unix::fs::PermissionsExt as _;

    let fixture = Fixture::new();
    fixture.clone();
    let log_path = fixture.root.join("lock-git.log");
    let wrapper = fixture.root.join("git-lock-check.sh");
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec git \"$@\"\n",
            log_path.display()
        ),
    )
    .expect("write wrapper");
    let mut perms = fs::metadata(&wrapper).expect("metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&wrapper, perms).expect("chmod");

    let lock = fixture.clone.join(".git").join("index.lock");
    fs::write(&lock, "").expect("create lock");
    let client = GitClient::new().with_executable(wrapper);
    let cancelled = AtomicBool::new(false);
    let _ = client
        .inspect_for_sync(&fixture.clone, "main", Some(&cancelled), true)
        .expect("inspect with lock");
    let logged = fs::read_to_string(&log_path).expect("read log");
    assert!(
        logged
            .lines()
            .any(|line| line.starts_with("--no-optional-locks status")),
        "must preserve --no-optional-locks when lock exists:\n{logged}"
    );
    fs::remove_file(&lock).expect("remove lock");

    // Verify a slow `git status` is terminated promptly on cancel without a 30s default timeout.
    let slow_wrapper = fixture.root.join("git-slow-status.sh");
    fs::write(&slow_wrapper, "#!/bin/sh\nsleep 10\n").expect("write slow wrapper");
    let mut perms = fs::metadata(&slow_wrapper).expect("metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&slow_wrapper, perms).expect("chmod");
    let slow_client = GitClient::new()
        .with_executable(slow_wrapper)
        .with_termination_grace(Duration::from_millis(100));
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let trigger = cancel_flag.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        trigger.store(true, Ordering::Release);
    });
    let start = Instant::now();
    let err = slow_client
        .inspect_for_sync(&fixture.clone, "main", Some(&cancel_flag), false)
        .unwrap_err();
    assert!(
        matches!(err, GitError::Cancelled),
        "unexpected error: {err}"
    );
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "cancellation took too long: {:?}",
        start.elapsed()
    );
}

#[cfg(unix)]
#[test]
fn sync_existing_cancellable_uses_at_most_two_status_scans_on_fast_forward() {
    use std::os::unix::fs::PermissionsExt as _;

    let fixture = Fixture::new();
    fixture.clone();
    fixture.push_new_commit();
    let remote_str = fixture.remote.to_str().expect("UTF-8 test path");
    let log_path = fixture.root.join("ff-git.log");
    let wrapper = fixture.root.join("git-ff-counter.sh");
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexec git \"$@\"\n",
            log_path.display()
        ),
    )
    .expect("write wrapper");
    let mut perms = fs::metadata(&wrapper).expect("metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&wrapper, perms).expect("chmod");

    let client = GitClient::new().with_executable(wrapper);
    let outcome = client
        .sync_existing_cancellable(
            remote_str,
            &fixture.clone,
            "main",
            &AtomicBool::new(false),
            |_| {},
        )
        .expect("fast-forward");
    assert!(matches!(outcome, SyncOutcome::FastForwarded { .. }));
    let logged = fs::read_to_string(&log_path).expect("read log");
    let status_calls = logged
        .lines()
        .filter(|line| line.contains("status --porcelain=v2"))
        .count();
    assert_eq!(
        status_calls, 2,
        "expected pre-fetch + pre-merge status only (got {status_calls}):\n{logged}"
    );
}
