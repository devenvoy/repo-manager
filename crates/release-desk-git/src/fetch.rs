use crate::client::GitClient;
use crate::credential::validate_branch;
use crate::destination::{classify_path, destination_error_state};
use crate::error::{GitError, stdout, success};
use crate::perf;
use crate::types::{CloneState, CloneStatus};
use std::path::Path;

impl GitClient {
    /// Fetch `origin` while leaving the working tree unchanged.
    pub fn fetch(&self, path: &Path) -> Result<(), GitError> {
        if self.credential.is_some() {
            return Err(GitError::InvalidInput(
                "credentialed fetch requires remote verification",
            ));
        }
        self.fetch_origin(path)
    }

    pub(crate) fn fetch_origin(&self, path: &Path) -> Result<(), GitError> {
        let output = self.run(
            Some(path),
            "fetch",
            ["fetch", "--prune", "--progress", "origin"],
        )?;
        success("fetch", output).map(|_| ())
    }

    /// Fetch only after verifying that this directory is the expected checkout.
    /// Runs zero pre-fetch `inspect()` subprocesses and 1 post-fetch porcelain-v2 status check
    /// (plus `remote get-url origin` + `fetch`), avoiding redundant untracked worktree scans.
    pub fn fetch_verified(
        &self,
        remote_url: &str,
        path: &Path,
        default_branch: &str,
    ) -> Result<CloneState, GitError> {
        let total_t = perf::start();
        let sub_before = perf::reset_subprocess_counter();
        let mut timings = perf::FetchTimings::default();
        validate_branch(default_branch)?;
        self.validate_credential_remote(remote_url)?;
        if let Some(early) = destination_error_state(classify_path(path)) {
            if total_t.is_some() {
                timings.total_ns = perf::elapsed_ns(total_t);
                let (subs, sub_ns) = perf::subprocess_delta(sub_before);
                timings.subprocesses = subs;
                timings.subprocess_ns = sub_ns;
                perf::store_fetch(timings);
            }
            return Ok(early);
        }
        let t = perf::start();
        let origin = self.run(Some(path), "read origin", ["remote", "get-url", "origin"])?;
        timings.origin_verify_ns = perf::elapsed_ns(t);
        if !origin.status.success() || stdout(&origin) != remote_url {
            let mut rejected = CloneState::new(CloneStatus::Error);
            rejected.message = Some("Clone origin does not match the expected remote".into());
            if total_t.is_some() {
                timings.total_ns = perf::elapsed_ns(total_t);
                let (subs, sub_ns) = perf::subprocess_delta(sub_before);
                timings.subprocesses = subs;
                timings.subprocess_ns = sub_ns;
                perf::store_fetch(timings);
            }
            return Ok(rejected);
        }
        let t = perf::start();
        self.fetch_origin(path)?;
        timings.fetch_origin_ns = perf::elapsed_ns(t);
        let t = perf::start();
        let result = self
            .inspect_porcelain_v2_inner(path, default_branch, false, true, None, false)
            .map(|(state, _, _, _)| state);
        timings.post_inspect_ns = perf::elapsed_ns(t);
        if total_t.is_some() {
            timings.total_ns = perf::elapsed_ns(total_t);
            let (subs, sub_ns) = perf::subprocess_delta(sub_before);
            timings.subprocesses = subs;
            timings.subprocess_ns = sub_ns;
            perf::store_fetch(timings);
        }
        result
    }
}
