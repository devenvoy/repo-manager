use crate::repository_git::paths::{targets, validate_target_path};
use crate::repository_git::{RepositoryStatus, RepositoryTarget};
use crate::workspace::WorkspaceProject;
use release_desk_git::{
    CloneProgress, CloneStatus, DestinationKind, GitClient, GitCommit, GitCredentialContext,
    SyncOutcome, classify_destination,
};
use std::path::Path;
use std::sync::atomic::AtomicBool;

pub(crate) fn git_client(target: &RepositoryTarget) -> Result<GitClient, String> {
    let mut client = GitClient::new();
    if target.provider == "aws_codecommit" {
        let remote = url::Url::parse(&target.url)
            .map_err(|_| "CodeCommit requires a valid HTTPS clone URL".to_string())?;
        let host = remote
            .host_str()
            .ok_or("CodeCommit clone URL has no host")?;
        let expected_host = target
            .endpoint
            .as_deref()
            .map(|region| format!("git-codecommit.{region}.amazonaws.com"))
            .ok_or("CodeCommit project has no AWS region")?;
        if remote.scheme() != "https"
            || host != expected_host
            || !remote.username().is_empty()
            || remote.password().is_some()
        {
            return Err("CodeCommit clone URL is not a supported AWS HTTPS remote".into());
        }
        return Ok(client.with_codecommit_credentials());
    }
    if let Some(reference) = &target.credential_ref {
        let remote = url::Url::parse(&target.url)
            .map_err(|_| "Selected credential requires a valid HTTPS clone URL".to_string())?;
        if remote.scheme() != "https"
            || !remote.username().is_empty()
            || remote.password().is_some()
        {
            return Err(
                "Selected credential requires an HTTPS clone URL without embedded credentials"
                    .into(),
            );
        }
        let host = remote.host_str().ok_or("Clone URL has no host")?;
        let configured_origin = target
            .endpoint
            .as_deref()
            .and_then(|endpoint| url::Url::parse(endpoint).ok())
            .map(|endpoint| endpoint.origin());
        let valid_host = match target.provider.as_str() {
            "github" => host == "github.com",
            "gitlab" => host == "gitlab.com",
            "bitbucket" => host == "bitbucket.org",
            "gitea" => host == "gitea.com",
            "codeberg" => host == "codeberg.org",
            "azure_devops" => host == "dev.azure.com" || host.ends_with(".visualstudio.com"),
            "forgejo" | "custom" => configured_origin.as_ref() == Some(&remote.origin()),
            _ => false,
        };
        if !valid_host {
            return Err("Clone host does not match the selected provider".into());
        }
        if reference.starts_with("gcm:") {
            let provider = crate::workspace::ProviderChoice::from_source_provider(&target.provider);
            if provider.credential_manager_host() != Some(host)
                || provider
                    .credential_manager_reference(target.endpoint.as_deref())
                    .as_deref()
                    != Some(reference.as_str())
            {
                return Err("Git Credential Manager account belongs to another host".into());
            }
            return Ok(client.with_credential_manager());
        }
        let username = match target.provider.as_str() {
            "github" => "x-access-token",
            "gitlab" => "oauth2",
            "bitbucket" if reference.starts_with("oauth_") => "x-token-auth",
            "bitbucket" => "x-bitbucket-api-token-auth",
            "azure_devops" => "release-desk",
            _ => target.account.as_str(),
        };
        let executable = std::env::current_exe()
            .map_err(|error| format!("Cannot locate Git credential helper: {error}"))?;
        let authority = remote
            .port()
            .map_or_else(|| host.to_string(), |port| format!("{host}:{port}"));
        let credential = GitCredentialContext::for_provider(
            executable,
            reference.clone(),
            &target.url,
            &authority,
            username,
        )
        .map_err(|error| error.to_string())?;
        client = client.with_credential(credential);
    }
    Ok(client)
}

/// Clone one selected repository target atomically with progress and cancellation support.
pub fn clone_target_with_progress(
    target: &RepositoryTarget,
    allow_repair_empty_git: bool,
    cancelled: &AtomicBool,
    on_progress: impl FnMut(CloneProgress),
) -> Result<SyncOutcome, String> {
    validate_target_path(&target.project_root, &target.path)?;
    git_client(target)?
        .clone_atomic_cancellable(
            &target.project_root,
            &target.url,
            &target.path,
            &target.branch,
            allow_repair_empty_git,
            cancelled,
            on_progress,
        )
        .map_err(|error| error.to_string())
}

/// Clone one selected repository target.
pub fn clone_target(target: &RepositoryTarget) -> Result<SyncOutcome, String> {
    clone_target_with_progress(target, false, &AtomicBool::new(false), |_| {})
}

