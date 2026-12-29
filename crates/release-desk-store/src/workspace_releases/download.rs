use super::fetch::{GitLabLink, GitLabRelease, gitlab_releases_url};
use super::local::{component, storage_component};
use super::shelf::{
    copy_verified_with_progress, ensure_project_dir, rotate_previous_build, write_shelf_manifest,
};
use super::{
    ASYNC_PROGRESS_MIN_BYTES, ASYNC_PROGRESS_MIN_INTERVAL, fast_public_async_client,
    fast_public_blocking_client, release_asset_type,
};
use serde::Deserialize;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Download a public HTTPS asset into a project, without overwriting an existing file.
/// A temporary file is removed on failure and the supplied size is verified.
pub fn download_asset(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    url: &str,
    expected_size: Option<u64>,
) -> Result<PathBuf, String> {
    download_asset_with_progress(
        project,
        owner,
        repo,
        tag,
        name,
        url,
        expected_size,
        &mut |_, _| Ok(()),
    )
}

/// Download a public asset and report the number of verified bytes received.
#[allow(clippy::too_many_arguments)]
pub fn download_asset_with_progress(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    url: &str,
    expected_size: Option<u64>,
    on_progress: &mut dyn FnMut(u64, Option<u64>) -> Result<(), String>,
) -> Result<PathBuf, String> {
    let parsed = safe_download_url(url)?;
    let client = fast_public_blocking_client()?;
    let mut response = client
        .get(parsed)
        .send()
        .map_err(|e| format!("Download failed: {}", e.without_url()))?;
    if !response.status().is_success() {
        return Err(format!(
            "Download failed: HTTP {}. Private assets may require authentication.",
            response.status()
        ));
    }
    let expected_size = expected_size.or_else(|| response.content_length());
    save_asset_with_progress(
        project,
        owner,
        repo,
        tag,
        name,
        expected_size,
        &mut response,
        on_progress,
    )
}

/// Download a public asset asynchronously, reporting throttled progress and polling cancellation
/// while waiting for the network. The temporary file is dropped on cancellation or failure.
#[allow(clippy::too_many_arguments)]
pub async fn download_asset_cancellable_with_progress(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    url: &str,
    expected_size: Option<u64>,
    cancelled: &std::sync::atomic::AtomicBool,
    on_progress: &mut dyn FnMut(u64, Option<u64>) -> Result<(), String>,
) -> Result<PathBuf, String> {
    use std::sync::atomic::Ordering;

    if cancelled.load(Ordering::Acquire) {
        return Err("Download cancelled.".into());
    }
    let parsed = safe_download_url(url)?;
    let owner = storage_component(owner)?;
    let tag = storage_component(tag)?;
    let repo_component = component(repo)?;
    let name_component = component(name)?;
    let client = fast_public_async_client()?;
    let mut response = client
        .get(parsed)
        .send()
        .await
        .map_err(|error| format!("Download failed: {}", error.without_url()))?;
    if !response.status().is_success() {
        return Err(format!(
            "Download failed: HTTP {}. Private assets may require authentication.",
            response.status()
        ));
    }

    let expected_size = expected_size.or_else(|| response.content_length());
    let root = project
        .canonicalize()
        .map_err(|error| format!("Cannot access project folder: {error}"))?;
    let asset_type = release_asset_type(name);
    let folder = match asset_type {
        Some(kind) => ensure_project_dir(&root, &[kind.folder])?,
        None => ensure_project_dir(
            &root,
            &[".release-desk", "installers", &owner, repo_component, &tag],
        )?,
    };
    let mut temp = tempfile::NamedTempFile::new_in(&folder)
        .map_err(|error| format!("Cannot create temporary download: {error}"))?;
    let mut writer = BufWriter::with_capacity(512 * 1024, &mut temp);
    let mut received = 0u64;
    let mut last_reported_bytes = 0u64;
    let mut last_reported_at = Instant::now();
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Download cancelled.".into());
        }
        let mut pending_chunk = std::pin::pin!(response.chunk());
        let chunk_result = loop {
            match tokio::time::timeout(Duration::from_millis(100), &mut pending_chunk).await {
                Ok(result) => break result,
                Err(_) if cancelled.load(Ordering::Acquire) => {
                    return Err("Download cancelled.".into());
                }
                // Keep polling the same body read; recreating it can interrupt response progress.
                Err(_) => continue,
            }
        };
        let chunk = match chunk_result {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(error) => return Err(format!("Download interrupted: {}", error.without_url())),
        };
        received = received
            .checked_add(chunk.len() as u64)
            .ok_or("Download size overflow.")?;
        if expected_size.is_some_and(|size| received > size) {
            return Err("Download exceeded the expected asset size.".into());
        }
        writer
            .write_all(&chunk)
            .map_err(|error| format!("Cannot save download: {error}"))?;
        if received.saturating_sub(last_reported_bytes) >= ASYNC_PROGRESS_MIN_BYTES
            || last_reported_at.elapsed() >= ASYNC_PROGRESS_MIN_INTERVAL
            || expected_size == Some(received)
        {
            last_reported_bytes = received;
            last_reported_at = Instant::now();
            on_progress(received, expected_size)?;
        }
    }
    if received != last_reported_bytes || received == 0 {
        on_progress(received, expected_size)?;
    }
    if let Some(size) = expected_size
        && received != size
    {
        return Err(format!(
            "Download size mismatch: expected {size} bytes, received {received}."
        ));
    }
    if cancelled.load(Ordering::Acquire) {
        return Err("Download cancelled.".into());
    }
    writer
        .flush()
        .map_err(|error| format!("Cannot flush download: {error}"))?;
    drop(writer);
    temp.flush()
        .map_err(|error| format!("Cannot flush download: {error}"))?;

    let destination = folder.join(name_component);
    let archived = if let Some(kind) = asset_type {
        rotate_previous_build(&root, &folder, kind, repo, &tag, name_component)?
    } else {
        Vec::new()
    };
    temp.persist(&destination)
        .map_err(|error| format!("Cannot save download: {}", error.error))?;
    if let Some(kind) = asset_type {
        write_shelf_manifest(&root, kind, repo, &tag, name_component, &archived)?;
    }
    Ok(destination)
}

