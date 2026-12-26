//! In-memory and disk cache primitives for generated icon thumbnails.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub(super) struct CachedThumb {
    len: u64,
    modified: Option<SystemTime>,
    path: PathBuf,
}

impl CachedThumb {
    pub(super) fn new(len: u64, modified: Option<SystemTime>, path: PathBuf) -> Self {
        Self {
            len,
            modified,
            path,
        }
    }

    pub(super) fn matches_file(&self, len: u64, modified: Option<SystemTime>) -> bool {
        self.len == len && self.modified == modified && self.path.is_file()
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

static THUMB_MEM_CACHE: OnceLock<Mutex<HashMap<(PathBuf, u32), CachedThumb>>> = OnceLock::new();
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub(super) fn lock_mem_cache() -> MutexGuard<'static, HashMap<(PathBuf, u32), CachedThumb>> {
    THUMB_MEM_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub(super) fn thumb_cache_dir() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("HOME") {
        let dir = PathBuf::from(home).join(".release-desk").join("thumbs");
        if std::fs::create_dir_all(&dir).is_ok() {
            return Some(dir);
        }
    }
    let fallback = std::env::temp_dir().join("release-desk-thumbs");
    std::fs::create_dir_all(&fallback).ok()?;
    Some(fallback)
}

pub(super) fn cache_key_filename(
    source: &Path,
    len: u64,
    modified: Option<SystemTime>,
    bucket: u32,
) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    len.hash(&mut hasher);
    modified.hash(&mut hasher);
    format!("thumb_{:016x}_{bucket}.png", hasher.finish())
}

pub(super) fn unique_tmp_path(thumb_path: &Path) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let stem = thumb_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("thumb");
    thumb_path.with_file_name(format!("{stem}.{pid}.{seq}.tmp"))
}
