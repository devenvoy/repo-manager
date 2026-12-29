//! Fetch and download release assets for the desktop workspace.

mod download;
mod fetch;
mod local;
mod shelf;

#[cfg(test)]
mod tests;

pub use download::{
    download_asset, download_asset_cancellable_with_progress, download_asset_with_progress,
    download_github_asset, download_github_asset_with_progress, download_gitlab_asset,
    download_gitlab_asset_with_progress, download_provider_asset_with_progress,
};
pub use fetch::{
    fetch_releases, fetch_releases_with_project, fetch_releases_with_project_host,
    load_snapshot_releases,
};
pub use local::{
    LocalAssetState, local_archived_files, local_asset_state, local_release_asset,
    newer_release_with_local_older,
};

use release_desk_core::release::Release;
use std::sync::OnceLock;
use std::time::Duration;

pub(crate) const DOWNLOAD_PROGRESS_MIN_BYTES: u64 = 64 * 1024;
pub(crate) const DOWNLOAD_PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(50);
pub(crate) const ASYNC_PROGRESS_MIN_BYTES: u64 = 512 * 1024;
pub(crate) const ASYNC_PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(100);

pub(super) fn fast_public_async_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(600))
                .connect_timeout(Duration::from_secs(20))
                .tcp_nodelay(true)
                .user_agent("Release-Desk/1.0")
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() >= 10 {
                        attempt.error("Too many redirects")
                    } else if attempt.url().scheme() != "https"
                        || !attempt.url().username().is_empty()
                        || attempt.url().password().is_some()
                    {
                        attempt.error("Unsafe download redirect")
                    } else {
                        attempt.follow()
                    }
                }))
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub(super) fn fast_public_blocking_client() -> Result<&'static reqwest::blocking::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::blocking::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(600))
                .connect_timeout(Duration::from_secs(20))
                .tcp_nodelay(true)
                .user_agent("Release-Desk/1.0")
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() >= 10 {
                        attempt.error("Too many redirects")
                    } else if attempt.url().scheme() != "https"
                        || !attempt.url().username().is_empty()
                        || attempt.url().password().is_some()
                    {
                        attempt.error("Unsafe download redirect")
                    } else {
                        attempt.follow()
                    }
                }))
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Provider data used by the workspace; unknown fields remain unknown.
#[derive(Clone, Debug)]
pub struct WorkspaceAsset {
    pub name: String,
    pub download_url: String,
    pub size: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct WorkspaceRelease {
    pub tag_name: String,
    pub description: Option<String>,
    pub is_draft: bool,
    pub is_prerelease: Option<bool>,
    pub published_at: Option<String>,
    pub assets: Vec<WorkspaceAsset>,
}

impl From<Release> for WorkspaceRelease {
    fn from(release: Release) -> Self {
        Self {
            tag_name: release.tag_name,
            description: release.description,
            is_draft: release.is_draft,
            is_prerelease: Some(release.is_prerelease),
            published_at: release.published_at,
            assets: release
                .release_assets
                .nodes
                .into_iter()
                .map(|asset| WorkspaceAsset {
                    name: asset.name,
                    download_url: asset.download_url,
                    size: Some(asset.size),
                })
                .collect(),
        }
    }
}

/// Supported downloadable release formats and the shelf folder used for each.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReleaseAssetType {
    pub extension: &'static str,
    pub label: &'static str,
    pub folder: &'static str,
}

pub const RELEASE_ASSET_TYPES: &[ReleaseAssetType] = &[
    ReleaseAssetType {
        extension: "dmg",
        label: "DMG",
        folder: "Release Dmgs",
    },
    ReleaseAssetType {
        extension: "pkg",
        label: "PKG",
        folder: "Release Pkgs",
    },
    ReleaseAssetType {
        extension: "zip",
        label: "ZIP",
        folder: "Release Zips",
    },
    ReleaseAssetType {
        extension: "exe",
        label: "EXE",
        folder: "Release Exes",
    },
    ReleaseAssetType {
        extension: "msi",
        label: "MSI",
        folder: "Release Msis",
    },
    ReleaseAssetType {
        extension: "appimage",
        label: "AppImage",
        folder: "Release AppImages",
    },
    ReleaseAssetType {
        extension: "deb",
        label: "DEB",
        folder: "Release Debs",
    },
    ReleaseAssetType {
        extension: "rpm",
        label: "RPM",
        folder: "Release Rpms",
    },
    ReleaseAssetType {
        extension: "apk",
        label: "APK",
        folder: "Release Apks",
    },
    ReleaseAssetType {
        extension: "aab",
        label: "AAB",
        folder: "Release Aabs",
    },
    ReleaseAssetType {
        extension: "ipa",
        label: "IPA",
        folder: "Release Ipas",
    },
    ReleaseAssetType {
        extension: "tar.gz",
        label: "TAR.GZ",
        folder: "Release Tarballs",
    },
    ReleaseAssetType {
        extension: "tgz",
        label: "TGZ",
        folder: "Release Tarballs",
    },
    ReleaseAssetType {
        extension: "tar.xz",
        label: "TAR.XZ",
        folder: "Release Tarballs",
    },
    ReleaseAssetType {
        extension: "tar.bz2",
        label: "TAR.BZ2",
        folder: "Release Tarballs",
    },
];

/// Detect a supported release format from an asset file name.
pub fn release_asset_type(name: &str) -> Option<&'static ReleaseAssetType> {
    let lower = name.to_ascii_lowercase();
    RELEASE_ASSET_TYPES
        .iter()
        .find(|kind| lower.ends_with(&format!(".{}", kind.extension)))
}

pub fn release_asset_type_for_extension(extension: &str) -> Option<&'static ReleaseAssetType> {
    let extension = extension
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    RELEASE_ASSET_TYPES
        .iter()
        .find(|kind| kind.extension == extension)
}
