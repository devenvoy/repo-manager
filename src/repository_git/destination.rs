use crate::repository_git::RepositoryStatus;
use crate::repository_git::paths::{
    delete_repository_checkout, repository_owner, resolve_target_path, safe_component,
    safe_namespace, validate_target_path,
};
use crate::workspace_sources::{SourceRepository, WorkspaceSource};
use release_desk_git::{CloneStatus, DestinationKind, classify_destination};
use std::path::{Path, PathBuf};

/// Classify a repository destination using the single source-of-truth classifier.
pub fn classify_repo_destination(
    project_directory: &Path,
    disk_layout: release_desk_core::project::DiskLayout,
    source: &WorkspaceSource,
    repo: &SourceRepository,
) -> DestinationKind {
    crate::modules::repo_cache::record_project_fs_access();
    let owner = repository_owner(source, repo);
    if !safe_namespace(owner) || !safe_component(&repo.name) {
        return DestinationKind::Unreadable("Invalid repository path".into());
    }
    let path = resolve_target_path(project_directory, disk_layout, owner, &repo.name);
    classify_destination(project_directory, &path)
}

/// True when a destination holds a leftover/incomplete directory eligible for repair or removal
/// (`EmptyDir`, `NonGitDir`, or empty `.git`-only repo; excludes `WrongRoot` and `Symlink`).
pub fn is_incomplete_clone(status: &RepositoryStatus) -> bool {
    matches!(
        status.destination,
        DestinationKind::EmptyDir | DestinationKind::NonGitDir
    ) || (status.destination == DestinationKind::GitRepo
        && status.state.as_ref().is_ok_and(|s| {
            s.status == CloneStatus::Error
                && s.local_revision.is_none()
                && s.remote_revision.is_none()
        }))
}

/// True only when an incomplete destination can be removed automatically without losing user files:
/// an empty directory, a directory containing only `.git` (no worktree files), or a partial-marked dir.
pub fn destination_allows_auto_remove(project_root: &Path, path: &Path) -> bool {
    if validate_target_path(project_root, path).is_err() {
        return false;
    }
    match classify_destination(project_root, path) {
        DestinationKind::EmptyDir => true,
        DestinationKind::GitRepo | DestinationKind::NonGitDir => {
            release_desk_git::is_dot_git_only_dir(path)
                || release_desk_git::has_partial_marker(path)
        }
        _ => release_desk_git::has_partial_marker(path),
    }
}

/// Remove ONLY safe automatic leftovers (`EmptyDir`, `.git`-only dir, or partial-marked dir).
/// Non-git directories with user content are never deleted automatically.
pub fn remove_incomplete_checkout(project_root: &Path, path: &Path) -> Result<(), String> {
    match classify_destination(project_root, path) {
        DestinationKind::Missing => Ok(()),
        DestinationKind::WrongRoot { .. } | DestinationKind::Symlink(_) => Err(
            "Cannot remove a directory inside another Git repository or a symbolic link.".into(),
        ),
        DestinationKind::Unreadable(error) => Err(error),
        DestinationKind::EmptyDir => {
            validate_target_path(project_root, path)?;
            std::fs::remove_dir(path)
                .map_err(|error| format!("Could not remove empty directory: {error}"))
        }
        DestinationKind::GitRepo | DestinationKind::NonGitDir
            if release_desk_git::is_dot_git_only_dir(path) =>
        {
            delete_repository_checkout(project_root, path)
        }
        _ if release_desk_git::has_partial_marker(path) => {
            delete_repository_checkout(project_root, path)
        }
        DestinationKind::NonGitDir | DestinationKind::GitRepo => Err(
            "Folder contains non-Git or worktree files and requires explicit confirmation to move to Trash."
                .into(),
        ),
    }
}

/// Move a verified project subdirectory to the macOS Trash (or `trash_dir` when specified for tests).
pub fn move_incomplete_dir_to_trash(project_root: &Path, path: &Path) -> Result<(), String> {
    move_dir_to_trash_in(project_root, path, None)
}

pub fn move_dir_to_trash_in(
    project_root: &Path,
    path: &Path,
    trash_dir: Option<&Path>,
) -> Result<(), String> {
    validate_target_path(project_root, path)?;
    match classify_destination(project_root, path) {
        DestinationKind::Missing => return Ok(()),
        DestinationKind::WrongRoot { .. } | DestinationKind::Symlink(_) => {
            return Err(
                "Refusing to Trash a symbolic link or directory inside another Git repository."
                    .into(),
            );
        }
        DestinationKind::Unreadable(error) => return Err(error),
        _ => {}
    }
    let root_canon = project_root
        .canonicalize()
        .map_err(|error| format!("Cannot resolve project directory: {error}"))?;
    let target_canon = path
        .canonicalize()
        .map_err(|error| format!("Cannot resolve repository directory: {error}"))?;
    if target_canon == root_canon || !target_canon.starts_with(&root_canon) {
        return Err("Target directory must stay strictly inside the project folder.".into());
    }

    if let Some(custom_trash) = trash_dir {
        std::fs::create_dir_all(custom_trash)
            .map_err(|error| format!("Cannot prepare Trash folder: {error}"))?;
        let base_name = target_canon
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "removed-folder".to_string());
        let mut dest = custom_trash.join(&base_name);
        let mut suffix = 1usize;
        while dest.exists() {
            dest = custom_trash.join(format!("{base_name}-{suffix}"));
            suffix += 1;
        }
        return std::fs::rename(&target_canon, &dest)
            .map_err(|error| format!("Could not move folder to Trash: {error}"));
    }

    #[cfg(target_os = "macos")]
    {
        if Path::new("/usr/bin/trash").exists() {
            let output = std::process::Command::new("/usr/bin/trash")
                .arg(&target_canon)
                .output()
                .map_err(|error| format!("Could not run macOS Trash utility: {error}"))?;
            if output.status.success() {
                return Ok(());
            }
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() {
                "Could not move folder to macOS Trash.".into()
            } else {
                format!("Could not move folder to macOS Trash: {stderr}")
            });
        }
    }

    let home = std::env::var_os("HOME").ok_or("Cannot locate user Trash directory")?;
    let fallback_trash = PathBuf::from(home).join(".Trash");
    move_dir_to_trash_in(project_root, path, Some(&fallback_trash))
}
