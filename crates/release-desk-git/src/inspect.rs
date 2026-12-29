use crate::client::GitClient;
use crate::credential::validate_branch;
use crate::destination::{DestinationKind, classify_path, destination_error_state};
use crate::error::{GitError, command_error, stdout};
use crate::fingerprint;
use crate::locks::detect_stale_locks;
use crate::perf;
use crate::porcelain::PorcelainV2Summary;
use crate::types::{CloneState, CloneStatus, GitCommit};
use std::path::Path;
use std::sync::atomic::AtomicBool;

impl GitClient {
    /// Inspect a clone without fetching or changing its working tree.
    pub fn inspect(&self, path: &Path, default_branch: &str) -> Result<CloneState, GitError> {
        let total_t = perf::start();
        let sub_before = perf::reset_subprocess_counter();
        let mut timings = perf::InspectTimings::default();
        let outcome =
            self.inspect_porcelain_v2_inner(path, default_branch, true, true, None, false);
        if total_t.is_some() {
            timings.total_ns = perf::elapsed_ns(total_t);
            let (subs, sub_ns) = perf::subprocess_delta(sub_before);
            timings.subprocesses = subs;
            timings.subprocess_ns = sub_ns;
            perf::store_inspect(timings);
        }
        outcome.map(|(state, _, _, _)| state)
    }

    pub(crate) fn inspect_for_sync(
        &self,
        path: &Path,
        default_branch: &str,
        cancelled: Option<&AtomicBool>,
        allow_index_refresh: bool,
    ) -> Result<CloneState, GitError> {
        let refresh = allow_index_refresh && detect_stale_locks(path).is_empty();
        self.inspect_porcelain_v2_inner(path, default_branch, true, true, cancelled, refresh)
            .map(|(state, _, _, _)| state)
    }

    /// Inspect ref status (`HEAD`, branch, `origin/<default_branch>`, ahead/behind) AND tracked
    /// dirty state in a SINGLE `git --no-optional-locks status --porcelain=v2 --branch -uno`
    /// subprocess whenever `branch.upstream` matches `origin/<default_branch>` and commits match.
    /// Falls back cleanly to `rev-parse` + `rev-list` when upstream differs or is unset.
    pub fn inspect_refs_and_dirty_uno(
        &self,
        path: &Path,
        default_branch: &str,
    ) -> Result<(CloneState, Option<u32>, Option<u32>, bool), GitError> {
        self.inspect_porcelain_v2_inner(path, default_branch, false, false, None, false)
    }

