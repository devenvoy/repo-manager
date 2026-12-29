use crate::client::GitClient;
use crate::error::stdout;
use crate::fingerprint;
use crate::partial::PARTIAL_MARKER;
use crate::types::{CloneState, CloneStatus};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Symlink classification for destination checks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SymlinkState {
    Valid,
    Broken,
}

/// Single source of truth classification for a repository destination path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DestinationKind {
    Missing,
    EmptyDir,
    NonGitDir,
    GitRepo,
    WrongRoot { toplevel: PathBuf },
    Symlink(SymlinkState),
    Unreadable(String),
}

impl DestinationKind {
    /// Whether this destination can be cloned into directly without deleting user data.
    pub fn is_clonable(&self) -> bool {
        matches!(self, Self::Missing | Self::EmptyDir)
    }

    /// Whether this destination looks like an incomplete or mismatched local state.
    pub fn is_incomplete(&self) -> bool {
        matches!(
            self,
            Self::EmptyDir | Self::NonGitDir | Self::WrongRoot { .. }
        )
    }

    /// Whether this destination is a valid Git repository rooted at the expected path.
    pub fn is_git_repo(&self) -> bool {
        matches!(self, Self::GitRepo)
    }
}

/// Pure-stat fast precheck verifying `path` is under `project_root`, has no symlink traversal,
/// is a real directory, and owns a direct `.git` directory or `.git` file (worktree/submodule).
pub fn path_looks_like_direct_git_repo(project_root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(project_root) else {
        return false;
    };
    let mut current = project_root.to_path_buf();
    for part in relative.components() {
        let Component::Normal(seg) = part else {
            return false;
        };
        current.push(seg);
        let Ok(meta) = fs::symlink_metadata(&current) else {
            return false;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return false;
        }
    }
    fs::symlink_metadata(path.join(".git")).is_ok()
}

/// Classify a repository path relative to `project_root` (checking traversal & ancestor symlinks).
pub fn classify_destination(project_root: &Path, path: &Path) -> DestinationKind {
    let Ok(relative) = path.strip_prefix(project_root) else {
        return DestinationKind::Unreadable("Repository path is outside the project folder".into());
    };
    let mut current = project_root.to_path_buf();
    let components: Vec<_> = relative.components().collect();
    for (idx, part) in components.iter().enumerate() {
        let Component::Normal(seg) = part else {
            return DestinationKind::Unreadable("Invalid repository path".into());
        };
        current.push(seg);
        let is_last = idx + 1 == components.len();
        if !is_last {
            match fs::symlink_metadata(&current) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return DestinationKind::Unreadable(format!(
                        "Repository path contains a symbolic link: {}",
                        current.display()
                    ));
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    return DestinationKind::Unreadable(format!(
                        "Cannot inspect repository path {}: {error}",
                        current.display()
                    ));
                }
            }
        }
    }
    classify_path(path)
}

/// Classify a destination path without a project root prefix check.
pub fn classify_path(path: &Path) -> DestinationKind {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return DestinationKind::Missing,
        Err(error) => return DestinationKind::Unreadable(error.to_string()),
    };
    if meta.file_type().is_symlink() {
        return if path.exists() {
            DestinationKind::Symlink(SymlinkState::Valid)
        } else {
            DestinationKind::Symlink(SymlinkState::Broken)
        };
    }
    if !meta.is_dir() {
        return DestinationKind::NonGitDir;
    }
    match fs::read_dir(path) {
        Ok(mut entries) => {
            if entries.next().is_none() {
                return DestinationKind::EmptyDir;
            }
        }
        Err(error) => return DestinationKind::Unreadable(error.to_string()),
    }

    if let Some((gitdir, commondir)) = fingerprint::resolve_git_dirs(path)
        && gitdir.join("HEAD").is_file()
        && (gitdir.join("objects").is_dir()
            || gitdir.join("reftable").is_dir()
            || commondir.join("objects").is_dir()
            || commondir.join("reftable").is_dir())
    {
        return DestinationKind::GitRepo;
    }

    let client = GitClient::new();
    let Ok(out) = client.run(
        Some(path),
        "inspect repository root",
        ["rev-parse", "--is-inside-work-tree", "--show-toplevel"],
    ) else {
        return DestinationKind::NonGitDir;
    };
    if !out.status.success() {
        return DestinationKind::NonGitDir;
    }
    let text = stdout(&out);
    let mut lines = text.lines();
    let Some(inside) = lines.next().map(str::trim) else {
        return DestinationKind::NonGitDir;
    };
    let Some(toplevel_str) = lines.next().map(str::trim) else {
        return DestinationKind::NonGitDir;
    };
    if inside != "true" {
        return DestinationKind::NonGitDir;
    }
    if paths_match(toplevel_str, path) {
        DestinationKind::GitRepo
    } else {
        DestinationKind::WrongRoot {
            toplevel: PathBuf::from(toplevel_str),
        }
    }
}

/// True when `path` is a directory whose only direct child entry is `.git`.
pub fn is_dot_git_only_dir(path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    let mut saw_dot_git = false;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name == ".git" && entry.file_type().is_ok_and(|t| t.is_dir()) {
            saw_dot_git = true;
        } else {
            return false;
        }
    }
    saw_dot_git
}

/// True when `path` carries our partial-clone marker file.
pub fn has_partial_marker(path: &Path) -> bool {
    path.join(PARTIAL_MARKER).is_file()
}

/// Return up to `limit` human-readable entry labels for confirmation dialogs, plus total count.
pub fn list_directory_preview(path: &Path, limit: usize) -> (Vec<String>, usize) {
    let Ok(entries) = fs::read_dir(path) else {
        return (Vec::new(), 0);
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| {
            let mut label = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                label.push('/');
            }
            label
        })
        .collect();
    names.sort();
    let total = names.len();
    names.truncate(limit);
    (names, total)
}

pub(crate) fn paths_match(root: &str, requested: &Path) -> bool {
    let Ok(root) = fs::canonicalize(root) else {
        return false;
    };
    let Ok(requested) = fs::canonicalize(requested) else {
        return false;
    };
    root == requested
}

pub(crate) fn destination_error_state(kind: DestinationKind) -> Option<CloneState> {
    let mut state = CloneState::new(CloneStatus::Error);
    match kind {
        DestinationKind::Missing => Some(CloneState::new(CloneStatus::NotCloned)),
        DestinationKind::EmptyDir => {
            state.message = Some("Empty directory at repository destination".into());
            Some(state)
        }
        DestinationKind::NonGitDir => {
            state.message = Some("Path is not a Git working tree".into());
            Some(state)
        }
        DestinationKind::WrongRoot { .. } => {
            state.message = Some("Path is inside another Git working tree".into());
            Some(state)
        }
        DestinationKind::Symlink(_) => {
            state.message = Some("Repository path is a symbolic link".into());
            Some(state)
        }
        DestinationKind::Unreadable(error) => {
            state.message = Some(error);
            Some(state)
        }
        DestinationKind::GitRepo => None,
    }
}
