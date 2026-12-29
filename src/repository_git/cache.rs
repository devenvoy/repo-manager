use crate::repository_git::client::load_recent_commits;
use crate::repository_git::{RepositoryStatus, RepositoryTarget};
use release_desk_git::{CloneStatus, DestinationKind, GitClient, classify_destination};
use std::path::Path;

const AUTO_REFRESH_STALE_INDEX_COOLDOWN_SECS: u64 = 6 * 3600;

fn record_status_timing(
    client: &GitClient,
    repo_path: &Path,
    rec: &mut crate::modules::repo_cache::CachedRepoRecord,
    now: u64,
    elapsed_ms: f64,
    timed_out: bool,
    auto_refresh_stale_index: bool,
) {
    let index_bytes = std::fs::metadata(repo_path.join(".git/index")).map_or(0, |m| m.len());
    let expected_ms = (index_bytes as f64 / 4000.0).max(250.0) * 4.0;
    if timed_out {
        rec.status_slow_skipped = true;
        rec.status_slow_streak = rec.status_slow_streak.saturating_add(1);
        if rec.status_slow_streak >= 2 || index_bytes < 2 * 1024 * 1024 {
            rec.stale_index_suspected = true;
        }
    } else {
        rec.status_slow_skipped = false;
        if elapsed_ms > expected_ms.max(800.0) {
            rec.status_slow_streak = rec.status_slow_streak.saturating_add(1);
            if rec.status_slow_streak >= 2 {
                rec.stale_index_suspected = true;
            }
        } else {
            rec.status_slow_streak = 0;
            rec.stale_index_suspected = false;
        }
    }
    if auto_refresh_stale_index
        && rec.stale_index_suspected
        && now.saturating_sub(rec.last_index_refresh_at.unwrap_or(0))
            >= AUTO_REFRESH_STALE_INDEX_COOLDOWN_SECS
        && let Ok(true) = client.refresh_index_if_unlocked(repo_path)
    {
        rec.last_index_refresh_at = Some(now);
        rec.stale_index_suspected = false;
        rec.status_slow_streak = 0;
    }
    if timed_out || rec.status == CloneStatus::Error {
        rec.stale_locks = release_desk_git::detect_stale_locks(repo_path)
            .into_iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
    } else {
        rec.stale_locks.clear();
    }
}

fn recompute_status_from_counts(
    ahead: Option<u32>,
    behind: Option<u32>,
    head_sha: Option<&str>,
    remote_sha: Option<&str>,
) -> Option<CloneStatus> {
    match (ahead, behind) {
        (Some(a), Some(b)) => Some(match (a > 0, b > 0) {
            (false, false) => CloneStatus::Current,
            (false, true) => CloneStatus::Behind,
            (true, false) => CloneStatus::Ahead,
            (true, true) => CloneStatus::Diverged,
        }),
        _ if head_sha.is_some() && head_sha == remote_sha => Some(CloneStatus::Current),
        _ => None,
    }
}

fn clear_stale_dirty_if_clean(
    client: &GitClient,
    repo_path: &Path,
    branch: &str,
    rec: &mut crate::modules::repo_cache::CachedRepoRecord,
    now: u64,
) {
    if rec.status != CloneStatus::Dirty {
        return;
    }
    // If untracked files were previously recorded, re-check them before clearing Dirty.
    if rec.has_untracked == Some(true) {
        match client.inspect_untracked_present(repo_path) {
            Ok(true) => return,
            Ok(false) => {
                rec.has_untracked = Some(false);
                rec.has_untracked_at = Some(now);
            }
            Err(_) => return,
        }
    }
    let next_status = recompute_status_from_counts(
        rec.ahead_count,
        rec.behind_count,
        rec.head_sha.as_deref(),
        rec.remote_sha.as_deref(),
    )
    .or_else(|| {
        client
            .inspect_refs_only(repo_path, branch)
            .ok()
            .map(|(state, ahead, behind)| {
                rec.ahead_count = ahead;
                rec.behind_count = behind;
                rec.head_sha = state.local_revision;
                rec.remote_sha = state.remote_revision;
                rec.branch = state.branch;
                state.status
            })
    });
    if let Some(status) = next_status
        && status != CloneStatus::Dirty
    {
        rec.status = status;
        rec.error_message = None;
    }
}

