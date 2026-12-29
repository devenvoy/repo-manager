//! Release data shown in a project workspace.
use release_desk_store::workspace_releases::{
    LocalAssetState, WorkspaceAsset, WorkspaceRelease, local_archived_files, local_asset_state,
    release_asset_type, release_asset_type_for_extension,
};
use std::path::{Path, PathBuf};

/// A repository's most recent release fetch and its result.
#[derive(Clone, Debug)]
pub struct RepositoryReleases {
    pub provider: String,
    pub owner: String,
    pub repository: String,
    pub result: Result<Vec<WorkspaceRelease>, String>,
}

/// Filesystem-backed release data collected once, outside of the render path.
#[derive(Clone, Debug)]
pub struct ReleasePresentation {
    pub icon_path: Option<PathBuf>,
    pub latest_tag: Option<String>,
    pub published_at: Option<String>,
    pub asset: Option<WorkspaceAsset>,
    pub downloaded: Option<DownloadedRelease>,
    pub local_state: LocalAssetState,
    pub update_available: bool,
    pub is_prerelease: bool,
    pub archived_file: Option<(String, u64)>,
}

#[derive(Clone, Debug)]
pub struct DownloadedRelease {
    pub tag: String,
    pub name: String,
    pub size: Option<u64>,
    pub published_at: Option<String>,
}

impl Default for ReleasePresentation {
    fn default() -> Self {
        Self {
            icon_path: None,
            latest_tag: None,
            published_at: None,
            asset: None,
            downloaded: None,
            local_state: LocalAssetState::Missing,
            update_available: false,
            is_prerelease: false,
            archived_file: None,
        }
    }
}

/// Returns `true` when a release is flagged as prerelease or its tag looks like a
/// nightly/alpha/beta/rc/canary/dev/pre/snapshot build.
pub fn is_prerelease_or_nightly(release: &WorkspaceRelease) -> bool {
    if release.is_prerelease == Some(true) {
        return true;
    }
    tag_is_prerelease_or_nightly(&release.tag_name)
}

pub fn tag_is_prerelease_or_nightly(tag: &str) -> bool {
    let lower = tag.trim().to_ascii_lowercase();
    const TOKENS: &[&str] = &[
        "nightly",
        "alpha",
        "beta",
        "rc",
        "canary",
        "dev",
        "pre",
        "prerelease",
        "snapshot",
    ];
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| {
            TOKENS.iter().any(|tok| {
                part == *tok
                    || ((*tok == "rc" || *tok == "beta" || *tok == "alpha" || *tok == "pre")
                        && part.strip_prefix(tok).is_some_and(|rest| {
                            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
                        }))
            })
        })
}

fn parse_release_version(tag: &str) -> Option<(Vec<u64>, bool)> {
    let mut s = tag.trim();
    if let Some((_, tail)) = s.rsplit_once('/') {
        s = tail;
    }
    let bytes = s.as_bytes();
    let start = bytes.iter().position(|b| b.is_ascii_digit())?;
    let tail = &s[start..];
    let mut nums = Vec::new();
    let mut rest = tail;
    loop {
        let len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        if len == 0 {
            break;
        }
        nums.push(rest[..len].parse::<u64>().ok()?);
        rest = &rest[len..];
        if let Some(after_dot) = rest.strip_prefix('.')
            && after_dot.bytes().next().is_some_and(|b| b.is_ascii_digit())
        {
            rest = after_dot;
        } else {
            break;
        }
    }
    if nums.is_empty() {
        return None;
    }
    while nums.len() < 3 {
        nums.push(0);
    }
    let is_pre = tag_is_prerelease_or_nightly(tag);
    Some((nums, is_pre))
}

/// Compare two release tags and return `true` only when `latest` is strictly newer than `current`.
/// Avoids treating equivalent tags like `v0.22.0` vs `0.22.0` or `wordcraft-v0.22.0` vs `v0.22.0`
/// (or an older tag) as an available update.
pub fn is_newer_release_tag(latest: &str, current: &str) -> bool {
    let latest_trim = latest.trim();
    let current_trim = current.trim();
    if latest_trim.eq_ignore_ascii_case(current_trim) {
        return false;
    }
    if let (Some((l_nums, l_pre)), Some((c_nums, c_pre))) = (
        parse_release_version(latest_trim),
        parse_release_version(current_trim),
    ) {
        if l_nums != c_nums {
            return l_nums > c_nums;
        }
        // Same numeric version: stable supersedes prerelease, never the reverse.
        if l_pre != c_pre {
            return !l_pre && c_pre;
        }
        return false;
    }
    let norm = |s: &str| s.trim().trim_start_matches(['v', 'V']).to_ascii_lowercase();
    norm(latest_trim) != norm(current_trim)
}

