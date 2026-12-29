use super::{WorkspaceAsset, WorkspaceRelease};
use crate::HttpGitHubGateway;
use release_desk_core::port::GitHubGateway;
use release_desk_core::project::AccountLogin;
use release_desk_core::repository::{GitHubRepositoryId, RepositoryIdentity, RepositoryName};
use serde::Deserialize;
use std::path::Path;
use std::time::Duration;

/// Fetch release history. Unsupported providers return an error, not an empty list.
pub fn fetch_releases(
    provider: &str,
    owner: &str,
    name: &str,
    token: Option<String>,
) -> Result<Vec<WorkspaceRelease>, String> {
    match provider {
        "github" | "local" => {
            if owner.is_empty() {
                return Err(format!("Owner is missing for repository {name}."));
            }
            let repo = RepositoryIdentity {
                id: GitHubRepositoryId::from_u64(0),
                owner: AccountLogin::new(owner).map_err(|e| e.to_string())?,
                name: RepositoryName::new(name).map_err(|e| e.to_string())?,
            };
            match HttpGitHubGateway::new(token).fetch_releases(&repo) {
                Ok(releases) => Ok(releases.into_iter().map(WorkspaceRelease::from).collect()),
                Err(e) => {
                    if provider == "local" {
                        Err(format!("No releases found for local repository {name}."))
                    } else {
                        Err(e.to_string())
                    }
                }
            }
        }
        "gitlab" => fetch_gitlab_releases(owner, name, token.as_deref()),
        "bitbucket" => {
            crate::provider_releases::fetch_bitbucket_downloads(owner, name, token.as_deref(), None)
        }
        "gitea" => crate::provider_releases::fetch_forge_releases(
            "https://gitea.com/",
            owner,
            name,
            token.as_deref(),
        ),
        "forgejo" | "codeberg" => crate::provider_releases::fetch_forge_releases(
            "https://codeberg.org/",
            owner,
            name,
            token.as_deref(),
        ),
        _ => Err(format!(
            "Release fetching is not yet supported for {provider}."
        )),
    }
}

/// Try to load releases from local `.release-desk/data.json` or `data.json` if available.
pub fn load_snapshot_releases(
    project_dir: &Path,
    repo_name: &str,
) -> Option<Vec<WorkspaceRelease>> {
    let dot_rd = project_dir.join(".release-desk").join("data.json");
    let root_data = project_dir.join("data.json");
    let target = if dot_rd.is_file() {
        Some(dot_rd)
    } else if root_data.is_file() {
        Some(root_data)
    } else {
        None
    }?;

    let content = std::fs::read_to_string(target).ok()?;
    let snapshot = release_desk_core::parse_snapshot(&content).ok()?;
    let repo = snapshot
        .repos
        .into_iter()
        .find(|r| r.name.eq_ignore_ascii_case(repo_name))?;

    let releases = repo.releases?;
    if releases.nodes.is_empty() {
        return None;
    }

    Some(
        releases
            .nodes
            .into_iter()
            .map(WorkspaceRelease::from)
            .collect(),
    )
}

/// Fetch release history with snapshot discovery fallback.
pub fn fetch_releases_with_project(
    provider: &str,
    owner: &str,
    name: &str,
    token: Option<String>,
    project_dir: Option<&Path>,
) -> Result<Vec<WorkspaceRelease>, String> {
    fetch_releases_with_project_host(provider, owner, name, token, project_dir, None, None)
}