/// Download a GitHub release asset with a token. The token is sent only to the
/// fixed GitHub API host, never to the redirected download host.
#[allow(clippy::too_many_arguments)]
pub fn download_github_asset(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    expected_size: Option<u64>,
    token: &str,
) -> Result<PathBuf, String> {
    download_github_asset_with_progress(
        project,
        owner,
        repo,
        tag,
        name,
        expected_size,
        token,
        &mut |_, _| Ok(()),
    )
}

/// Download a private GitHub asset with progress reporting.
#[allow(clippy::too_many_arguments)]
pub fn download_github_asset_with_progress(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    expected_size: Option<u64>,
    token: &str,
    on_progress: &mut dyn FnMut(u64, Option<u64>) -> Result<(), String>,
) -> Result<PathBuf, String> {
    if token.trim().is_empty() {
        return Err("GitHub authentication is required.".into());
    }
    component(owner)?;
    component(repo)?;
    component(name)?;
    storage_component(tag)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent("Release-Desk/1.0")
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let mut url = reqwest::Url::parse("https://api.github.com/").map_err(|e| e.to_string())?;
    url.path_segments_mut()
        .map_err(|_| "Invalid GitHub API URL.")?
        .pop_if_empty()
        .extend(["repos", owner, repo, "releases", "tags", tag]);
    let response = client
        .get(url)
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("GitHub release lookup failed: {}", e.without_url()))?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub release lookup failed: HTTP {}",
            response.status()
        ));
    }
    let release: GitHubAssetList = response
        .json()
        .map_err(|e| format!("Could not read GitHub release: {e}"))?;
    let asset_id = find_github_asset(&release, name, expected_size)?;
    let mut asset_url =
        reqwest::Url::parse("https://api.github.com/").map_err(|e| e.to_string())?;
    asset_url
        .path_segments_mut()
        .map_err(|_| "Invalid GitHub API URL.")?
        .pop_if_empty()
        .extend([
            "repos",
            owner,
            repo,
            "releases",
            "assets",
            &asset_id.to_string(),
        ]);
    let mut response = client
        .get(asset_url)
        .bearer_auth(token)
        .header("Accept", "application/octet-stream")
        .send()
        .map_err(|e| format!("GitHub asset request failed: {}", e.without_url()))?;
    let redirected = response.status().is_redirection();
    if redirected {
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .ok_or("GitHub did not supply a download location.")?
            .to_str()
            .map_err(|_| "Invalid download location.")?;
        let url = safe_download_url(location)?;
        // A separate unauthenticated client follows storage redirects. It never receives the token.
        let public_client = fast_public_blocking_client()?;
        response = public_client
            .get(url)
            .send()
            .map_err(|e| format!("Download failed: {}", e.without_url()))?;
    }
    if !response.status().is_success() {
        return Err(format!(
            "GitHub asset download failed: HTTP {}",
            response.status()
        ));
    }
    if !redirected
        && response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("application/json"))
    {
        return Err("GitHub returned asset metadata instead of a file.".into());
    }
    let expected_size = expected_size.or_else(|| response.content_length());
    save_asset_with_progress(
        project,
        owner,
        repo,
        tag,
        name,
        expected_size,
        &mut response,
        on_progress,
    )
}