    pub(crate) fn inspect_porcelain_v2_inner(
        &self,
        path: &Path,
        default_branch: &str,
        include_untracked: bool,
        dirty_sets_status: bool,
        cancelled: Option<&AtomicBool>,
        allow_index_refresh: bool,
    ) -> Result<(CloneState, Option<u32>, Option<u32>, bool), GitError> {
        validate_branch(default_branch)?;
        let kind = classify_path(path);
        if let Some(early) = destination_error_state(kind) {
            return Ok((early, None, None, false));
        }

        let untracked_flag = if include_untracked {
            "--untracked-files=normal"
        } else {
            "-uno"
        };
        let status_out = if allow_index_refresh {
            self.run_inspect_status(
                path,
                ["status", "--porcelain=v2", "--branch", untracked_flag],
                cancelled,
            )?
        } else {
            self.run_inspect_status(
                path,
                [
                    "--no-optional-locks",
                    "status",
                    "--porcelain=v2",
                    "--branch",
                    untracked_flag,
                ],
                cancelled,
            )?
        };
        if !status_out.status.success() {
            return Err(command_error("inspect changes", &status_out));
        }
        let summary = PorcelainV2Summary::parse(&String::from_utf8_lossy(&status_out.stdout));
        let mut state = CloneState::new(CloneStatus::Error);
        state.local_revision = summary.head_sha.clone();
        state.branch = summary.branch.clone();
        let is_dirty = if include_untracked {
            summary.dirty_any
        } else {
            summary.dirty_tracked
        };

        let expected_upstream = format!("origin/{default_branch}");
        if !summary.detached
            && (!dirty_sets_status || !is_dirty)
            && state.branch.as_deref() == Some(default_branch)
            && summary.upstream.as_deref() == Some(expected_upstream.as_str())
            && let Some((ahead, behind)) = summary.ab
            && ahead == 0
            && behind == 0
            && state.local_revision.is_some()
        {
            state.remote_revision = state.local_revision.clone();
            state.status = CloneStatus::Current;
            return Ok((state, Some(0), Some(0), is_dirty));
        }

        let remote_ref = format!("refs/remotes/origin/{default_branch}");
        let remote = self.run(
            Some(path),
            "read remote revision",
            ["rev-parse", "--verify", remote_ref.as_str()],
        )?;
        if remote.status.success() {
            state.remote_revision = Some(stdout(&remote));
        }

        let counts = match (&state.local_revision, &state.remote_revision) {
            (Some(local), Some(remote_sha)) => {
                if !summary.detached
                    && state.branch.as_deref() == Some(default_branch)
                    && summary.upstream.as_deref() == Some(expected_upstream.as_str())
                    && let Some(ab) = summary.ab
                {
                    Some(ab)
                } else if local == remote_sha {
                    Some((0, 0))
                } else {
                    Some(self.ahead_behind_counts(path, local, remote_sha)?)
                }
            }
            _ => None,
        };
        let ahead_opt = counts.map(|(a, _)| a);
        let behind_opt = counts.map(|(_, b)| b);

        if summary.detached {
            state.status = CloneStatus::Detached;
            return Ok((state, ahead_opt, behind_opt, is_dirty));
        }
        if dirty_sets_status && is_dirty {
            state.status = CloneStatus::Dirty;
            let orig_head_present = fingerprint::resolve_git_dirs(path)
                .is_some_and(|(gitdir, _)| gitdir.join("ORIG_HEAD").exists());
            state.message = Some(summary.dirty_detail_message(orig_head_present));
            return Ok((state, ahead_opt, behind_opt, true));
        }
        if state.branch.as_deref() != Some(default_branch) {
            state.status = CloneStatus::OtherBranch;
            return Ok((state, ahead_opt, behind_opt, is_dirty));
        }

        let Some((ahead, behind)) = counts else {
            if state.local_revision.is_none() && state.remote_revision.is_none() {
                state.status = CloneStatus::Current;
                state.message = Some("This local copy has no commits. Check for updates to see whether the online repository has a first commit.".into());
            } else if state.local_revision.is_none() {
                state.message = Some("The local copy has no commits, but the online repository does. Use Fix local copy to restore it.".into());
            } else {
                state.message = Some(format!(
                    "The online branch {default_branch} is unavailable. Refresh this source or check its default branch."
                ));
            }
            return Ok((state, None, None, is_dirty));
        };

        state.status = match (ahead > 0, behind > 0) {
            (false, false) => CloneStatus::Current,
            (false, true) => CloneStatus::Behind,
            (true, false) => CloneStatus::Ahead,
            (true, true) => CloneStatus::Diverged,
        };
        Ok((state, Some(ahead), Some(behind), is_dirty))
    }

    /// Inspect only ref state (`HEAD`, default branch, `origin/<branch>`, and `ahead`/`behind`
    /// commit counts via 1 `rev-list --left-right --count`) without running `git status`.
    pub fn inspect_refs_only(
        &self,
        path: &Path,
        default_branch: &str,
    ) -> Result<(CloneState, Option<u32>, Option<u32>), GitError> {
        self.inspect_refs_only_inner(path, default_branch, None)
    }