/// Build the filesystem-backed portion of the release shelf in one background pass.
pub fn build_release_presentations(
    project_directory: &Path,
    repositories: &[RepositoryReleases],
    extension: &str,
) -> Vec<ReleasePresentation> {
    let extension = extension
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    let selected_kind = release_asset_type_for_extension(&extension);
    let selected_extension = selected_kind.map(|kind| kind.extension);

    crate::modules::parallel::map_bounded(
        repositories,
        crate::modules::parallel::IO_WORKERS,
        |repository| {
            let icon_path = crate::modules::icon_agent::resolve_icon_for(
                Some(project_directory),
                &repository.provider,
                &repository.owner,
                &repository.repository,
            );

            let Ok(releases) = &repository.result else {
                return ReleasePresentation {
                    icon_path,
                    ..Default::default()
                };
            };

            let matches_format = |asset: &WorkspaceAsset| match selected_extension {
                Some(expected) => {
                    release_asset_type(&asset.name).is_some_and(|kind| kind.extension == expected)
                }
                None => asset
                    .name
                    .to_ascii_lowercase()
                    .ends_with(&format!(".{extension}")),
            };
            let find_latest = |only_stable: bool| {
                releases
                    .iter()
                    .filter(|release| {
                        !release.is_draft && (!only_stable || !is_prerelease_or_nightly(release))
                    })
                    .find_map(|release| {
                        release
                            .assets
                            .iter()
                            .find(|asset| matches_format(asset))
                            .map(|asset| (release, asset))
                    })
            };
            let (latest, is_prerelease) = match find_latest(true) {
                Some(found) => (Some(found), false),
                None => (find_latest(false), true),
            };
            let (latest_release, target_asset) = latest.map_or((None, None), |(release, asset)| {
                (Some(release), Some(asset))
            });
            let is_prerelease = latest_release.is_some() && is_prerelease;
            let local_state = match (latest_release, target_asset) {
                (Some(release), Some(asset)) => local_asset_state(
                    project_directory,
                    &repository.owner,
                    &repository.repository,
                    &release.tag_name,
                    &asset.name,
                    asset.size,
                ),
                _ => LocalAssetState::Missing,
            };
            let downloaded = releases
                .iter()
                .filter(|release| {
                    !release.is_draft && (is_prerelease || !is_prerelease_or_nightly(release))
                })
                .find_map(|release| {
                    release
                        .assets
                        .iter()
                        .filter(|asset| matches_format(asset))
                        .find_map(|asset| {
                            matches!(
                                local_asset_state(
                                    project_directory,
                                    &repository.owner,
                                    &repository.repository,
                                    &release.tag_name,
                                    &asset.name,
                                    asset.size
                                ),
                                LocalAssetState::SizeMatches | LocalAssetState::PresentSizeUnknown
                            )
                            .then(|| DownloadedRelease {
                                tag: release.tag_name.clone(),
                                name: asset.name.clone(),
                                size: asset.size,
                                published_at: release.published_at.clone(),
                            })
                        })
                });
            let update_available = !is_prerelease
                && latest_release
                    .zip(downloaded.as_ref())
                    .is_some_and(|(latest, current)| {
                        is_newer_release_tag(&latest.tag_name, &current.tag)
                    });
            let archived_file =
                local_archived_files(project_directory, &repository.repository, &extension)
                    .into_iter()
                    .next();

            ReleasePresentation {
                icon_path,
                latest_tag: latest_release.map(|release| release.tag_name.clone()),
                published_at: latest_release.and_then(|release| release.published_at.clone()),
                asset: target_asset.cloned(),
                downloaded,
                local_state,
                update_available,
                is_prerelease,
                archived_file,
            }
        },
    )
}

/// Data exists only after a real fetch; errors remain attached to their repository.
#[derive(Clone, Debug, Default)]
pub enum ReleaseViewState {
    #[default]
    NotLoaded,
    Loading,
    Loaded {
        repositories: Vec<RepositoryReleases>,
        presentations: Vec<ReleasePresentation>,
        extension: String,
    },
}

impl ReleaseViewState {
    pub fn repositories(&self) -> Option<&[RepositoryReleases]> {
        match self {
            Self::Loaded { repositories, .. } => Some(repositories),
            Self::NotLoaded | Self::Loading => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str, size: u64) -> WorkspaceAsset {
        WorkspaceAsset {
            name: name.to_string(),
            download_url: format!("https://example.com/{name}"),
            size: Some(size),
        }
    }

    fn release(tag: &str, published_at: &str, assets: Vec<WorkspaceAsset>) -> WorkspaceRelease {
        WorkspaceRelease {
            tag_name: tag.to_string(),
            description: None,
            is_draft: false,
            is_prerelease: None,
            published_at: Some(published_at.to_string()),
            assets,
        }
    }

    fn repository(result: Result<Vec<WorkspaceRelease>, String>) -> RepositoryReleases {
        RepositoryReleases {
            provider: "github".to_string(),
            owner: "owner".to_string(),
            repository: "repo".to_string(),
            result,
        }
    }

    #[test]
    fn presentations_follow_selected_file_type() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(directory.path().join("Release Zips/old")).unwrap();
        std::fs::write(directory.path().join("Release Zips/repo-v2.zip"), b"new").unwrap();
        std::fs::write(
            directory.path().join("Release Zips/old/repo-v1.zip"),
            b"old",
        )
        .unwrap();
        let repositories = vec![repository(Ok(vec![
            release(
                "v2",
                "2026-01-02T00:00:00Z",
                vec![asset("repo-v2.dmg", 3), asset("repo-v2.zip", 3)],
            ),
            release("v1", "2026-01-01T00:00:00Z", vec![asset("repo-v1.zip", 3)]),
        ]))];

        let presentations = build_release_presentations(directory.path(), &repositories, "zip");

        assert_eq!(presentations.len(), 1);
        let presentation = &presentations[0];
        assert_eq!(presentation.latest_tag.as_deref(), Some("v2"));
        assert_eq!(
            presentation.asset.as_ref().map(|asset| asset.name.as_str()),
            Some("repo-v2.zip")
        );
        assert_eq!(presentation.local_state, LocalAssetState::SizeMatches);
        assert_eq!(
            presentation
                .downloaded
                .as_ref()
                .map(|item| item.tag.as_str()),
            Some("v2")
        );
        assert_eq!(
            presentation
                .archived_file
                .as_ref()
                .map(|(name, _)| name.as_str()),
            Some("repo-v1.zip")
        );
    }

