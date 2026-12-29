use crate::DEFAULT_STALE_PARTIAL_MIN_AGE;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicU64;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(crate) const PARTIAL_MARKER: &str = ".release-desk-partial";
pub(crate) static NEXT_PARTIAL_ID: AtomicU64 = AtomicU64::new(1);

pub fn format_partial_marker(pid: u32, created_secs: u64) -> String {
    format!("pid={pid}\ncreated_secs={created_secs}\n")
}

pub(crate) fn parse_partial_marker(content: &str) -> Option<(u32, u64)> {
    let mut pid = None;
    let mut created_secs = None;
    for line in content.lines() {
        if let Some(v) = line.strip_prefix("pid=") {
            pid = v.trim().parse::<u32>().ok();
        } else if let Some(v) = line.strip_prefix("created_secs=") {
            created_secs = v.trim().parse::<u64>().ok();
        }
    }
    Some((pid?, created_secs?))
}

/// Check whether `pid` is still alive on Unix (`kill -0`).
#[cfg(unix)]
pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let Ok(out) = Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
    else {
        return true;
    };
    if out.status.success() {
        return true;
    }
    // If another user's process returned EPERM, treat it as alive rather than deleting.
    let err = String::from_utf8_lossy(&out.stderr).to_ascii_lowercase();
    err.contains("operation not permitted") || err.contains("not permitted")
}

#[cfg(not(unix))]
pub fn is_pid_alive(_pid: u32) -> bool {
    false
}

/// Remove stale `*.partial*` directories created by interrupted atomic clones on startup.
/// Requires ALL of: our `.release-desk-partial` marker, a dead PID, and `DEFAULT_STALE_PARTIAL_MIN_AGE`.
pub fn cleanup_stale_partial_clones(project_dirs: &[PathBuf]) -> usize {
    cleanup_stale_partial_clones_with_policy(
        project_dirs,
        DEFAULT_STALE_PARTIAL_MIN_AGE,
        is_pid_alive,
    )
}

/// Policy-parameterized stale `.partial` cleanup used for deterministic testing.
pub fn cleanup_stale_partial_clones_with_policy<F>(
    project_dirs: &[PathBuf],
    min_age: Duration,
    pid_alive: F,
) -> usize
where
    F: Fn(u32) -> bool,
{
    fn scan_dir<F: Fn(u32) -> bool>(
        dir: &Path,
        depth: usize,
        min_age: Duration,
        pid_alive: &F,
        removed: &mut usize,
    ) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let now = SystemTime::now();
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let marker = path.join(PARTIAL_MARKER);
            if name.contains(".partial") && marker.is_file() {
                let Ok(content) = fs::read_to_string(&marker) else {
                    continue;
                };
                let Some((pid, created_secs)) = parse_partial_marker(&content) else {
                    continue;
                };
                if pid_alive(pid) {
                    continue;
                }
                let created_time = UNIX_EPOCH + Duration::from_secs(created_secs);
                let age = now.duration_since(created_time).unwrap_or(Duration::ZERO);
                if age >= min_age && fs::remove_dir_all(&path).is_ok() {
                    *removed += 1;
                }
            } else if depth > 0 {
                scan_dir(&path, depth - 1, min_age, pid_alive, removed);
            }
        }
    }

    let mut removed = 0;
    for dir in project_dirs {
        scan_dir(dir, 1, min_age, &pid_alive, &mut removed);
    }
    removed
}

pub(crate) struct PartialCloneGuard {
    dir: PathBuf,
    armed: bool,
}

impl PartialCloneGuard {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self { dir, armed: true }
    }

    pub(crate) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for PartialCloneGuard {
    fn drop(&mut self) {
        if self.armed && self.dir.join(PARTIAL_MARKER).is_file() {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}