    pub(crate) fn inspect_refs_only_inner(
        &self,
        path: &Path,
        default_branch: &str,
        cancelled: Option<&AtomicBool>,
    ) -> Result<(CloneState, Option<u32>, Option<u32>), GitError> {
        validate_branch(default_branch)?;
        let kind = classify_path(path);
        let mut state = CloneState::new(CloneStatus::Error);
        match kind {
            DestinationKind::Missing => {
                return Ok((CloneState::new(CloneStatus::NotCloned), None, None));
            }
            DestinationKind::EmptyDir => {
                state.message = Some("Empty directory at repository destination".into());
                return Ok((state, None, None));
            }
            DestinationKind::NonGitDir => {
                state.message = Some("Path is not a Git working tree".into());
                return Ok((state, None, None));
            }
            DestinationKind::WrongRoot { .. } => {
                state.message = Some("Path is inside another Git working tree".into());
                return Ok((state, None, None));
            }
            DestinationKind::Symlink(_) => {
                state.message = Some("Repository path is a symbolic link".into());
                return Ok((state, None, None));
            }
            DestinationKind::Unreadable(error) => {
                state.message = Some(error);
                return Ok((state, None, None));
            }
            DestinationKind::GitRepo => {}
        }

        let head = self.run_maybe_cancellable(
            Some(path),
            "read HEAD",
            ["rev-parse", "--verify", "HEAD"],
            cancelled,
        )?;
        if head.status.success() {
            state.local_revision = Some(stdout(&head));
        }
        let remote_ref = format!("refs/remotes/origin/{default_branch}");
        let remote = self.run_maybe_cancellable(
            Some(path),
            "read remote revision",
            ["rev-parse", "--verify", remote_ref.as_str()],
            cancelled,
        )?;
        if remote.status.success() {
            state.remote_revision = Some(stdout(&remote));
        }
        let branch = self.run_maybe_cancellable(
            Some(path),
            "read branch",
            ["symbolic-ref", "--quiet", "--short", "HEAD"],
            cancelled,
        )?;
        if !branch.status.success() {
            state.status = CloneStatus::Detached;
            return Ok((state, None, None));
        }
        state.branch = Some(stdout(&branch));
        if state.branch.as_deref() != Some(default_branch) {
            state.status = CloneStatus::OtherBranch;
            return Ok((state, None, None));
        }
        let (Some(local), Some(remote_sha)) = (&state.local_revision, &state.remote_revision)
        else {
            if state.local_revision.is_none() && state.remote_revision.is_none() {
                state.status = CloneStatus::Current;
                state.message = Some("This local copy has no commits.".into());
            } else {
                state.message = Some(format!(
                    "The online branch {default_branch} is unavailable locally."
                ));
            }
            return Ok((state, None, None));
        };
        if local == remote_sha {
            state.status = CloneStatus::Current;
            return Ok((state, Some(0), Some(0)));
        }
        let (ahead, behind) = self.ahead_behind_counts_inner(path, local, remote_sha, cancelled)?;
        state.status = match (ahead > 0, behind > 0) {
            (false, false) => CloneStatus::Current,
            (false, true) => CloneStatus::Behind,
            (true, false) => CloneStatus::Ahead,
            (true, true) => CloneStatus::Diverged,
        };
        Ok((state, Some(ahead), Some(behind)))
    }

    /// Compute `(ahead, behind)` commit counts between `local` and `remote` in ONE subprocess.
    pub fn ahead_behind_counts(
        &self,
        path: &Path,
        local: &str,
        remote: &str,
    ) -> Result<(u32, u32), GitError> {
        self.ahead_behind_counts_inner(path, local, remote, None)
    }

    pub(crate) fn ahead_behind_counts_inner(
        &self,
        path: &Path,
        local: &str,
        remote: &str,
        cancelled: Option<&AtomicBool>,
    ) -> Result<(u32, u32), GitError> {
        let range = format!("{local}...{remote}");
        let out = self.run_maybe_cancellable(
            Some(path),
            "compare revisions",
            ["rev-list", "--left-right", "--count", range.as_str()],
            cancelled,
        )?;
        if !out.status.success() {
            return Err(command_error("compare revisions", &out));
        }
        let text = stdout(&out);
        let mut parts = text.split_whitespace();
        let ahead = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let behind = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        Ok((ahead, behind))
    }