    #[test]
    fn selected_format_uses_latest_release_that_has_a_download() {
        let directory = tempfile::tempdir().unwrap();
        let repositories = vec![repository(Ok(vec![
            release("v3", "2026-01-03T00:00:00Z", vec![asset("repo-v3.zip", 3)]),
            release("v2", "2026-01-02T00:00:00Z", vec![asset("repo-v2.dmg", 4)]),
        ]))];

        let presentation = &build_release_presentations(directory.path(), &repositories, "dmg")[0];
        assert_eq!(presentation.latest_tag.as_deref(), Some("v2"));
        assert_eq!(
            presentation.asset.as_ref().map(|asset| asset.name.as_str()),
            Some("repo-v2.dmg")
        );
        assert!(
            build_release_presentations(directory.path(), &repositories, "apk")[0]
                .asset
                .is_none()
        );
    }

    #[test]
    fn failed_repository_still_has_a_shelf_presentation() {
        let directory = tempfile::tempdir().unwrap();
        let presentations = build_release_presentations(
            directory.path(),
            &[repository(Err("network failed".to_string()))],
            "dmg",
        );

        assert_eq!(presentations.len(), 1);
        assert!(presentations[0].latest_tag.is_none());
        assert!(presentations[0].asset.is_none());
        assert_eq!(presentations[0].local_state, LocalAssetState::Missing);
    }

    #[test]
    fn prerelease_and_nightly_tags_are_separated_and_version_comparison_avoids_false_updates() {
        assert!(tag_is_prerelease_or_nightly("v0.11.0-nightly.20261223"));
        assert!(tag_is_prerelease_or_nightly("nightly-2026-12-01"));
        assert!(tag_is_prerelease_or_nightly("v2.0.0-rc1"));
        assert!(tag_is_prerelease_or_nightly("v1.0.0-beta.2"));
        assert!(!tag_is_prerelease_or_nightly("v0.22.0"));
        assert!(!tag_is_prerelease_or_nightly("artcraft-v0.41.1"));

        assert!(!is_newer_release_tag("v0.22.0", "0.22.0"));
        assert!(!is_newer_release_tag("wordcraft-v0.22.0", "v0.22.0"));
        assert!(!is_newer_release_tag("v0.21.0", "v0.22.0"));
        assert!(!is_newer_release_tag("v0.22.0-nightly", "v0.22.0"));
        assert!(is_newer_release_tag("v0.22.0", "v0.21.9"));
        assert!(is_newer_release_tag("v0.22.0", "v0.22.0-rc1"));

        let temp = tempfile::tempdir().unwrap();
        let repos = vec![
            RepositoryReleases {
                provider: "github".into(),
                owner: "storytold".into(),
                repository: "fieldcraft".into(),
                result: Ok(vec![release(
                    "v0.11.0-nightly.20261223",
                    "2026-12-23T00:00:00Z",
                    vec![asset("fieldcraft-0.11.0-nightly.dmg", 10)],
                )]),
            },
            RepositoryReleases {
                provider: "github".into(),
                owner: "storytold".into(),
                repository: "wordcraft".into(),
                result: Ok(vec![
                    release(
                        "v0.23.0-nightly.20261229",
                        "2026-12-29T00:00:00Z",
                        vec![asset("wordcraft-0.23.0-nightly.dmg", 10)],
                    ),
                    release(
                        "v0.22.0",
                        "2026-12-23T00:00:00Z",
                        vec![asset("wordcraft-0.22.0.dmg", 10)],
                    ),
                ]),
            },
        ];
        let presentations = build_release_presentations(temp.path(), &repos, "dmg");
        assert!(presentations[0].is_prerelease);
        assert_eq!(
            presentations[0].latest_tag.as_deref(),
            Some("v0.11.0-nightly.20261223")
        );
        assert!(!presentations[1].is_prerelease);
        assert_eq!(presentations[1].latest_tag.as_deref(), Some("v0.22.0"));
    }
}
