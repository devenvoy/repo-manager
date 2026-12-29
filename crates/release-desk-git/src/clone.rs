use crate::client::GitClient;
use crate::client::kill_process_group;
use crate::credential::{has_embedded_credentials, validate_branch};
use crate::destination::{DestinationKind, classify_destination, is_dot_git_only_dir};
use crate::error::{GitError, stdout};
use crate::partial::{NEXT_PARTIAL_ID, PARTIAL_MARKER, PartialCloneGuard, format_partial_marker};
use crate::perf;
use crate::types::{CloneProgress, CloneStatus, SyncOutcome, parse_git_progress};
use std::ffi::OsStr;
use std::fs;
use std::io::Read as _;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

impl GitClient {
    /// Clone into a newly reserved sibling `.partial` directory, verify, and atomically rename.
    ///
    /// Missing and empty directories are clonable; valid existing checkouts, symlinks, and
    /// non-git directories are refused.
    pub fn clone_only(
        &self,
        remote_url: &str,
        path: &Path,
        default_branch: &str,
    ) -> Result<SyncOutcome, GitError> {
        let project_root = path
            .parent()
            .ok_or(GitError::InvalidInput("clone path has no parent"))?;
        self.clone_atomic_cancellable(
            project_root,
            remote_url,
            path,
            default_branch,
            false,
            &AtomicBool::new(false),
            |_| {},
        )
    }

    /// Atomically clone into `<name>.partial-<id>/checkout`, stream `--progress`, verify,
    /// and rename into `path`. Always cleans up `.partial` on failure, cancel, or panic.
    #[allow(clippy::too_many_arguments)]
    pub fn clone_atomic_cancellable(
        &self,
        project_root: &Path,
        remote_url: &str,
        path: &Path,
        default_branch: &str,
        replace_empty_git_repo: bool,
        cancelled: &AtomicBool,
        mut on_progress: impl FnMut(CloneProgress),
    ) -> Result<SyncOutcome, GitError> {
        validate_branch(default_branch)?;
        self.validate_credential_remote(remote_url)?;
        if remote_url.is_empty()
            || remote_url.starts_with('-')
            || remote_url.chars().any(char::is_control)
            || has_embedded_credentials(remote_url)
        {
            return Err(GitError::InvalidInput("remote URL is empty or unsafe"));
        }
        if cancelled.load(Ordering::Acquire) {
            return Err(GitError::Cancelled);
        }

        let initial_kind = classify_destination(project_root, path);
        let allow_replace_git_only = replace_empty_git_repo
            && initial_kind == DestinationKind::GitRepo
            && self
                .inspect(path, default_branch)
                .is_ok_and(|s| s.local_revision.is_none() && s.remote_revision.is_none());
        if !initial_kind.is_clonable() && !allow_replace_git_only {
            return Err(match initial_kind {
                DestinationKind::GitRepo => {
                    GitError::InvalidInput("repository destination already exists")
                }
                DestinationKind::NonGitDir => {
                    GitError::InvalidInput("non-git folder exists at destination")
                }
                DestinationKind::WrongRoot { .. } => {
                    GitError::InvalidInput("destination is inside another git repository")
                }
                DestinationKind::Symlink(_) => {
                    GitError::InvalidInput("destination is a symbolic link")
                }
                DestinationKind::Unreadable(_) => {
                    GitError::InvalidInput("destination path is unreadable or unsafe")
                }
                DestinationKind::Missing | DestinationKind::EmptyDir => unreachable!(),
            });
        }

        let parent = path
            .parent()
            .ok_or(GitError::InvalidInput("clone path has no parent"))?;
        fs::create_dir_all(parent).map_err(|source| GitError::Io {
            operation: "create clone parent",
            source,
        })?;
        let repo_file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(GitError::InvalidInput("invalid repository directory name"))?;
        let partial_id = NEXT_PARTIAL_ID.fetch_add(1, Ordering::Relaxed);
        let partial_dir = parent.join(format!(
            "{repo_file_name}.partial-{}-{partial_id}",
            std::process::id()
        ));
        fs::create_dir(&partial_dir).map_err(|source| GitError::Io {
            operation: "create partial clone directory",
            source,
        })?;
        let mut guard = PartialCloneGuard::new(partial_dir.clone());
        let created_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let marker_body = format_partial_marker(std::process::id(), created_secs);
        fs::write(partial_dir.join(PARTIAL_MARKER), marker_body).map_err(|source| {
            GitError::Io {
                operation: "write partial clone marker",
                source,
            }
        })?;
        let checkout_dir = partial_dir.join("checkout");

        let mut result = self.run_clone_with_progress(
            [
                OsStr::new("clone"),
                OsStr::new("--progress"),
                OsStr::new("--branch"),
                OsStr::new(default_branch),
                OsStr::new("--"),
                OsStr::new(remote_url),
                checkout_dir.as_os_str(),
            ],
            cancelled,
            &mut on_progress,
        );
        if matches!(&result, Err(GitError::Command { .. })) && !cancelled.load(Ordering::Acquire) {
            let _ = fs::remove_dir_all(&checkout_dir);
            result = self.run_clone_with_progress(
                [
                    OsStr::new("clone"),
                    OsStr::new("--progress"),
                    OsStr::new("--"),
                    OsStr::new(remote_url),
                    checkout_dir.as_os_str(),
                ],
                cancelled,
                &mut on_progress,
            );
        }
        result?;

        if cancelled.load(Ordering::Acquire) {
            return Err(GitError::Cancelled);
        }

        let detected_branch = self
            .run(
                Some(&checkout_dir),
                "read branch",
                ["symbolic-ref", "--quiet", "--short", "HEAD"],
            )
            .ok()
            .and_then(|out| out.status.success().then(|| stdout(&out)))
            .unwrap_or_else(|| default_branch.to_string());
        let state = self.inspect(&checkout_dir, &detected_branch)?;
        let outcome = match state.local_revision.clone() {
            Some(revision)
                if matches!(
                    state.status,
                    CloneStatus::Current | CloneStatus::OtherBranch
                ) =>
            {
                SyncOutcome::Cloned { revision }
            }
            None if state.status == CloneStatus::Current => SyncOutcome::Cloned {
                revision: String::new(),
            },
            _ => return Ok(SyncOutcome::Skipped(state)),
        };

        let final_kind = classify_destination(project_root, path);
        if final_kind == DestinationKind::EmptyDir {
            fs::remove_dir(path).map_err(|source| GitError::Io {
                operation: "remove empty destination directory",
                source,
            })?;
        } else if allow_replace_git_only
            && final_kind == DestinationKind::GitRepo
            && is_dot_git_only_dir(path)
        {
            let still_empty = self
                .inspect(path, default_branch)
                .is_ok_and(|s| s.local_revision.is_none() && s.remote_revision.is_none());
            if !still_empty {
                return Err(GitError::InvalidInput(
                    "repository destination changed during clone",
                ));
            }
            fs::remove_dir_all(path).map_err(|source| GitError::Io {
                operation: "remove incomplete git directory",
                source,
            })?;
        } else if final_kind != DestinationKind::Missing {
            return Err(GitError::InvalidInput(
                "repository destination became occupied during clone",
            ));
        }

        fs::rename(&checkout_dir, path).map_err(|source| GitError::Io {
            operation: "finalize cloned repository",
            source,
        })?;
        let _ = fs::remove_dir_all(&partial_dir);
        guard.disarm();
        Ok(outcome)
    }