/// Download a private GitLab asset through its authenticated direct release link.
/// The token is sent only to gitlab.com; redirects to external hosts never receive it.
/// Links without GitLab direct asset URLs cannot be downloaded with this method.
#[allow(clippy::too_many_arguments)]
pub fn download_gitlab_asset(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    original_url: &str,
    expected_size: Option<u64>,
    token: &str,
) -> Result<PathBuf, String> {
    download_gitlab_asset_with_progress(
        project,
        owner,
        repo,
        tag,
        name,
        original_url,
        expected_size,
        token,
        &mut |_, _| Ok(()),
    )
}

/// Download a private GitLab asset with progress reporting.
#[allow(clippy::too_many_arguments)]
pub fn download_gitlab_asset_with_progress(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    original_url: &str,
    expected_size: Option<u64>,
    token: &str,
    on_progress: &mut dyn FnMut(u64, Option<u64>) -> Result<(), String>,
) -> Result<PathBuf, String> {
    if token.trim().is_empty() {
        return Err("GitLab authentication is required.".into());
    }
    component(repo)?;
    component(name)?;
    storage_component(owner)?;
    storage_component(tag)?;
    let mut lookup = gitlab_releases_url(owner, repo)?;
    lookup
        .path_segments_mut()
        .map_err(|_| "Invalid GitLab API URL.")?
        .push(tag);
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent("Release-Desk/1.0")
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(lookup)
        .bearer_auth(token)
        .send()
        .map_err(|e| format!("GitLab release lookup failed: {}", e.without_url()))?;
    if !response.status().is_success() {
        return Err(format!(
            "GitLab release lookup failed: HTTP {}",
            response.status()
        ));
    }
    let release: GitLabRelease = response
        .json()
        .map_err(|e| format!("Could not read GitLab release: {e}"))?;
    let mut url = gitlab_direct_url(&release.assets.links, name, original_url)?;
    let mut authenticated = true;
    for _ in 0..10 {
        let mut request = client.get(url.clone());
        if authenticated && trusted_gitlab_host(&url) {
            request = request.bearer_auth(token);
        } else {
            authenticated = false;
        }
        let mut response = request
            .send()
            .map_err(|e| format!("GitLab asset request failed: {}", e.without_url()))?;
        if response.status().is_redirection() {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .ok_or("GitLab did not supply a download location.")?
                .to_str()
                .map_err(|_| "Invalid download location.")?;
            let next = url
                .join(location)
                .map_err(|_| "Invalid download location.")?;
            url = safe_download_url(next.as_str())?;
            authenticated = redirect_keeps_gitlab_auth(authenticated, &url);
            continue;
        }
        if !response.status().is_success() {
            return Err(format!(
                "GitLab asset download failed: HTTP {}",
                response.status()
            ));
        }
        if response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/html") || v.starts_with("application/json"))
        {
            return Err("GitLab returned a page or metadata instead of a file.".into());
        }
        let expected_size = expected_size.or_else(|| response.content_length());
        return save_asset_with_progress(
            project,
            owner,
            repo,
            tag,
            name,
            expected_size,
            &mut response,
            on_progress,
        );
    }
    Err("Too many download redirects.".into())
}

