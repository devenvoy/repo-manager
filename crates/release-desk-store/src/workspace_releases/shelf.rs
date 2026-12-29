use super::local::component;
use super::{DOWNLOAD_PROGRESS_MIN_BYTES, DOWNLOAD_PROGRESS_MIN_INTERVAL, ReleaseAssetType};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub(super) fn ensure_project_dir(root: &Path, parts: &[&str]) -> Result<PathBuf, String> {
    let mut folder = root.to_path_buf();
    for part in parts {
        let next = folder.join(part);
        if !next.exists() {
            std::fs::create_dir(&next)
                .map_err(|e| format!("Cannot create download folder: {e}"))?;
        }
        folder = next
            .canonicalize()
            .map_err(|e| format!("Cannot access download folder: {e}"))?;
        if !folder.starts_with(root) {
            return Err("Download folder resolves outside the project.".into());
        }
    }
    Ok(folder)
}

#[derive(Debug, Default)]
pub(super) struct ShelfManifest {
    pub(super) tag: Option<String>,
    pub(super) current: Vec<String>,
    old: Vec<String>,
}

pub(super) fn read_shelf_manifest(path: &Path) -> ShelfManifest {
    let Ok(text) = std::fs::read_to_string(path) else {
        return ShelfManifest::default();
    };
    let mut manifest = ShelfManifest::default();
    for line in text.lines() {
        let mut fields = line.split('\t');
        match fields.next().unwrap_or_default() {
            "TAG" => {
                manifest.tag = fields
                    .next()
                    .map(str::to_string)
                    .filter(|value| !value.is_empty());
            }
            "CUR" => {
                let _id = fields.next();
                if let Some(name) = fields.next() {
                    manifest.current.push(name.to_string());
                }
            }
            "OLD" => {
                if let Some(name) = fields.next() {
                    manifest.old.push(name.to_string());
                }
            }
            _ => {}
        }
    }
    manifest
}

pub(super) fn rotate_previous_build(
    root: &Path,
    folder: &Path,
    kind: &ReleaseAssetType,
    repo: &str,
    tag: &str,
    new_name: &str,
) -> Result<Vec<String>, String> {
    let old_dir = ensure_project_dir(root, &[kind.folder, "old"])?;
    let state_dir = ensure_project_dir(root, &[kind.folder, ".state"])?;
    let manifest_path = state_dir.join(format!("{}.manifest", component(repo)?));
    let manifest = read_shelf_manifest(&manifest_path);

    let tag_changed = manifest.tag.as_deref() != Some(tag);
    let mut old_names = manifest.old;
    if tag_changed {
        for old in &old_names {
            if let Ok(old) = component(old) {
                let _ = std::fs::remove_file(old_dir.join(old));
            }
        }
        old_names.clear();
    }

    let current = if manifest.current.is_empty() && manifest.tag.is_none() {
        repo_shelf_files(folder, repo)
    } else {
        manifest.current
    };

    for current_name in current {
        if !tag_changed && current_name == new_name {
            continue;
        }
        let Ok(current_component) = component(&current_name) else {
            continue;
        };
        let source = folder.join(current_component);
        if source.is_file() {
            move_shelf_file(&source, &old_dir, current_component)?;
            if !old_names.iter().any(|name| name == &current_name) {
                old_names.push(current_name);
            }
        }
    }
    Ok(old_names)
}

fn move_shelf_file(source: &Path, old_dir: &Path, name: &str) -> Result<(), String> {
    let destination = old_dir.join(name);
    if destination.exists() {
        std::fs::remove_file(&destination)
            .map_err(|e| format!("Cannot replace previous build in old/: {e}"))?;
    }
    std::fs::rename(source, &destination)
        .map_err(|e| format!("Cannot archive previous build in old/: {e}"))
}

