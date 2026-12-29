//! Repository status and guarded Git actions for a project workspace.

mod cache;
mod client;
mod destination;
mod paths;

#[cfg(test)]
mod tests;

pub(crate) use cache::record_from_status;
pub use cache::{revalidate_or_inspect_target, revalidate_or_inspect_target_with_policy};
pub use client::{
    check_for_updates, clone_selected, clone_target, clone_target_with_progress, inspect,
    inspect_refs_status, load_recent_commits, pull_existing, pull_existing_cancellable, update,
};
pub use destination::{
    classify_repo_destination, destination_allows_auto_remove, is_incomplete_clone,
    move_dir_to_trash_in, move_incomplete_dir_to_trash, remove_incomplete_checkout,
};
pub use paths::{delete_repository_checkout, repository_owner, resolve_target_path, targets};

pub use release_desk_git::{CloneState, CloneStatus, DestinationKind, GitCommit, SymlinkState};
use std::path::PathBuf;

pub use crate::workspace_sources::RepoKey;

#[derive(Clone, Debug)]
pub struct RepositoryTarget {
    pub key: RepoKey,
    pub source_index: usize,
    pub repo_index: usize,
    pub name: String,
    pub url: String,
    pub branch: String,
    pub path: PathBuf,
    /// Project folder used to recheck the path before each Git operation.
    pub project_root: PathBuf,
    /// Project-selected OS secret reference, never the secret itself.
    pub credential_ref: Option<String>,
    pub provider: String,
    pub account: String,
    pub endpoint: Option<String>,
}

/// Local state, or an actionable failure. A local inspection is not a remote check.
#[derive(Clone, Debug)]
pub struct RepositoryStatus {
    pub key: RepoKey,
    pub destination: DestinationKind,
    pub state: Result<CloneState, String>,
    pub fetched: bool,
}

/// Only a fresh remote check showing a clean, behind branch is eligible for a batch pull.
pub fn can_pull(status: &RepositoryStatus) -> bool {
    status.fetched
        && status
            .state
            .as_ref()
            .is_ok_and(|state| state.status == CloneStatus::Behind)
}