/// Fetch release metadata using a configured host for self-hosted forges.
#[allow(clippy::too_many_arguments)]
pub fn fetch_releases_with_project_host(
    provider: &str,
    owner: &str,
    name: &str,
    token: Option<String>,
    project_dir: Option<&Path>,
    host: Option<&str>,
    username: Option<&str>,
) -> Result<Vec<WorkspaceRelease>, String> {
    if let Some(dir) = project_dir {
        if let Some(snapshot_rels) = load_snapshot_releases(dir, name) {
            return Ok(snapshot_rels);
        }
    }
    match provider {
        "custom" => {
            return crate::provider_releases::fetch_forge_releases(
                host.ok_or("Set the custom provider's HTTPS address to fetch releases.")?,
                owner,
                name,
                token.as_deref(),
            );
        }
        "forgejo" => {
            return crate::provider_releases::fetch_forge_releases(
                host.ok_or("Set the Forgejo server's HTTPS address to fetch releases.")?,
                owner,
                name,
                token.as_deref(),
            );
        }
        "bitbucket" => {
            return crate::provider_releases::fetch_bitbucket_downloads(
                owner,
                name,
                token.as_deref(),
                username,
            );
        }
        _ => {}
    }
    fetch_releases(provider, owner, name, token)
}

#[derive(Deserialize)]
pub(super) struct GitLabLink {
    pub(super) name: String,
    pub(super) url: String,
    #[serde(default)]
    pub(super) direct_asset_url: Option<String>,
}
#[derive(Deserialize)]
pub(super) struct GitLabAssets {
    #[serde(default)]
    pub(super) links: Vec<GitLabLink>,
}
#[derive(Deserialize)]
pub(super) struct GitLabRelease {
    tag_name: String,
    description: Option<String>,
    released_at: Option<String>,
    pub(super) assets: GitLabAssets,
}

impl From<GitLabRelease> for WorkspaceRelease {
    fn from(release: GitLabRelease) -> Self {
        Self {
            tag_name: release.tag_name,
            description: release.description,
            is_draft: false,
            is_prerelease: None,
            published_at: release.released_at,
            assets: release
                .assets
                .links
                .into_iter()
                .map(|link| WorkspaceAsset {
                    name: link.name,
                    download_url: link.url,
                    size: None,
                })
                .collect(),
        }
    }
}

pub(super) fn gitlab_releases_url(owner: &str, name: &str) -> Result<reqwest::Url, String> {
    if owner.trim().is_empty()
        || name.trim().is_empty()
        || owner.chars().chain(name.chars()).any(char::is_control)
    {
        return Err("Invalid GitLab project path.".into());
    }
    let mut url =
        reqwest::Url::parse("https://gitlab.com/api/v4/projects/").map_err(|e| e.to_string())?;
    url.path_segments_mut()
        .map_err(|_| "Invalid GitLab API URL.")?
        .pop_if_empty()
        .push(&format!("{owner}/{name}"))
        .push("releases");
    Ok(url)
}

fn fetch_gitlab_releases(
    owner: &str,
    name: &str,
    token: Option<&str>,
) -> Result<Vec<WorkspaceRelease>, String> {
    let url = gitlab_releases_url(owner, name)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("Release-Desk/1.0")
        .build()
        .map_err(|e| format!("Cannot create GitLab client: {e}"))?;
    fetch_gitlab_pages(|page| {
        let mut request = client
            .get(url.clone())
            .query(&[("per_page", 100), ("page", page)]);
        if let Some(token) = token.filter(|token| !token.trim().is_empty()) {
            request = request.bearer_auth(token);
        }
        let response = request
            .send()
            .map_err(|e| format!("GitLab release request failed on page {page}: {e}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "GitLab release request failed on page {page}: HTTP {}",
                response.status()
            ));
        }
        response
            .json()
            .map_err(|e| format!("Invalid GitLab release data on page {page}: {e}"))
    })
}

pub(super) fn fetch_gitlab_pages(
    mut fetch: impl FnMut(u32) -> Result<Vec<GitLabRelease>, String>,
) -> Result<Vec<WorkspaceRelease>, String> {
    let mut releases = Vec::new();
    let mut page = 1u32;
    loop {
        let results = fetch(page)?;
        let done = results.len() < 100;
        releases.extend(results.into_iter().map(WorkspaceRelease::from));
        if done {
            break;
        }
        page = page
            .checked_add(1)
            .ok_or("Too many GitLab release pages.")?;
    }
    Ok(releases)
}