#[cfg(test)]
pub(crate) fn run_dirty_check_with_stale_policy(
    client: &GitClient,
    repo_path: &Path,
    rec: &mut crate::modules::repo_cache::CachedRepoRecord,
    now: u64,
    auto_refresh_stale_index: bool,
) -> bool {
    let branch = rec.branch.clone().unwrap_or_else(|| "main".to_string());
    run_dirty_check_with_branch(
        client,
        repo_path,
        &branch,
        rec,
        now,
        auto_refresh_stale_index,
    )
}

fn run_dirty_check_with_branch(
    client: &GitClient,
    repo_path: &Path,
    branch: &str,
    rec: &mut crate::modules::repo_cache::CachedRepoRecord,
    now: u64,
    auto_refresh_stale_index: bool,
) -> bool {
    let t0 = std::time::Instant::now();
    let mut timed_out = false;
    match client.inspect_tracked_dirty(repo_path) {
        Ok(dirty) => {
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            rec.dirty_tracked = Some(dirty);
            rec.dirty_tracked_at = Some(now);
            if !dirty {
                clear_stale_dirty_if_clean(client, repo_path, branch, rec, now);
            }
            record_status_timing(
                client,
                repo_path,
                rec,
                now,
                elapsed_ms,
                false,
                auto_refresh_stale_index,
            );
        }
        Err(release_desk_git::GitError::TimedOut { .. }) => {
            timed_out = true;
            record_status_timing(
                client,
                repo_path,
                rec,
                now,
                t0.elapsed().as_secs_f64() * 1000.0,
                true,
                auto_refresh_stale_index,
            );
        }
        Err(_) => {
            record_status_timing(
                client,
                repo_path,
                rec,
                now,
                t0.elapsed().as_secs_f64() * 1000.0,
                false,
                false,
            );
        }
    }
    timed_out
}

/// Incrementally revalidate one repository against its cached fingerprint (stat calls only when unchanged)
/// and run lock-free `-uno` tracked dirty check when requested. Returns `(record, timed_out)`.
pub fn revalidate_or_inspect_target(
    project_id: u128,
    target: &RepositoryTarget,
    cached: Option<&crate::modules::repo_cache::CachedRepoRecord>,
    check_dirty_tracked: bool,
    icon_map: &std::collections::HashMap<(String, String, String), std::path::PathBuf>,
    status_timeout: std::time::Duration,
) -> (crate::modules::repo_cache::CachedRepoRecord, bool) {
    revalidate_or_inspect_target_with_policy(
        project_id,
        target,
        cached,
        check_dirty_tracked,
        false,
        icon_map,
        status_timeout,
    )
}

fn detect_stale_lock_names(path: &Path) -> Vec<String> {
    release_desk_git::detect_stale_locks(path)
        .into_iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect()
}

