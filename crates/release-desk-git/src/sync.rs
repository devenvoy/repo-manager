use crate::client::GitClient;
use crate::credential::{has_embedded_credentials, validate_branch};
use crate::error::{GitError, stdout, success};
use crate::locks::detect_stale_locks;
use crate::types::{CloneState, CloneStatus, SyncOutcome};
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

impl GitClient {
    /// Clone when absent, or fetch and fast-forward a clean default-branch checkout.
    ///
    /// Dirty, detached, alternate-branch, ahead, and diverged checkouts are left untouched.
    /// The caller must supply the same default branch for a repository on each call.
    pub fn sync(
        &self,
        remote_url: &str,
        path: &Path,
        default_branch: &str,
    ) -> Result<SyncOutcome, GitError> {
        self.sync_inner(remote_url, path, default_branch, true)
    }

    /// Fetch and update an existing checkout; never create a missing checkout.
    pub fn sync_existing(
        &self,
        remote_url: &str,
        path: &Path,
        default_branch: &str,
    ) -> Result<SyncOutcome, GitError> {
        self.sync_inner(remote_url, path, default_branch, false)
    }

    /// Fetch and fast-forward an existing checkout with cancellable Git subprocesses.
    pub fn sync_existing_cancellable(
        &self,
        remote_url: &str,
        path: &Path,
        default_branch: &str,
        cancelled: &AtomicBool,
        mut progress: impl FnMut(&'static str),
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
        if !path.exists() {
            return Ok(SyncOutcome::Skipped(CloneState::new(
                CloneStatus::NotCloned,
            )));
        }

        progress("Checking local changes");
        let before = self.inspect_for_sync(path, default_branch, Some(cancelled), true)?;
        if !can_attempt_sync_fetch(&before) {
            return Ok(SyncOutcome::Skipped(before));
        }
        let origin = self.run_cancellable(
            Some(path),
            "read origin",
            ["remote", "get-url", "origin"],
            cancelled,
        )?;
        if !origin.status.success() || stdout(&origin) != remote_url {
            let mut state = before;
            state.status = CloneStatus::Error;
            state.message = Some("Clone origin does not match the expected remote".into());
            return Ok(SyncOutcome::Skipped(state));
        }

        progress("Fetching remote");
        self.run_cancellable(
            Some(path),
            "fetch",
            ["fetch", "--prune", "--progress", "origin"],
            cancelled,
        )?;
        // `fetch` only updates remote refs, never the working tree, so comparing refs avoids
        // a redundant full working-tree `git status` scan here.
        progress("Comparing revisions");
        let (state, _, _) = self.inspect_refs_only_inner(path, default_branch, Some(cancelled))?;
        if state.status == CloneStatus::Error
            && state.local_revision.is_none()
            && let Some(remote_revision) = state.remote_revision.as_ref()
        {
            if cancelled.load(Ordering::Acquire) {
                return Err(GitError::Cancelled);
            }
            let remote_ref = format!("origin/{default_branch}");
            success(
                "set up local branch",
                self.run(
                    Some(path),
                    "set up local branch",
                    [
                        "switch",
                        "-C",
                        default_branch,
                        "--track",
                        remote_ref.as_str(),
                    ],
                )?,
            )?;
            return Ok(SyncOutcome::FastForwarded {
                from: String::new(),
                to: remote_revision.clone(),
            });
        }
        match state.status {
            CloneStatus::Current => Ok(SyncOutcome::AlreadyCurrent),
            CloneStatus::Behind => {
                let from = state
                    .local_revision
                    .clone()
                    .ok_or(GitError::InvalidInput("missing local revision"))?;
                let to = state
                    .remote_revision
                    .clone()
                    .ok_or(GitError::InvalidInput("missing remote revision"))?;
                if cancelled.load(Ordering::Acquire) {
                    return Err(GitError::Cancelled);
                }
                let before_merge =
                    self.inspect_for_sync(path, default_branch, Some(cancelled), false)?;
                if before_merge.status != CloneStatus::Behind {
                    return Ok(SyncOutcome::Skipped(before_merge));
                }
                let locks = detect_stale_locks(path);
                if !locks.is_empty() {
                    let names: Vec<String> = locks
                        .iter()
                        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                        .collect();
                    return Err(GitError::Command {
                        operation: "fast-forward",
                        code: Some(1),
                        detail: Some(format!(
                            "blocked by Git lock file ({}); remove stale lock or wait for the active Git process to finish",
                            names.join(", ")
                        )),
                    });
                }
                progress("Applying fast-forward");
                let remote_ref = format!("refs/remotes/origin/{default_branch}");
                success(
                    "fast-forward",
                    self.run(
                        Some(path),
                        "fast-forward",
                        [
                            "merge",
                            "--ff-only",
                            "--no-progress",
                            "--",
                            remote_ref.as_str(),
                        ],
                    )?,
                )?;
                Ok(SyncOutcome::FastForwarded { from, to })
            }
            _ => Ok(SyncOutcome::Skipped(state)),
        }
    }

    pub(crate) fn sync_inner(
        &self,
        remote_url: &str,
        path: &Path,
        default_branch: &str,
        allow_clone: bool,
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
        if !path.exists() {
            if !allow_clone {
                return Ok(SyncOutcome::Skipped(CloneState::new(
                    CloneStatus::NotCloned,
                )));
            }
            let parent = path
                .parent()
                .ok_or(GitError::InvalidInput("clone path has no parent"))?;
            fs::create_dir_all(parent).map_err(|source| GitError::Io {
                operation: "create clone parent",
                source,
            })?;
            let output = self.run(
                None,
                "clone",
                [
                    OsStr::new("clone"),
                    OsStr::new("--branch"),
                    OsStr::new(default_branch),
                    OsStr::new("--"),
                    OsStr::new(remote_url),
                    path.as_os_str(),
                ],
            )?;
            success("clone", output)?;
            let state = self.inspect(path, default_branch)?;
            return match state.local_revision {
                Some(revision) if state.status == CloneStatus::Current => {
                    Ok(SyncOutcome::Cloned { revision })
                }
                _ => Ok(SyncOutcome::Skipped(state)),
            };
        }
        let before = self.inspect_for_sync(path, default_branch, None, true)?;
        if !can_attempt_sync_fetch(&before) {
            return Ok(SyncOutcome::Skipped(before));
        }
        let origin = self.run(Some(path), "read origin", ["remote", "get-url", "origin"])?;
        if !origin.status.success() || stdout(&origin) != remote_url {
            let mut state = before;
            state.status = CloneStatus::Error;
            state.message = Some("Clone origin does not match the expected remote".into());
            return Ok(SyncOutcome::Skipped(state));
        }
        self.fetch_origin(path)?;
        // `fetch` only updates remote refs, so avoid a redundant full working-tree `git status`.
        let (state, _, _) = self.inspect_refs_only_inner(path, default_branch, None)?;
        if state.status == CloneStatus::Error
            && state.local_revision.is_none()
            && let Some(remote_revision) = state.remote_revision.as_ref()
        {
            let remote_ref = format!("origin/{default_branch}");
            let output = self.run(
                Some(path),
                "set up local branch",
                [
                    "switch",
                    "-C",
                    default_branch,
                    "--track",
                    remote_ref.as_str(),
                ],
            )?;
            success("set up local branch", output)?;
            return Ok(SyncOutcome::FastForwarded {
                from: String::new(),
                to: remote_revision.clone(),
            });
        }
        match state.status {
            CloneStatus::Current => Ok(SyncOutcome::AlreadyCurrent),
            CloneStatus::Behind => {
                let from = state
                    .local_revision
                    .clone()
                    .ok_or(GitError::InvalidInput("missing local revision"))?;
                let to = state
                    .remote_revision
                    .clone()
                    .ok_or(GitError::InvalidInput("missing remote revision"))?;
                let before_merge = self.inspect_for_sync(path, default_branch, None, false)?;
                if before_merge.status != CloneStatus::Behind {
                    return Ok(SyncOutcome::Skipped(before_merge));
                }
                let remote_ref = format!("refs/remotes/origin/{default_branch}");
                let output = self.run(
                    Some(path),
                    "fast-forward",
                    [
                        "merge",
                        "--ff-only",
                        "--no-progress",
                        "--",
                        remote_ref.as_str(),
                    ],
                )?;
                success("fast-forward", output)?;
                Ok(SyncOutcome::FastForwarded { from, to })
            }
            _ => Ok(SyncOutcome::Skipped(state)),
        }
    }
}

pub(crate) fn can_attempt_sync_fetch(before: &CloneState) -> bool {
    matches!(before.status, CloneStatus::Current | CloneStatus::Behind)
        || (before.status == CloneStatus::Error
            && before.local_revision.is_none()
            && before.remote_revision.is_some())
}
