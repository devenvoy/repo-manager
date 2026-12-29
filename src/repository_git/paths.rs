use crate::repository_git::RepositoryTarget;
use crate::workspace::WorkspaceProject;
use std::path::{Component, Path, PathBuf};

pub(crate) fn safe_component(value: &str) -> bool {
    let mut components = Path::new(value).components();
    !value.contains('\\')
        && matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
}

/// Namespace returned by the provider for this repository.
pub fn repository_owner<'a>(
    source: &'a crate::workspace_sources::WorkspaceSource,
    repo: &'a crate::workspace_sources::SourceRepository,
) -> &'a str {
    repo.full_name
        .rsplit_once('/')
        .map_or(source.handle.as_str(), |(owner, _)| owner)
}

pub(crate) fn safe_namespace(value: &str) -> bool {
    !value.is_empty() && value.split('/').all(safe_component)
}

/// Resolve the on-disk location of a repository, respecting existing local repositories
/// whether they are at the root project directory, directly in the project directory,
/// or organized in a grouped subdirectory. Falls back to the project's disk layout.
pub fn resolve_target_path(
    project_root: &Path,
    disk_layout: release_desk_core::project::DiskLayout,
    owner: &str,
    repo_name: &str,
) -> PathBuf {
    if repo_name
        == project_root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
        && project_root.join(".git").exists()
    {
        return project_root.to_path_buf();
    }
    let direct = project_root.join(repo_name);
    if direct.join(".git").exists() {
        return direct;
    }
    let grouped = project_root.join(owner).join(repo_name);
    if grouped.join(".git").exists() {
        return grouped;
    }
    disk_layout.compute_clone_path(project_root, owner, repo_name)
}

/// Resolve selected repositories, deduplicating by [`RepoKey`] and rejecting unsafe paths.
pub fn targets(project: &WorkspaceProject) -> Result<Vec<RepositoryTarget>, String> {
    let mut result = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();
    let mut destinations = std::collections::HashSet::new();
    for (source_index, source) in project.sources.iter().enumerate() {
        for (repo_index, repo) in source
            .repositories
            .iter()
            .enumerate()
            .filter(|(_, r)| r.selected)
        {
            let key = project.repo_key(source, repo);
            if !seen_keys.insert(key.clone()) {
                return Err(format!(
                    "Repository {}/{} on {} is selected in more than one source.",
                    key.owner, key.name, key.host
                ));
            }
            let owner = repository_owner(source, repo);
            if !safe_namespace(owner) || !safe_component(&repo.name) {
                return Err(format!("Invalid repository path for {}", repo.name));
            }
            let path =
                resolve_target_path(&project.directory, project.disk_layout, owner, &repo.name);
            if !destinations.insert(path.clone()) {
                return Err(format!("More than one repository uses {}", path.display()));
            }
            validate_target_path(&project.directory, &path)?;
            result.push(RepositoryTarget {
                key,
                source_index,
                repo_index,
                name: repo.name.clone(),
                url: repo.clone_url.clone(),
                branch: repo.default_branch.clone(),
                path,
                project_root: project.directory.clone(),
                credential_ref: (source.provider == project.provider.as_str())
                    .then(|| project.credential_ref.clone())
                    .flatten(),
                provider: source.provider.clone(),
                account: project.account.clone(),
                endpoint: project.custom_host.clone(),
            });
        }
    }
    Ok(result)
}

/// Recheck each project-relative path component before using a previously resolved target.
pub(crate) fn validate_target_path(root: &Path, path: &Path) -> Result<(), String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| "Repository path is outside the project folder".to_string())?;
    let mut current = root.to_path_buf();
    for part in relative.components() {
        if !matches!(part, Component::Normal(_)) {
            return Err("Invalid repository path".into());
        }
        current.push(part.as_os_str());
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(format!(
                    "Repository path contains a symbolic link: {}",
                    current.display()
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Cannot inspect repository path {}: {error}",
                    current.display()
                ));
            }
        }
    }
    Ok(())
}

/// Delete one repository checkout after verifying that it is a real directory
/// strictly beneath the project root. The project root itself is never removed.
pub fn delete_repository_checkout(project_root: &Path, path: &Path) -> Result<(), String> {
    validate_target_path(project_root, path)?;
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Cannot inspect repository directory: {error}")),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("Repository checkout must be a real directory, not a symbolic link".into());
    }
    let project_root = project_root
        .canonicalize()
        .map_err(|error| format!("Cannot resolve project directory: {error}"))?;
    let checkout = path
        .canonicalize()
        .map_err(|error| format!("Cannot resolve repository directory: {error}"))?;
    if checkout == project_root || !checkout.starts_with(&project_root) {
        return Err(
            "Repository checkout must be inside, and separate from, the project folder".into(),
        );
    }
    std::fs::remove_dir_all(&checkout)
        .map_err(|error| format!("Could not delete repository checkout: {error}"))
}