/// Revalidate one repository with explicit opt-in `auto_refresh_stale_index` policy.
pub fn revalidate_or_inspect_target_with_policy(
    project_id: u128,
    target: &RepositoryTarget,
    cached: Option<&crate::modules::repo_cache::CachedRepoRecord>,
    check_dirty_tracked: bool,
    auto_refresh_stale_index: bool,
    icon_map: &std::collections::HashMap<(String, String, String), std::path::PathBuf>,
    status_timeout: std::time::Duration,
) -> (crate::modules::repo_cache::CachedRepoRecord, bool) {
    use crate::modules::repo_cache::{CachedRepoRecord, StoredFingerprint, now_unix_secs};
    crate::modules::repo_cache::record_project_fs_access();

    let now = now_unix_secs();
    let icon_key = (
        target.provider.to_ascii_lowercase(),
        target.key.owner.to_ascii_lowercase(),
        target.name.to_ascii_lowercase(),
    );
    let icon_path = icon_map
        .get(&icon_key)
        .cloned()
        .or_else(|| cached.and_then(|c| c.icon_path.clone()));

    let mut timed_out = false;
    let client = GitClient::new().with_timeout(status_timeout);
    if let Some(prev) = cached
        && prev.destination == DestinationKind::GitRepo
        && prev.fingerprint.is_some()
        && release_desk_git::path_looks_like_direct_git_repo(&target.project_root, &target.path)
    {
        let current_fp = release_desk_git::RepoFingerprint::capture(&target.path, &target.branch)
            .map(|fp| StoredFingerprint::from(&fp));
        if current_fp.is_some() && prev.fingerprint == current_fp {
            let mut updated = prev.clone();
            updated.icon_path = icon_path;
            updated.last_inspected_at = Some(now);
            updated.stale_locks = detect_stale_lock_names(&target.path);
            if check_dirty_tracked {
                timed_out = run_dirty_check_with_branch(
                    &client,
                    &target.path,
                    &target.branch,
                    &mut updated,
                    now,
                    auto_refresh_stale_index,
                );
            }
            return (updated, timed_out);
        }
    }

    let destination = classify_destination(&target.project_root, &target.path);
    if destination != DestinationKind::GitRepo {
        let status = match &destination {
            DestinationKind::Missing => CloneStatus::NotCloned,
            _ => CloneStatus::Error,
        };
        let err = match &destination {
            DestinationKind::Missing => None,
            DestinationKind::EmptyDir => Some("Empty directory at repository destination".into()),
            DestinationKind::NonGitDir => Some("Path is not a Git working tree".into()),
            DestinationKind::WrongRoot { .. } => {
                Some("Path is inside another Git working tree".into())
            }
            DestinationKind::Symlink(_) => Some("Repository path is a symbolic link".into()),
            DestinationKind::Unreadable(msg) => Some(msg.clone()),
            DestinationKind::GitRepo => unreachable!(),
        };
        return (
            CachedRepoRecord {
                project_id,
                key: target.key.clone(),
                destination,
                status,
                error_message: err,
                probed_remote_sha: cached.and_then(|c| c.probed_remote_sha.clone()),
                probe_failed_reason: cached.and_then(|c| c.probe_failed_reason.clone()),
                probe_issue: cached.and_then(|c| c.probe_issue.clone()),
                icon_path,
                latest_release_tag: cached.and_then(|c| c.latest_release_tag.clone()),
                latest_release_date: cached.and_then(|c| c.latest_release_date.clone()),
                latest_release_assets: cached
                    .map(|c| c.latest_release_assets.clone())
                    .unwrap_or_default(),
                installed_version: cached.and_then(|c| c.installed_version.clone()),
                last_inspected_at: Some(now),
                last_probed_at: cached.and_then(|c| c.last_probed_at),
                last_fetched_at: cached.and_then(|c| c.last_fetched_at),
                ..Default::default()
            },
            false,
        );
    }

    let current_fp = release_desk_git::RepoFingerprint::capture(&target.path, &target.branch)
        .map(|fp| StoredFingerprint::from(&fp));

    if check_dirty_tracked {
        let t0 = std::time::Instant::now();
        let rec = match client.inspect_refs_and_dirty_uno(&target.path, &target.branch) {
            Ok((state, ahead, behind, dirty)) => {
                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                let mut r = CachedRepoRecord {
                    project_id,
                    key: target.key.clone(),
                    destination: DestinationKind::GitRepo,
                    status: state.status,
                    branch: state.branch,
                    head_sha: state.local_revision,
                    remote_sha: state.remote_revision,
                    probed_remote_sha: cached.and_then(|c| c.probed_remote_sha.clone()),
                    ahead_count: ahead,
                    behind_count: behind,
                    error_message: state.message,
                    status_slow_skipped: false,
                    status_slow_streak: cached.map_or(0, |c| c.status_slow_streak),
                    stale_index_suspected: cached.is_some_and(|c| c.stale_index_suspected),
                    last_index_refresh_at: cached.and_then(|c| c.last_index_refresh_at),
                    stale_locks: detect_stale_lock_names(&target.path),
                    probe_failed_reason: cached.and_then(|c| c.probe_failed_reason.clone()),
                    probe_issue: cached.and_then(|c| c.probe_issue.clone()),
                    fetched: cached.is_some_and(|c| c.fetched),
                    dirty_tracked: Some(dirty),
                    dirty_tracked_at: Some(now),
                    has_untracked: None,
                    has_untracked_at: None,
                    recent_commits: cached.map(|c| c.recent_commits.clone()).unwrap_or_default(),
                    icon_path,
                    latest_release_tag: cached.and_then(|c| c.latest_release_tag.clone()),
                    latest_release_date: cached.and_then(|c| c.latest_release_date.clone()),
                    latest_release_assets: cached
                        .map(|c| c.latest_release_assets.clone())
                        .unwrap_or_default(),
                    installed_version: cached.and_then(|c| c.installed_version.clone()),
                    last_inspected_at: Some(now),
                    last_probed_at: cached.and_then(|c| c.last_probed_at),
                    last_fetched_at: cached.and_then(|c| c.last_fetched_at),
                    fingerprint: current_fp,
                };
                record_status_timing(
                    &client,
                    &target.path,
                    &mut r,
                    now,
                    elapsed_ms,
                    false,
                    auto_refresh_stale_index,
                );
                r
            }
            Err(err) => {
                if matches!(err, release_desk_git::GitError::TimedOut { .. }) {
                    timed_out = true;
                }
                let mut r = CachedRepoRecord {
                    project_id,
                    key: target.key.clone(),
                    destination: DestinationKind::GitRepo,
                    status: CloneStatus::Error,
                    error_message: Some(err.to_string()),
                    status_slow_skipped: timed_out,
                    status_slow_streak: cached.map_or(0, |c| c.status_slow_streak),
                    stale_index_suspected: cached.is_some_and(|c| c.stale_index_suspected),
                    last_index_refresh_at: cached.and_then(|c| c.last_index_refresh_at),
                    icon_path,
                    latest_release_tag: cached.and_then(|c| c.latest_release_tag.clone()),
                    latest_release_date: cached.and_then(|c| c.latest_release_date.clone()),
                    latest_release_assets: cached
                        .map(|c| c.latest_release_assets.clone())
                        .unwrap_or_default(),
                    installed_version: cached.and_then(|c| c.installed_version.clone()),
                    last_inspected_at: Some(now),
                    last_probed_at: cached.and_then(|c| c.last_probed_at),
                    last_fetched_at: cached.and_then(|c| c.last_fetched_at),
                    fingerprint: current_fp,
                    ..Default::default()
                };
                record_status_timing(
                    &client,
                    &target.path,
                    &mut r,
                    now,
                    t0.elapsed().as_secs_f64() * 1000.0,
                    timed_out,
                    auto_refresh_stale_index,
                );
                r
            }
        };
        return (rec, timed_out);
    }

    let rec = match client.inspect_refs_only(&target.path, &target.branch) {
        Ok((state, ahead, behind)) => CachedRepoRecord {
            project_id,
            key: target.key.clone(),
            destination: DestinationKind::GitRepo,
            status: state.status,
            branch: state.branch,
            head_sha: state.local_revision,
            remote_sha: state.remote_revision,
            probed_remote_sha: cached.and_then(|c| c.probed_remote_sha.clone()),
            ahead_count: ahead,
            behind_count: behind,
            error_message: state.message,
            status_slow_skipped: false,
            status_slow_streak: cached.map_or(0, |c| c.status_slow_streak),
            stale_index_suspected: cached.is_some_and(|c| c.stale_index_suspected),
            last_index_refresh_at: cached.and_then(|c| c.last_index_refresh_at),
            stale_locks: detect_stale_lock_names(&target.path),
            probe_failed_reason: cached.and_then(|c| c.probe_failed_reason.clone()),
            probe_issue: cached.and_then(|c| c.probe_issue.clone()),
            fetched: cached.is_some_and(|c| c.fetched),
            dirty_tracked: None,
            dirty_tracked_at: None,
            has_untracked: None,
            has_untracked_at: None,
            recent_commits: cached.map(|c| c.recent_commits.clone()).unwrap_or_default(),
            icon_path,
            latest_release_tag: cached.and_then(|c| c.latest_release_tag.clone()),
            latest_release_date: cached.and_then(|c| c.latest_release_date.clone()),
            latest_release_assets: cached
                .map(|c| c.latest_release_assets.clone())
                .unwrap_or_default(),
            installed_version: cached.and_then(|c| c.installed_version.clone()),
            last_inspected_at: Some(now),
            last_probed_at: cached.and_then(|c| c.last_probed_at),
            last_fetched_at: cached.and_then(|c| c.last_fetched_at),
            fingerprint: current_fp,
        },
        Err(err) => {
            if matches!(err, release_desk_git::GitError::TimedOut { .. }) {
                timed_out = true;
            }
            CachedRepoRecord {
                project_id,
                key: target.key.clone(),
                destination: DestinationKind::GitRepo,
                status: CloneStatus::Error,
                error_message: Some(err.to_string()),
                status_slow_skipped: timed_out,
                status_slow_streak: cached.map_or(0, |c| c.status_slow_streak),
                stale_index_suspected: cached.is_some_and(|c| c.stale_index_suspected),
                last_index_refresh_at: cached.and_then(|c| c.last_index_refresh_at),
                stale_locks: detect_stale_lock_names(&target.path),
                icon_path,
                latest_release_tag: cached.and_then(|c| c.latest_release_tag.clone()),
                latest_release_date: cached.and_then(|c| c.latest_release_date.clone()),
                latest_release_assets: cached
                    .map(|c| c.latest_release_assets.clone())
                    .unwrap_or_default(),
                installed_version: cached.and_then(|c| c.installed_version.clone()),
                last_inspected_at: Some(now),
                last_probed_at: cached.and_then(|c| c.last_probed_at),
                last_fetched_at: cached.and_then(|c| c.last_fetched_at),
                fingerprint: current_fp,
                ..Default::default()
            }
        }
    };
    (rec, timed_out)
}