    fn run_clone_with_progress<I, S>(
        &self,
        args: I,
        cancelled: &AtomicBool,
        on_progress: &mut impl FnMut(CloneProgress),
    ) -> Result<(), GitError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        if cancelled.load(Ordering::Acquire) {
            return Err(GitError::Cancelled);
        }
        let (hard_timeout, stall_timeout) = self.effective_limits("clone");
        let start = Instant::now();
        let last_activity_ms = Arc::new(std::sync::atomic::AtomicU64::new(0));
        perf::record_spawn();
        let mut child = self
            .command(None, "clone", args)?
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|source| GitError::Io {
                operation: "clone",
                source,
            })?;
        let stderr = child.stderr.take();
        let (tx, rx) = std::sync::mpsc::channel::<CloneProgress>();
        let activity_err = last_activity_ms.clone();
        let reader_handle = stderr.map(|mut pipe| {
            std::thread::spawn(move || {
                let mut buf = [0u8; 512];
                let mut pending = String::new();
                while let Ok(n) = pipe.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    activity_err.store(start.elapsed().as_millis() as u64, Ordering::Release);
                    let chunk = String::from_utf8_lossy(&buf[..n]);
                    pending.push_str(&chunk);
                    while let Some(pos) = pending.find(['\r', '\n']) {
                        let line = pending[..pos].to_string();
                        pending.drain(..=pos);
                        if let Some(progress) = parse_git_progress(&line) {
                            let _ = tx.send(progress);
                        }
                    }
                }
                if let Some(progress) = parse_git_progress(&pending) {
                    let _ = tx.send(progress);
                }
            })
        });

        loop {
            while let Ok(p) = rx.try_recv() {
                on_progress(p);
            }
            if cancelled.load(Ordering::Acquire) {
                kill_process_group(&mut child, self.termination_grace);
                if let Some(h) = reader_handle {
                    let _ = h.join();
                }
                return Err(GitError::Cancelled);
            }
            let elapsed = start.elapsed();
            let idle = elapsed.saturating_sub(Duration::from_millis(
                last_activity_ms.load(Ordering::Acquire),
            ));
            let stalled = stall_timeout.is_some_and(|st| idle >= st);
            let timed_out = hard_timeout.is_some_and(|ht| elapsed >= ht);
            if timed_out || stalled {
                kill_process_group(&mut child, self.termination_grace);
                if let Some(h) = reader_handle {
                    let _ = h.join();
                }
                return Err(GitError::TimedOut {
                    operation: "clone",
                    timeout: if stalled {
                        stall_timeout.or(hard_timeout).unwrap_or(Duration::ZERO)
                    } else {
                        hard_timeout.unwrap_or(Duration::ZERO)
                    },
                });
            }
            if let Some(status) = child.try_wait().map_err(|source| GitError::Io {
                operation: "clone",
                source,
            })? {
                if let Some(h) = reader_handle {
                    let _ = h.join();
                }
                while let Ok(p) = rx.try_recv() {
                    on_progress(p);
                }
                if cancelled.load(Ordering::Acquire) {
                    return Err(GitError::Cancelled);
                }
                if status.success() {
                    return Ok(());
                }
                return Err(GitError::Command {
                    operation: "clone",
                    code: status.code(),
                    detail: None,
                });
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}