pub(super) fn write_shelf_manifest(
    root: &Path,
    kind: &ReleaseAssetType,
    repo: &str,
    tag: &str,
    name: &str,
    old: &[String],
) -> Result<(), String> {
    let state_dir = ensure_project_dir(root, &[kind.folder, ".state"])?;
    let manifest_path = state_dir.join(format!("{}.manifest", component(repo)?));
    let mut text = format!("TAG\t{tag}\nSIG\t{tag}\nCUR\t{tag}\t{name}\n");
    for name in old {
        text.push_str(&format!("OLD\t{name}\n"));
    }
    let mut temp = tempfile::NamedTempFile::new_in(&state_dir)
        .map_err(|e| format!("Cannot create temporary manifest: {e}"))?;
    temp.write_all(text.as_bytes())
        .map_err(|e| format!("Cannot write shelf manifest: {e}"))?;
    temp.flush()
        .map_err(|e| format!("Cannot flush shelf manifest: {e}"))?;
    temp.persist(&manifest_path)
        .map_err(|e| format!("Cannot save shelf manifest: {}", e.error))?;
    Ok(())
}

pub(super) fn repo_shelf_files(folder: &Path, repo: &str) -> Vec<String> {
    let repo_tokens = name_tokens(repo);
    if repo_tokens.is_empty() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            file_belongs_to_repo(&name, &repo_tokens).then_some(name)
        })
        .collect()
}

pub(super) fn name_tokens(value: &str) -> Vec<String> {
    value
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

pub(super) fn file_belongs_to_repo(file_name: &str, repo_tokens: &[String]) -> bool {
    let file_tokens = name_tokens(file_name);
    if file_tokens.len() < repo_tokens.len() || file_tokens[..repo_tokens.len()] != *repo_tokens {
        return false;
    }
    let Some(next) = file_tokens.get(repo_tokens.len()) else {
        return true;
    };
    next.chars().next().is_some_and(|ch| ch.is_ascii_digit())
        || (next.starts_with('v') && next.chars().nth(1).is_some_and(|ch| ch.is_ascii_digit()))
        || matches!(
            next.as_str(),
            "dmg"
                | "pkg"
                | "zip"
                | "exe"
                | "msi"
                | "appimage"
                | "deb"
                | "rpm"
                | "apk"
                | "aab"
                | "ipa"
                | "tar"
                | "tgz"
                | "universal"
                | "macos"
                | "osx"
                | "darwin"
                | "linux"
                | "windows"
                | "win"
                | "arm64"
                | "aarch64"
                | "x64"
                | "x86"
                | "amd64"
                | "intel"
                | "silicon"
                | "setup"
                | "installer"
                | "release"
                | "portable"
        )
}

#[cfg(test)]
pub(super) fn copy_verified(
    input: &mut impl Read,
    output: &mut impl Write,
    expected_size: Option<u64>,
) -> Result<(), String> {
    copy_verified_with_progress(input, output, expected_size, &mut |_, _| Ok(()))
}

pub(super) fn copy_verified_with_progress(
    input: &mut impl Read,
    output: &mut impl Write,
    expected_size: Option<u64>,
    on_progress: &mut dyn FnMut(u64, Option<u64>) -> Result<(), String>,
) -> Result<(), String> {
    let mut writer = BufWriter::with_capacity(512 * 1024, output);
    let mut buffer = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    let mut last_reported_bytes = 0u64;
    let mut last_reported_at = Instant::now();
    loop {
        let count = input
            .read(&mut buffer)
            .map_err(|e| format!("Download interrupted: {e}"))?;
        if count == 0 {
            break;
        }
        total = total
            .checked_add(count as u64)
            .ok_or("Download size overflow.")?;
        if expected_size.is_some_and(|size| total > size) {
            return Err("Download exceeded the expected asset size.".into());
        }
        writer
            .write_all(&buffer[..count])
            .map_err(|e| format!("Cannot save download: {e}"))?;
        if total.saturating_sub(last_reported_bytes) >= DOWNLOAD_PROGRESS_MIN_BYTES
            || last_reported_at.elapsed() >= DOWNLOAD_PROGRESS_MIN_INTERVAL
        {
            on_progress(total, expected_size)?;
            last_reported_bytes = total;
            last_reported_at = Instant::now();
        }
    }
    if total != last_reported_bytes {
        on_progress(total, expected_size)?;
    }
    writer
        .flush()
        .map_err(|e| format!("Cannot flush download: {e}"))?;
    if let Some(size) = expected_size {
        if total != size {
            return Err(format!(
                "Download size mismatch: expected {size} bytes, received {total}."
            ));
        }
    }
    Ok(())
}