/// Build a complete [`CachedRepoRecord`] from an already-computed [`RepositoryStatus`] so manual
/// checks, queued pulls, and refreshes update `statuses`, `presentations`, `cache_records`, and SQLite uniformly.
pub(crate) fn record_from_status(
    project_id: u128,
    target: &RepositoryTarget,
    status: &RepositoryStatus,
    cached: Option<&crate::modules::repo_cache::CachedRepoRecord>,
    icon_map: &std::collections::HashMap<(String, String, String), std::path::PathBuf>,
    load_commits: bool,
) -> crate::modules::repo_cache::CachedRepoRecord {
    use crate::modules::repo_cache::{
        CachedRepoRecord, StoredCommit, StoredFingerprint, now_unix_secs,
    };

    let now = now_unix_secs();
    let icon_key = (
        target.provider.to_ascii_lowercase(),
        target.key.owner.to_ascii_lowercase(),
        target.name.to_ascii_lowercase(),
    );
    let icon_path = icon_map
        .get(&icon_key)
        .cloned()
        .or_else(|| cached.and_then(|c| c.icon_path.clone()));
    let fingerprint = if status.destination == DestinationKind::GitRepo {
        release_desk_git::RepoFingerprint::capture(&target.path, &target.branch)
            .map(|fp| StoredFingerprint::from(&fp))
    } else {
        None
    };
    let client = GitClient::new().with_timeout(std::time::Duration::from_secs(10));

    match &status.state {
        Ok(cs) => {
            let (ahead_count, behind_count) = match (&cs.local_revision, &cs.remote_revision) {
                (Some(local), Some(remote)) if status.destination == DestinationKind::GitRepo => {
                    match cs.status {
                        CloneStatus::Current => (Some(0), Some(0)),
                        CloneStatus::NotCloned | CloneStatus::Error => (None, None),
                        _ if local == remote => (Some(0), Some(0)),
                        _ => match client.ahead_behind_counts(&target.path, local, remote) {
                            Ok((a, b)) => (Some(a), Some(b)),
                            Err(_) => (
                                cached.and_then(|c| c.ahead_count),
                                cached.and_then(|c| c.behind_count),
                            ),
                        },
                    }
                }
                _ => (None, None),
            };
            let recent_commits = if load_commits && status.destination == DestinationKind::GitRepo {
                load_recent_commits(&target.path, 15)
                    .into_iter()
                    .map(|c| StoredCommit {
                        hash: c.hash,
                        short_hash: c.short_hash,
                        author_name: c.author_name,
                        date: c.date,
                        message: c.message,
                    })
                    .collect()
            } else if status.destination == DestinationKind::GitRepo {
                cached
                    .filter(|c| c.head_sha == cs.local_revision)
                    .map(|c| c.recent_commits.clone())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let (
                probed_remote_sha,
                probe_failed_reason,
                probe_issue,
                last_probed_at,
                last_fetched_at,
            ) = if status.fetched {
                (cs.remote_revision.clone(), None, None, Some(now), Some(now))
            } else {
                (
                    cached.and_then(|c| c.probed_remote_sha.clone()),
                    cached.and_then(|c| c.probe_failed_reason.clone()),
                    cached.and_then(|c| c.probe_issue.clone()),
                    cached.and_then(|c| c.last_probed_at),
                    cached.and_then(|c| c.last_fetched_at),
                )
            };
            CachedRepoRecord {
                project_id,
                key: target.key.clone(),
                destination: status.destination.clone(),
                status: cs.status,
                branch: cs.branch.clone(),
                head_sha: cs.local_revision.clone(),
                remote_sha: cs.remote_revision.clone(),
                probed_remote_sha,
                ahead_count,
                behind_count,
                error_message: cs.message.clone(),
                status_slow_skipped: false,
                status_slow_streak: cached.map_or(0, |c| c.status_slow_streak),
                stale_index_suspected: cached.is_some_and(|c| c.stale_index_suspected),
                last_index_refresh_at: cached.and_then(|c| c.last_index_refresh_at),
                stale_locks: detect_stale_lock_names(&target.path),
                probe_failed_reason,
                probe_issue,
                fetched: status.fetched || cached.is_some_and(|c| c.fetched),
                dirty_tracked: Some(cs.status == CloneStatus::Dirty),
                dirty_tracked_at: Some(now),
                has_untracked: cached.and_then(|c| c.has_untracked),
                has_untracked_at: cached.and_then(|c| c.has_untracked_at),
                recent_commits,
                icon_path,
                latest_release_tag: cached.and_then(|c| c.latest_release_tag.clone()),
                latest_release_date: cached.and_then(|c| c.latest_release_date.clone()),
                latest_release_assets: cached
                    .map(|c| c.latest_release_assets.clone())
                    .unwrap_or_default(),
                installed_version: cached.and_then(|c| c.installed_version.clone()),
                last_inspected_at: Some(now),
                last_probed_at,
                last_fetched_at,
                fingerprint,
            }
        }
        Err(err) => CachedRepoRecord {
            project_id,
            key: target.key.clone(),
            destination: status.destination.clone(),
            status: CloneStatus::Error,
            error_message: Some(err.clone()),
            stale_locks: detect_stale_lock_names(&target.path),
            probe_failed_reason: if status.fetched {
                Some(err.clone())
            } else {
                cached.and_then(|c| c.probe_failed_reason.clone())
            },
            fetched: status.fetched || cached.is_some_and(|c| c.fetched),
            icon_path,
            latest_release_tag: cached.and_then(|c| c.latest_release_tag.clone()),
            latest_release_date: cached.and_then(|c| c.latest_release_date.clone()),
            latest_release_assets: cached
                .map(|c| c.latest_release_assets.clone())
                .unwrap_or_default(),
            installed_version: cached.and_then(|c| c.installed_version.clone()),
            last_inspected_at: Some(now),
            last_probed_at: if status.fetched {
                Some(now)
            } else {
                cached.and_then(|c| c.last_probed_at)
            },
            last_fetched_at: if status.fetched {
                Some(now)
            } else {
                cached.and_then(|c| c.last_fetched_at)
            },
            fingerprint,
            ..Default::default()
        },
    }
}