/// Clone one selected repository after revalidating the project and destination.
/// This never updates an existing non-empty directory. Run on a background thread.
pub fn clone_selected(
    project: &WorkspaceProject,
    source_index: usize,
    repo_index: usize,
) -> Result<SyncOutcome, String> {
    let target = targets(project)?
        .into_iter()
        .find(|target| target.source_index == source_index && target.repo_index == repo_index)
        .ok_or_else(|| "Repository is no longer selected".to_string())?;
    clone_target(&target)
}

/// Inspect local state without network access.
pub fn inspect(target: &RepositoryTarget) -> RepositoryStatus {
    crate::modules::repo_cache::record_project_fs_access();
    let destination = classify_destination(&target.project_root, &target.path);
    let state = match &destination {
        DestinationKind::Unreadable(error) => Err(error.clone()),
        DestinationKind::Symlink(_) => Err("Repository path is a symbolic link".into()),
        _ => validate_target_path(&target.project_root, &target.path).and_then(|()| {
            GitClient::new()
                .inspect(&target.path, &target.branch)
                .map_err(|e| e.to_string())
        }),
    };
    RepositoryStatus {
        key: target.key.clone(),
        destination,
        state,
        fetched: false,
    }
}

/// Inspect local ref state (`HEAD`, branch, `origin/<branch>`, ahead/behind) without running a
/// full working-tree `git status` scan. Used right after a verified clean pull/fast-forward.
pub fn inspect_refs_status(target: &RepositoryTarget) -> RepositoryStatus {
    crate::modules::repo_cache::record_project_fs_access();
    let destination = classify_destination(&target.project_root, &target.path);
    let state = match &destination {
        DestinationKind::Unreadable(error) => Err(error.clone()),
        DestinationKind::Symlink(_) => Err("Repository path is a symbolic link".into()),
        _ => validate_target_path(&target.project_root, &target.path).and_then(|()| {
            GitClient::new()
                .inspect_refs_only(&target.path, &target.branch)
                .map(|(state, _, _)| state)
                .map_err(|e| e.to_string())
        }),
    };
    RepositoryStatus {
        key: target.key.clone(),
        destination,
        state,
        fetched: false,
    }
}

/// Fetch remote refs and inspect; never changes the working tree.
pub fn check_for_updates(target: &RepositoryTarget) -> RepositoryStatus {
    crate::modules::repo_cache::record_project_fs_access();
    let destination = classify_destination(&target.project_root, &target.path);
    let state = match &destination {
        DestinationKind::Unreadable(error) => Err(error.clone()),
        DestinationKind::Symlink(_) => Err("Repository path is a symbolic link".into()),
        _ => validate_target_path(&target.project_root, &target.path).and_then(|()| {
            git_client(target)?
                .fetch_verified(&target.url, &target.path, &target.branch)
                .map_err(|e| e.to_string())
        }),
    };
    let fetched = state
        .as_ref()
        .is_ok_and(|s| !matches!(s.status, CloneStatus::NotCloned | CloneStatus::Error));
    RepositoryStatus {
        key: target.key.clone(),
        destination,
        state,
        fetched,
    }
}

/// Fetch and fast-forward default branch; clones if missing.
pub fn update(target: &RepositoryTarget) -> Result<SyncOutcome, String> {
    validate_target_path(&target.project_root, &target.path)?;
    let git = git_client(target)?;
    let state = git
        .inspect(&target.path, &target.branch)
        .map_err(|e| e.to_string())?;
    if state.status == CloneStatus::NotCloned {
        return git
            .clone_only(&target.url, &target.path, &target.branch)
            .map_err(|e| e.to_string());
    }
    git.sync_existing(&target.url, &target.path, &target.branch)
        .map_err(|e| e.to_string())
}

/// Pull an existing checkout without creating a missing repository.
pub fn pull_existing(target: &RepositoryTarget) -> Result<SyncOutcome, String> {
    validate_target_path(&target.project_root, &target.path)?;
    git_client(target)?
        .sync_existing(&target.url, &target.path, &target.branch)
        .map_err(|error| error.to_string())
}

/// Run a pull that can terminate an active Git fetch or fast-forward process.
pub fn pull_existing_cancellable(
    target: &RepositoryTarget,
    cancelled: &std::sync::atomic::AtomicBool,
    progress: impl FnMut(&'static str),
) -> Result<SyncOutcome, String> {
    validate_target_path(&target.project_root, &target.path)?;
    git_client(target)?
        .sync_existing_cancellable(
            &target.url,
            &target.path,
            &target.branch,
            cancelled,
            progress,
        )
        .map_err(|error| error.to_string())
}

/// Read recent commits from a local repository clone.
pub fn load_recent_commits(target_path: &Path, count: usize) -> Vec<GitCommit> {
    GitClient::new()
        .recent_commits(target_path, count)
        .unwrap_or_default()
}