/// Download a private provider asset. Credentials are sent only to that provider's
/// configured HTTPS host; redirects to storage hosts are followed without them.
#[allow(clippy::too_many_arguments)]
pub fn download_provider_asset_with_progress(
    project: &Path,
    provider: &str,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    original_url: &str,
    expected_size: Option<u64>,
    token: &str,
    username: Option<&str>,
    custom_host: Option<&str>,
    on_progress: &mut dyn FnMut(u64, Option<u64>) -> Result<(), String>,
) -> Result<PathBuf, String> {
    if provider == "aws_codecommit" {
        // CodeCommit has no release-asset endpoint. A repository declaration may
        // point to a short-lived signed S3 URL, which already carries its own auth.
        return download_asset_with_progress(
            project,
            owner,
            repo,
            tag,
            name,
            original_url,
            expected_size,
            on_progress,
        );
    }
    let trusted_base = match provider {
        "bitbucket" => "https://api.bitbucket.org/",
        "gitea" => "https://gitea.com/",
        "forgejo" | "codeberg" => "https://codeberg.org/",
        "azure_devops" => {
            let candidate = custom_host.unwrap_or("https://dev.azure.com/");
            let parsed = crate::provider_releases::safe_base(candidate)?;
            let host = parsed.host_str().ok_or("Azure DevOps host is missing.")?;
            if host != "dev.azure.com" && !host.ends_with(".visualstudio.com") {
                return Err("Azure DevOps host is not recognized.".into());
            }
            candidate
        }
        "custom" => custom_host.ok_or("Custom provider address is missing.")?,
        _ => {
            return Err(format!(
                "Private downloads require a {provider} artifact adapter."
            ));
        }
    };
    let trusted_origin = crate::provider_releases::safe_base(trusted_base)?.origin();
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Release-Desk/1.0")
        .build()
        .map_err(|e| e.to_string())?;
    let mut url = safe_download_url(original_url)?;
    for _ in 0..10 {
        let authenticated = url.origin() == trusted_origin;
        let mut request = client.get(url.clone());
        if authenticated {
            request = match provider {
                "gitea" | "forgejo" | "codeberg" | "custom" => {
                    request.header("Authorization", format!("token {token}"))
                }
                "azure_devops" => request.basic_auth("", Some(token)),
                _ => request.bearer_auth(token),
            };
        }
        let mut response = request
            .send()
            .map_err(|e| format!("Download failed: {}", e.without_url()))?;
        if authenticated
            && provider == "bitbucket"
            && response.status() == reqwest::StatusCode::UNAUTHORIZED
            && let Some(username) = username
        {
            response = client
                .get(url.clone())
                .basic_auth(username, Some(token))
                .send()
                .map_err(|e| format!("Download failed: {}", e.without_url()))?;
        }
        if response.status().is_redirection() {
            let next = response
                .headers()
                .get(reqwest::header::LOCATION)
                .ok_or("Download redirect has no destination.")?
                .to_str()
                .map_err(|_| "Invalid download redirect.")?;
            url = safe_download_url(
                url.join(next)
                    .map_err(|_| "Invalid download redirect.")?
                    .as_str(),
            )?;
            continue;
        }
        if !response.status().is_success() {
            return Err(format!("Download failed: HTTP {}", response.status()));
        }
        if response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| {
                value.starts_with("text/html") || value.starts_with("application/json")
            })
        {
            return Err("Provider returned a page instead of an installer.".into());
        }
        let expected_size = expected_size.or_else(|| response.content_length());
        return save_asset_with_progress(
            project,
            owner,
            repo,
            tag,
            name,
            expected_size,
            &mut response,
            on_progress,
        );
    }
    Err("Too many download redirects.".into())
}

pub(super) fn trusted_gitlab_host(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("gitlab.com")
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
}

