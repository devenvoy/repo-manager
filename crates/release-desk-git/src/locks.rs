use crate::error::GitError;
use crate::fingerprint;
use std::fs;
use std::path::{Path, PathBuf};

/// Detect `.git/index.lock`, `FETCH_HEAD.lock`, `shallow.lock`, and `refs/**/*.lock` without removing them.
pub fn detect_stale_locks(repo_path: &Path) -> Vec<PathBuf> {
    let Some((gitdir, commondir)) = fingerprint::resolve_git_dirs(repo_path) else {
        return Vec::new();
    };
    let mut locks = Vec::new();
    for candidate in [
        gitdir.join("index.lock"),
        gitdir.join("FETCH_HEAD.lock"),
        gitdir.join("shallow.lock"),
        commondir.join("FETCH_HEAD.lock"),
        commondir.join("shallow.lock"),
    ] {
        if candidate.exists() && !locks.contains(&candidate) {
            locks.push(candidate);
        }
    }
    fn collect_ref_locks(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                collect_ref_locks(&path, out);
            } else if path.extension().is_some_and(|e| e == "lock") && !out.contains(&path) {
                out.push(path);
            }
        }
    }
    collect_ref_locks(&commondir.join("refs"), &mut locks);
    if commondir != gitdir {
        collect_ref_locks(&gitdir.join("refs"), &mut locks);
    }
    locks.sort();
    locks
}

/// Remove detected `.git` lock files ONLY after explicit user confirmation.
pub fn remove_stale_locks_explicit(repo_path: &Path) -> Result<usize, GitError> {
    let locks = detect_stale_locks(repo_path);
    let mut removed = 0usize;
    for lock in locks {
        fs::remove_file(&lock).map_err(|source| GitError::Io {
            operation: "remove stale lock",
            source,
        })?;
        removed += 1;
    }
    Ok(removed)
}
