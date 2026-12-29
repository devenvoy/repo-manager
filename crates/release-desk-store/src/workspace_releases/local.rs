use super::shelf::read_shelf_manifest;
use super::{WorkspaceRelease, release_asset_type, release_asset_type_for_extension};
use std::path::{Component, Path, PathBuf};

pub(super) fn component(value: &str) -> Result<&str, String> {
    let mut parts = Path::new(value).components();
    if value.is_empty()
        || value.contains('\\')
        || !matches!(parts.next(), Some(Component::Normal(_)))
        || parts.next().is_some()
    {
        return Err("Invalid release path component.".into());
    }
    Ok(value)
}

// Encode provider namespaces and tags as single path components. Existing simple
// names retain their paths; escaping '%' keeps distinct inputs distinct.
pub(super) fn storage_component(value: &str) -> Result<String, String> {
    if value.is_empty() || value.chars().any(char::is_control) {
        return Err("Invalid release path component.".into());
    }
    let mut encoded = String::new();
    for ch in value.chars() {
        match ch {
            '/' => encoded.push_str("%2F"),
            '\\' => encoded.push_str("%5C"),
            '%' => encoded.push_str("%25"),
            _ => encoded.push(ch),
        }
    }
    if encoded == "." || encoded == ".." {
        return Err("Invalid release path component.".into());
    }
    component(&encoded)?;
    Ok(encoded)
}

/// Observed local file state. A size match is not proof of file identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalAssetState {
    Missing,
    SizeMatches,
    SizeDiffers,
    PresentSizeUnknown,
    Unavailable,
}

/// Inspect the expected destination without following paths outside the project.
pub fn local_asset_state(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    size: Option<u64>,
) -> LocalAssetState {
    let Ok(root) = project.canonicalize() else {
        return LocalAssetState::Unavailable;
    };
    let Ok(owner_comp) = storage_component(owner) else {
        return LocalAssetState::Unavailable;
    };
    let Ok(repo_comp) = component(repo) else {
        return LocalAssetState::Unavailable;
    };
    let Ok(tag_comp) = storage_component(tag) else {
        return LocalAssetState::Unavailable;
    };
    let Ok(name_comp) = component(name) else {
        return LocalAssetState::Unavailable;
    };

    let mut candidates = Vec::new();
    if let Some(kind) = release_asset_type(name) {
        candidates.push(root.join(kind.folder).join(name_comp));
    }
    candidates.extend([
        root.join(".release-desk")
            .join("installers")
            .join(&owner_comp)
            .join(repo_comp)
            .join(&tag_comp)
            .join(name_comp),
        root.join("releases").join(name_comp),
        root.join("installers").join(name_comp),
        root.join(name_comp),
    ]);

    let mut found_state = LocalAssetState::Missing;

    for candidate in &candidates {
        if let Ok(actual) = candidate.canonicalize() {
            if actual.starts_with(&root) {
                if let Ok(metadata) = std::fs::metadata(&actual) {
                    if metadata.is_file() {
                        if size.is_none() {
                            return LocalAssetState::PresentSizeUnknown;
                        } else if Some(metadata.len()) == size {
                            return LocalAssetState::SizeMatches;
                        } else {
                            found_state = LocalAssetState::SizeDiffers;
                        }
                    }
                }
            }
        }
    }

    found_state
}

/// Return a previously downloaded release file only when it belongs to this project
/// and matches the selected release's recorded size and shelf tag when available.
pub fn local_release_asset(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    size: Option<u64>,
) -> Option<PathBuf> {
    let root = project.canonicalize().ok()?;
    let owner = storage_component(owner).ok()?;
    let repo = component(repo).ok()?;
    let tag = storage_component(tag).ok()?;
    let name = component(name).ok()?;
    let mut candidates = Vec::new();
    if let Some(kind) = release_asset_type(name) {
        let manifest = root
            .join(kind.folder)
            .join(".state")
            .join(format!("{repo}.manifest"));
        let recorded = read_shelf_manifest(&manifest);
        let normalize_tag = |t: &str| t.trim().trim_start_matches(['v', 'V']).to_ascii_lowercase();
        let manifest_matches = recorded
            .tag
            .as_deref()
            .is_some_and(|recorded_tag| normalize_tag(recorded_tag) == normalize_tag(&tag))
            && recorded.current.iter().any(|item| item == name);
        let manifest_mismatch = manifest.is_file()
            && recorded
                .tag
                .as_deref()
                .is_some_and(|recorded_tag| normalize_tag(recorded_tag) != normalize_tag(&tag));
        // Trust the exact asset filename on the type shelf unless a manifest explicitly tags it
        // as a different release version (matching `local_asset_state` for offline Store installs).
        if manifest_matches || !manifest_mismatch {
            candidates.push(root.join(kind.folder).join(name));
        }
    }
    candidates.push(
        root.join(".release-desk")
            .join("installers")
            .join(&owner)
            .join(repo)
            .join(&tag)
            .join(name),
    );
    if name
        .to_ascii_lowercase()
        .starts_with(&repo.to_ascii_lowercase())
    {
        candidates.extend([
            root.join("releases").join(name),
            root.join("installers").join(name),
            root.join(name),
        ]);
    }
    candidates.into_iter().find_map(|path| {
        let resolved = path.canonicalize().ok()?;
        let metadata = resolved.metadata().ok()?;
        (resolved.starts_with(&root)
            && metadata.is_file()
            && size.is_none_or(|expected| metadata.len() == expected))
        .then_some(resolved)
    })
}