pub(super) fn redirect_keeps_gitlab_auth(authenticated: bool, next: &reqwest::Url) -> bool {
    authenticated && trusted_gitlab_host(next)
}

pub(super) fn gitlab_direct_url(
    links: &[GitLabLink],
    name: &str,
    original_url: &str,
) -> Result<reqwest::Url, String> {
    let mut matches = links.iter().filter(|link| link.name == name);
    let link = matches
        .next()
        .ok_or("The asset is no longer present in this release.")?;
    if matches.next().is_some() {
        return Err("Release contains duplicate asset names.".into());
    }
    if link.url != original_url {
        return Err(
            "The asset changed since the release was loaded. Refresh and try again.".into(),
        );
    }
    let direct = link
        .direct_asset_url
        .as_deref()
        .ok_or("This asset has no GitLab direct download link; private download is unavailable.")?;
    let url = safe_download_url(direct)?;
    if !trusted_gitlab_host(&url) {
        return Err("GitLab returned an untrusted direct download location.".into());
    }
    Ok(url)
}

#[derive(Deserialize)]
pub(super) struct GitHubAssetList {
    assets: Vec<GitHubAssetInfo>,
}
#[derive(Deserialize)]
struct GitHubAssetInfo {
    id: u64,
    name: String,
    size: u64,
}

pub(super) fn find_github_asset(
    release: &GitHubAssetList,
    name: &str,
    expected: Option<u64>,
) -> Result<u64, String> {
    let mut matching = release.assets.iter().filter(|asset| asset.name == name);
    let asset = matching
        .next()
        .ok_or("The asset is no longer present in this release.")?;
    if matching.next().is_some() {
        return Err("Release contains duplicate asset names.".into());
    }
    if expected.is_some_and(|size| size != asset.size) {
        return Err(
            "The asset changed since the release was loaded. Refresh and try again.".into(),
        );
    }
    Ok(asset.id)
}

pub(super) fn safe_download_url(raw: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(raw).map_err(|_| "Invalid asset URL.")?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return Err("Only HTTPS asset URLs without embedded credentials are supported.".into());
    }
    Ok(url)
}

#[cfg(test)]
pub(super) fn save_asset(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    expected_size: Option<u64>,
    input: &mut impl Read,
) -> Result<PathBuf, String> {
    save_asset_with_progress(
        project,
        owner,
        repo,
        tag,
        name,
        expected_size,
        input,
        &mut |_, _| Ok(()),
    )
}

#[allow(clippy::too_many_arguments)]
fn save_asset_with_progress(
    project: &Path,
    owner: &str,
    repo: &str,
    tag: &str,
    name: &str,
    expected_size: Option<u64>,
    input: &mut impl Read,
    on_progress: &mut dyn FnMut(u64, Option<u64>) -> Result<(), String>,
) -> Result<PathBuf, String> {
    let root = project
        .canonicalize()
        .map_err(|e| format!("Cannot access project folder: {e}"))?;
    let owner = storage_component(owner)?;
    let tag = storage_component(tag)?;
    let repo_component = component(repo)?;
    let name_component = component(name)?;
    let asset_type = release_asset_type(name);

    let folder = match asset_type {
        Some(kind) => ensure_project_dir(&root, &[kind.folder])?,
        None => ensure_project_dir(
            &root,
            &[".release-desk", "installers", &owner, repo_component, &tag],
        )?,
    };
    let destination = folder.join(name_component);
    let mut temp = tempfile::NamedTempFile::new_in(&folder)
        .map_err(|e| format!("Cannot create temporary download: {e}"))?;
    copy_verified_with_progress(input, &mut temp, expected_size, on_progress)?;
    temp.flush()
        .map_err(|e| format!("Cannot flush download: {e}"))?;

    let mut archived = Vec::new();
    if let Some(kind) = asset_type {
        archived = rotate_previous_build(&root, &folder, kind, repo, tag.as_str(), name_component)?;
    }

    temp.persist(&destination)
        .map_err(|e| format!("Cannot save download: {}", e.error))?;

    if let Some(kind) = asset_type {
        write_shelf_manifest(&root, kind, repo, tag.as_str(), name_component, &archived)?;
    }
    Ok(destination)
}