    /// Cheap lock-free tracked dirty check (`git --no-optional-locks status --porcelain=v1 -uno`).
    pub fn inspect_tracked_dirty(&self, path: &Path) -> Result<bool, GitError> {
        let out = self.run(
            Some(path),
            "inspect changes",
            ["--no-optional-locks", "status", "--porcelain=v1", "-uno"],
        )?;
        if !out.status.success() {
            return Err(command_error("inspect changes", &out));
        }
        Ok(!out.stdout.is_empty())
    }

    /// Full untracked-file check using `--no-optional-locks` (for selected repo / on demand).
    pub fn inspect_untracked_present(&self, path: &Path) -> Result<bool, GitError> {
        let out = self.run(
            Some(path),
            "inspect changes",
            [
                "--no-optional-locks",
                "status",
                "--porcelain=v1",
                "--untracked-files=normal",
            ],
        )?;
        if !out.status.success() {
            return Err(command_error("inspect changes", &out));
        }
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .any(|l| l.starts_with("??")))
    }

    /// Lightweight network probe (`git ls-remote`) returning the remote branch head SHA
    /// without downloading any objects or touching the local repo.
    pub fn probe_remote_branch_sha(
        &self,
        remote_url: &str,
        default_branch: &str,
    ) -> Result<Option<String>, GitError> {
        validate_branch(default_branch)?;
        self.validate_credential_remote(remote_url)?;
        let ref_spec = format!("refs/heads/{default_branch}");
        let out = self.run(
            None,
            "query remote branch",
            ["ls-remote", remote_url, ref_spec.as_str()],
        )?;
        if !out.status.success() {
            return Err(command_error("query remote branch", &out));
        }
        let sha = stdout(&out)
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().next())
            .filter(|s| s.len() >= 7 && s.chars().all(|c| c.is_ascii_hexdigit()))
            .map(ToString::to_string);
        Ok(sha)
    }

    /// Refresh cached stat info in `.git/index` at low I/O priority ONLY if no `index.lock` exists.
    /// Returns `Ok(true)` if refreshed, `Ok(false)` if locked by another process.
    pub fn refresh_index_if_unlocked(&self, path: &Path) -> Result<bool, GitError> {
        let Some((gitdir, _)) = fingerprint::resolve_git_dirs(path) else {
            return Ok(false);
        };
        if gitdir.join("index.lock").exists() {
            return Ok(false);
        }
        let client = self.clone().with_low_io_priority(true);
        let output = client.run(
            Some(path),
            "refresh index",
            ["update-index", "-q", "--refresh"],
        )?;
        // exit code 1 means files differ (modified), which still refreshes stat metadata cleanly.
        if output.status.success() || output.status.code() == Some(1) {
            Ok(true)
        } else {
            Err(command_error("refresh index", &output))
        }
    }

    /// Read recent commits from a local clone.
    pub fn recent_commits(&self, path: &Path, count: usize) -> Result<Vec<GitCommit>, GitError> {
        if !path.exists() {
            return Ok(Vec::new());
        }
        let count_arg = format!("-{}", count.clamp(1, 100));
        let output = self.run(
            Some(path),
            "read commit log",
            ["log", &count_arg, "--format=%H%x1f%h%x1f%an%x1f%cr%x1f%s"],
        )?;
        if !output.status.success() {
            return Ok(Vec::new());
        }
        let out = stdout(&output);
        let commits = out
            .lines()
            .filter_map(|line| {
                let parts: Vec<&str> = line.split('\x1f').collect();
                if parts.len() >= 5 {
                    Some(GitCommit {
                        hash: parts[0].to_string(),
                        short_hash: parts[1].to_string(),
                        author_name: parts[2].to_string(),
                        date: parts[3].to_string(),
                        message: parts[4].to_string(),
                    })
                } else {
                    None
                }
            })
            .collect();
        Ok(commits)
    }
}