/// Inspect the selected shelf and legacy locations for previous builds in `old/`.
pub fn local_archived_files(
    project: &Path,
    repo_name: &str,
    extension: &str,
) -> Vec<(String, u64)> {
    let Ok(root) = project.canonicalize() else {
        return Vec::new();
    };
    let selected = release_asset_type_for_extension(extension);
    let mut old_dirs = Vec::new();
    if let Some(kind) = selected {
        old_dirs.push(root.join(kind.folder).join("old"));
    }
    old_dirs.push(root.join("releases").join("old"));
    old_dirs.push(root.join(".release-desk").join("installers").join("old"));
    old_dirs.sort();
    old_dirs.dedup();

    let mut results = Vec::new();
    let lower_repo = repo_name.to_lowercase();

    for dir in &old_dirs {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path
                        .canonicalize()
                        .is_ok_and(|actual| actual.starts_with(&root))
                {
                    let file_name = entry.file_name().to_string_lossy().to_string();
                    let lower_file = file_name.to_lowercase();
                    let same_shelf = selected.is_none_or(|selected| {
                        release_asset_type(&file_name)
                            .is_some_and(|kind| kind.folder == selected.folder)
                    });
                    if same_shelf && lower_file.contains(&lower_repo) {
                        let metadata = entry.metadata().ok();
                        let len = metadata.as_ref().map_or(0, |m| m.len());
                        let modified = metadata.and_then(|m| m.modified().ok());
                        results.push((modified, file_name, len));
                    }
                }
            }
        }
    }

    results.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    results
        .into_iter()
        .map(|(_, name, size)| (name, size))
        .collect()
}

fn comparable_utc_timestamp(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() < 20 || bytes.last() != Some(&b'Z') {
        return false;
    }
    for (index, byte) in bytes.iter().take(19).enumerate() {
        let expected = match index {
            4 | 7 => Some(b'-'),
            10 => Some(b'T'),
            13 | 16 => Some(b':'),
            _ => None,
        };
        if expected.map_or(!byte.is_ascii_digit(), |expected| *byte != expected) {
            return false;
        }
    }
    bytes.len() == 20
        || (bytes[19] == b'.'
            && bytes.len() > 21
            && bytes[20..bytes.len() - 1].iter().all(u8::is_ascii_digit))
}

/// Identify a newer dated release when an older fetched release has a local file.
/// This only compares consistently formatted UTC timestamps and does not verify file contents.
pub fn newer_release_with_local_older<'a>(
    project: &Path,
    owner: &str,
    repo: &str,
    releases: &'a [WorkspaceRelease],
) -> Option<(&'a str, &'a str)> {
    let eligible: Vec<_> = releases
        .iter()
        .filter(|release| {
            !release.is_draft && release.is_prerelease != Some(true) && !release.assets.is_empty()
        })
        .collect();
    let dates: Vec<_> = eligible
        .iter()
        .map(|release| release.published_at.as_deref())
        .collect::<Option<_>>()?;
    let width = dates.first()?.len();
    if dates
        .iter()
        .any(|date| date.len() != width || !comparable_utc_timestamp(date))
    {
        return None;
    }
    let latest = eligible
        .iter()
        .max_by_key(|release| release.published_at.as_deref())?;
    if !latest.assets.iter().all(|asset| {
        local_asset_state(
            project,
            owner,
            repo,
            &latest.tag_name,
            &asset.name,
            asset.size,
        ) == LocalAssetState::Missing
    }) {
        return None;
    }
    let old = eligible
        .iter()
        .filter(|release| {
            release.published_at < latest.published_at
                && release.assets.iter().any(|asset| {
                    matches!(
                        local_asset_state(
                            project,
                            owner,
                            repo,
                            &release.tag_name,
                            &asset.name,
                            asset.size
                        ),
                        LocalAssetState::SizeMatches
                            | LocalAssetState::SizeDiffers
                            | LocalAssetState::PresentSizeUnknown
                    )
                })
        })
        .max_by_key(|release| release.published_at.as_deref())?;
    Some((&latest.tag_name, &old.tag_name))
}
