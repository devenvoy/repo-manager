//! System Git adapter for inspecting and updating managed repository clones.

pub mod adapter;
pub mod client;
pub mod clone;
pub mod credential;
pub mod destination;
pub mod error;
pub mod fetch;
pub mod fingerprint;
pub mod inspect;
pub mod locks;
pub mod partial;
pub mod perf;
pub mod porcelain;
pub mod sync;
pub mod types;

pub use adapter::SystemGitPort;
pub use client::GitClient;
pub use credential::GitCredentialContext;
pub use destination::{
    DestinationKind, SymlinkState, classify_destination, classify_path, has_partial_marker,
    is_dot_git_only_dir, list_directory_preview, path_looks_like_direct_git_repo,
};
pub use error::{GitError, redact_url_credentials};
pub use fingerprint::{FileStamp, RepoFingerprint};
pub use locks::{detect_stale_locks, remove_stale_locks_explicit};
pub use partial::{
    cleanup_stale_partial_clones, cleanup_stale_partial_clones_with_policy, format_partial_marker,
    is_pid_alive,
};
pub use types::{
    CloneProgress, CloneState, CloneStatus, GitCommit, SyncOutcome, parse_git_progress,
};

#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::PathBuf;
use std::time::Duration;

pub const DEFAULT_LOCAL_GIT_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_NETWORK_GIT_TIMEOUT: Duration = Duration::from_secs(180);
pub const DEFAULT_NETWORK_STALL_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_NETWORK_MAX_TIMEOUT: Duration = Duration::from_secs(1800);
pub const DEFAULT_TERMINATION_GRACE: Duration = Duration::from_millis(3500);
pub const DEFAULT_STALE_PARTIAL_MIN_AGE: Duration = Duration::from_secs(300);

#[cfg(test)]
pub(crate) fn tests_fixture_temp_dir(tag: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("release-desk-git-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[cfg(test)]
mod tests;
