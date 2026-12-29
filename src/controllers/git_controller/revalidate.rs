use super::GitActivity;
use crate::app::ReleaseDesk;
use crate::controllers::job_registry::{
    ProjectJobKind, RepoUpdate, RepoUpdateKind, StatusToast, WorkerDropGuard,
};
use crate::workspace_sources::RepoKey;
use gpui_kit::Context;
use std::collections::HashSet;

impl ReleaseDesk {
    pub(crate) fn schedule_revalidation(
        &mut self,
        project_id: u128,
        trigger: crate::modules::scheduler_service::TriggerKind,
        cx: &mut Context<Self>,
    ) {
        use crate::modules::remote_probe::{ProbeTarget, TieredRemoteProbe};
        use crate::modules::repo_cache::{StoredReleaseAsset, now_unix_secs};
        use crate::modules::scheduler_service::{
            TriggerKind, prioritize_probe_order, sort_slowest_first,
        };
        use std::collections::HashMap;

        let Some(project) = self.projects.iter().find(|p| p.id == project_id).cloned() else {
            return;
        };
        let cooldown = if matches!(trigger, TriggerKind::Focus | TriggerKind::Interval) {
            self.scheduler_config.focus_cooldown
        } else {
            std::time::Duration::from_secs(30)
        };
        if !self
            .trigger_coalescer
            .request(project_id, trigger, cooldown)
        {
            return;
        }
        let job_kind = if trigger == TriggerKind::Focus {
            ProjectJobKind::Inspect
        } else {
            ProjectJobKind::Check
        };
        let Some((job_id, cancel)) = self.jobs.begin_job(project_id, job_kind) else {
            self.trigger_coalescer.complete(project_id, trigger);
            return;
        };
        self.scheduler_batches_started += 1;

        let auto_fetch = self.settings.is_auto_fetch_enabled(project_id);
        let auto_refresh_stale_index = self
            .settings
            .is_auto_refresh_stale_index_enabled(project_id);
        let secret_store = self.secret_store.clone();
        let volume_limiter = self.volume_limiter.clone();
        let cache = self.repo_cache.clone();

        let run_remote = matches!(
            trigger,
            TriggerKind::Startup | TriggerKind::Interval | TriggerKind::ManualCheck
        );
        let initial_activity = if run_remote {
            GitActivity::Checking
        } else {
            GitActivity::Inspecting
        };

        let (existing_records, selected_key) = {
            let rt = self.jobs.project_mut(project_id);
            rt.activity = Some(initial_activity);
            rt.check_completed = 0;
            rt.check_total = 0;
            (rt.repo_records_cloned(), rt.selected_repository.clone())
        };

        let mut visible_keys: HashSet<RepoKey> = self
            .visible_repo_keys
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        if let Some(ref sel) = selected_key {
            visible_keys.insert(sel.clone());
        }
        let last_probed_map: HashMap<RepoKey, u64> = existing_records
            .iter()
            .filter_map(|(k, r)| r.last_probed_at.map(|t| (k.clone(), t)))
            .collect();

        let scoped_keys = visible_keys.clone();
        let filter_visible_only = matches!(trigger, TriggerKind::Focus | TriggerKind::Interval);

        if let Ok(mut initial_targets) = crate::repository_git::targets(&project) {
            if filter_visible_only {
                if !scoped_keys.is_empty() {
                    initial_targets.retain(|t| scoped_keys.contains(&t.key));
                } else {
                    initial_targets.truncate(6);
                }
            }
            let runtime = self.jobs.project_mut(project_id);
            runtime.check_total = initial_targets.len();
            runtime.pending = initial_targets.iter().map(|t| t.key.clone()).collect();
            cx.notify();
        }

        enum SchedEvent {
            ProgressModel {
                total_steps: usize,
                local_keys: HashSet<RepoKey>,
                remote_keys: HashSet<RepoKey>,
            },
            LocalRow(Box<crate::modules::repo_cache::CachedRepoRecord>),
            RemoteRow(Box<crate::modules::repo_cache::CachedRepoRecord>),
            ProbeBatch(Vec<(RepoKey, RepoUpdate)>),
            Error(String),
            Finished {
                ts: u64,
                offline: bool,
                failed_count: usize,
            },
            Aborted,
        }
        let (tx, rx) = std::sync::mpsc::channel::<SchedEvent>();
        let revision = self.workspace_revision;
        let _ = revision;

        std::thread::spawn(move || {
            let tx_guard = tx.clone();
            let mut guard = WorkerDropGuard::new(move || {
                let _ = tx_guard.send(SchedEvent::Aborted);
            });

            let mut targets = match crate::repository_git::targets(&project) {
                Ok(t) => t,
                Err(err) => {
                    guard.disarm();
                    let _ = tx.send(SchedEvent::Error(err));
                    return;
                }
            };
            if filter_visible_only {
                if !scoped_keys.is_empty() {
                    targets.retain(|t| scoped_keys.contains(&t.key));
                } else {
                    targets.truncate(6);
                }
            }

            if targets.is_empty() {
                guard.disarm();
                let _ = tx.send(SchedEvent::Finished {
                    ts: now_unix_secs(),
                    offline: false,
                    failed_count: 0,
                });
                return;
            }

            let icon_map =
                crate::modules::icon_agent::db::load_project_icons(Some(&project.directory));

            sort_slowest_first(&mut targets, |t| t.path.clone());
            let check_dirty = matches!(trigger, TriggerKind::Focus | TriggerKind::ManualCheck);
            let status_timeout = std::time::Duration::from_secs(10);

            let ordered_keys = prioritize_probe_order(
                &targets.iter().map(|t| t.key.clone()).collect::<Vec<_>>(),
                selected_key.as_ref(),
                &visible_keys,
                &last_probed_map,
            );
            let target_map: HashMap<RepoKey, _> =
                targets.iter().map(|t| (t.key.clone(), t)).collect();
            let ordered_targets: Vec<_> = ordered_keys
                .into_iter()
                .filter_map(|k| target_map.get(&k).copied())
                .collect();

            let (any_offline, failed_count) = if run_remote && auto_fetch {
                let remote_keys: HashSet<RepoKey> =
                    ordered_targets.iter().map(|t| t.key.clone()).collect();
                let _ = tx.send(SchedEvent::ProgressModel {
                    total_steps: ordered_targets.len(),
                    local_keys: HashSet::new(),
                    remote_keys,
                });
                let fetched = crate::modules::parallel::map_bounded_per_host(
                    &ordered_targets,
                    2,
                    1,
                    |t| crate::modules::scheduler_service::volume_key_for_path(&t.path),
                    |target| {
                        if cancel.load(std::sync::atomic::Ordering::Acquire) {
                            return None;
                        }
                        let st = crate::repository_git::check_for_updates(target);
                        let key = st.key.clone();
                        let had_err = st.state.is_err();
                        let rec = crate::repository_git::record_from_status(
                            project_id,
                            target,
                            &st,
                            existing_records.get(&key),
                            &icon_map,
                            selected_key.as_ref() == Some(&key),
                        );
                        let _ = tx.send(SchedEvent::RemoteRow(Box::new(rec)));
                        Some(had_err)
                    },
                );
                let failed = fetched.into_iter().flatten().filter(|e| *e).count();
                (false, failed)
            } else {
                let probe_targets: Vec<ProbeTarget> = if run_remote {
                    ordered_targets
                        .iter()
                        .filter(|t| {
                            t.path.join(".git").exists()
                                || existing_records
                                    .get(&t.key)
                                    .is_some_and(|r| r.destination.is_git_repo())
                        })
                        .map(|t| ProbeTarget {
                            key: t.key.clone(),
                            clone_url: t.url.clone(),
                            default_branch: t.branch.clone(),
                            credential_ref: t.credential_ref.clone(),
                            endpoint: t.endpoint.clone(),
                        })
                        .collect()
                } else {
                    Vec::new()
                };

                let local_keys: HashSet<RepoKey> = targets.iter().map(|t| t.key.clone()).collect();
                let remote_keys: HashSet<RepoKey> =
                    probe_targets.iter().map(|t| t.key.clone()).collect();
                let _ = tx.send(SchedEvent::ProgressModel {
                    total_steps: local_keys.len() + remote_keys.len(),
                    local_keys,
                    remote_keys,
                });

                let token = if !probe_targets.is_empty() {
                    crate::app::project_auth_token(&project, &secret_store)
                        .ok()
                        .flatten()
                } else {
                    None
                };

                let (probe_offline, probe_failed) = std::thread::scope(|scope| {
                    let remote_handle = (!probe_targets.is_empty()).then(|| {
                        let tx_remote = tx.clone();
                        let probe_targets_ref = &probe_targets;
                        let cancel_ref = &cancel;
                        let token_ref = token.as_deref();
                        scope.spawn(move || {
                            let probe = TieredRemoteProbe::new();
                            let to_probe_update =
                                |res: crate::modules::remote_probe::ProbeResult, now: u64| {
                                    if res.offline {
                                        return (res.key, RepoUpdate::MarkOffline);
                                    }
                                    let latest_release = res.latest_release_tag.map(|tag| {
                                        (
                                            tag,
                                            res.latest_release_date,
                                            res.latest_release_assets
                                                .into_iter()
                                                .map(|a| StoredReleaseAsset {
                                                    name: a.name,
                                                    download_url: a.download_url,
                                                    size: a.size,
                                                })
                                                .collect(),
                                        )
                                    });
                                    (
                                        res.key,
                                        RepoUpdate::ApplyProbe {
                                            remote_sha: res.remote_sha,
                                            failed_reason: res.error,
                                            issue: res.issue,
                                            latest_release,
                                            probed_at: now,
                                        },
                                    )
                                };
                            let results = probe.probe_batch_with_progress(
                                probe_targets_ref,
                                token_ref,
                                cancel_ref,
                                &|chunk| {
                                    let now = now_unix_secs();
                                    let batch: Vec<(RepoKey, RepoUpdate)> = chunk
                                        .iter()
                                        .cloned()
                                        .map(|r| to_probe_update(r, now))
                                        .collect();
                                    if !batch.is_empty() {
                                        let _ = tx_remote.send(SchedEvent::ProbeBatch(batch));
                                    }
                                },
                            );
                            let offline = !results.is_empty() && results.iter().all(|r| r.offline);
                            let failed = results
                                .iter()
                                .filter(|r| !r.offline && r.error.is_some())
                                .count();
                            (offline, failed)
                        })
                    });

                    let tx_local = tx.clone();
                    let _local_records = volume_limiter.run_on_volume_with_paths(
                        &project.directory,
                        cache.as_deref(),
                        &targets,
                        |t| Some(t.path.as_path()),
                        |target| {
                            if cancel.load(std::sync::atomic::Ordering::Acquire) {
                                let fallback = existing_records
                                    .get(&target.key)
                                    .cloned()
                                    .unwrap_or_else(|| {
                                        crate::repository_git::revalidate_or_inspect_target(
                                            project_id,
                                            target,
                                            None,
                                            false,
                                            &icon_map,
                                            status_timeout,
                                        )
                                        .0
                                    });
                                let _ =
                                    tx_local.send(SchedEvent::LocalRow(Box::new(fallback.clone())));
                                return (fallback, false);
                            }
                            let (rec, timed_out) =
                                crate::repository_git::revalidate_or_inspect_target_with_policy(
                                    project_id,
                                    target,
                                    existing_records.get(&target.key),
                                    check_dirty || Some(&target.key) == selected_key.as_ref(),
                                    auto_refresh_stale_index,
                                    &icon_map,
                                    status_timeout,
                                );
                            let _ = tx_local.send(SchedEvent::LocalRow(Box::new(rec.clone())));
                            (rec, timed_out)
                        },
                    );

                    remote_handle
                        .and_then(|h| h.join().ok())
                        .unwrap_or((false, 0))
                });

                (probe_offline, probe_failed)
            };

            guard.disarm();
            let _ = tx.send(SchedEvent::Finished {
                ts: now_unix_secs(),
                offline: any_offline,
                failed_count,
            });
        });

        cx.spawn(async move |this, cx| {
            let mut total_steps = 0usize;
            let mut local_remaining: HashSet<RepoKey> = HashSet::new();
            let mut remote_remaining: HashSet<RepoKey> = HashSet::new();
            let advance_progress =
                |runtime: &mut crate::controllers::job_registry::ProjectRuntimeState,
                 local_rem: &HashSet<RepoKey>,
                                    remote_rem: &HashSet<RepoKey>,
                                    steps: usize| {
                let total = runtime.check_total;
                if total == 0 {
                    return;
                }
                let next = if local_rem.is_empty() && remote_rem.is_empty() {
                    total
                } else if steps == 0 {
                    total.saturating_sub(runtime.pending.len())
                } else {
                    let done_steps = steps.saturating_sub(local_rem.len() + remote_rem.len());
                    ((done_steps * total) / steps).min(total.saturating_sub(1))
                };
                runtime.check_completed = runtime.check_completed.max(next).min(total);
            };
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                let mut events = Vec::new();
                while let Ok(ev) = rx.try_recv() {
                    events.push(ev);
                }
                let disconnected = matches!(
                    rx.try_recv(),
                    Err(std::sync::mpsc::TryRecvError::Disconnected)
                );
                if !events.is_empty() || disconnected {
                    let Some(this) = this.upgrade() else {
                        return;
                    };
                    let mut should_exit = false;
                    this.update(cx, |this, cx| {
                        let valid_keys = this
                            .projects
                            .iter()
                            .find(|p| p.id == project_id)
                            .map(crate::workspace::WorkspaceProject::selected_repo_keys)
                            .unwrap_or_default();
                        let mut batched_updates: Vec<(RepoKey, RepoUpdate)> = Vec::new();
                        for ev in events {
                            match ev {
                                SchedEvent::ProgressModel {
                                    total_steps: steps,
                                    local_keys,
                                    remote_keys,
                                } => {
                                    local_remaining = local_keys
                                        .into_iter()
                                        .filter(|k| valid_keys.contains(k))
                                        .collect();
                                    remote_remaining = remote_keys
                                        .into_iter()
                                        .filter(|k| valid_keys.contains(k))
                                        .collect();
                                    total_steps = local_remaining.len() + remote_remaining.len();
                                    let _ = steps;
                                }
                                SchedEvent::LocalRow(rec) => {
                                    let rec = *rec;
                                    {
                                        let runtime = this.jobs.project_mut(project_id);
                                        local_remaining.remove(&rec.key);
                                        if valid_keys.contains(&rec.key)
                                            && !remote_remaining.contains(&rec.key)
                                        {
                                            runtime.pending.remove(&rec.key);
                                        }
                                        advance_progress(
                                            runtime,
                                            &local_remaining,
                                            &remote_remaining,
                                            total_steps,
                                        );
                                    }
                                    batched_updates.push((
                                        rec.key.clone(),
                                        RepoUpdate::replace(rec, RepoUpdateKind::Revalidate),
                                    ));
                                }
                                SchedEvent::RemoteRow(rec) => {
                                    let rec = *rec;
                                    {
                                        let runtime = this.jobs.project_mut(project_id);
                                        remote_remaining.remove(&rec.key);
                                        if valid_keys.contains(&rec.key)
                                            && !local_remaining.contains(&rec.key)
                                        {
                                            runtime.pending.remove(&rec.key);
                                        }
                                        advance_progress(
                                            runtime,
                                            &local_remaining,
                                            &remote_remaining,
                                            total_steps,
                                        );
                                    }
                                    batched_updates.push((
                                        rec.key.clone(),
                                        RepoUpdate::replace(rec, RepoUpdateKind::Fetch),
                                    ));
                                }
                                SchedEvent::ProbeBatch(updates) => {
                                    {
                                        let runtime = this.jobs.project_mut(project_id);
                                        for (key, _) in &updates {
                                            remote_remaining.remove(key);
                                            if valid_keys.contains(key)
                                                && !local_remaining.contains(key)
                                            {
                                                runtime.pending.remove(key);
                                            }
                                        }
                                        advance_progress(
                                            runtime,
                                            &local_remaining,
                                            &remote_remaining,
                                            total_steps,
                                        );
                                    }
                                    batched_updates.extend(updates);
                                }
                                SchedEvent::Error(err) => {
                                    if !batched_updates.is_empty() {
                                        this.apply_repo_updates_batch(
                                            project_id,
                                            std::mem::take(&mut batched_updates),
                                        );
                                    }
                                    this.jobs.finish_job(project_id, job_id, job_kind);
                                    this.trigger_coalescer.complete(project_id, trigger);
                                    if this.selected_project_id == Some(project_id) {
                                        this.set_toast(StatusToast::error(err));
                                    }
                                    should_exit = true;
                                }
                                SchedEvent::Finished {
                                    ts,
                                    offline,
                                    failed_count,
                                } => {
                                    if !batched_updates.is_empty() {
                                        this.apply_repo_updates_batch(
                                            project_id,
                                            std::mem::take(&mut batched_updates),
                                        );
                                    }
                                    this.jobs.finish_job(project_id, job_id, job_kind);
                                    {
                                        let rt = this.jobs.project_mut(project_id);
                                        rt.offline = offline;
                                        if !offline {
                                            rt.last_checked_at = Some(ts);
                                        }
                                    }
                                    this.trigger_coalescer.complete(project_id, trigger);
                                    if this.selected_project_id == Some(project_id) {
                                        if offline {
                                            this.set_toast(StatusToast::warning(
                                                "Offline — showing cached state.",
                                            ));
                                        } else if failed_count > 0 {
                                            this.set_toast(StatusToast::warning(format!(
                                                "Repository check finished with {failed_count} failed check(s)."
                                            )));
                                        } else if trigger == TriggerKind::ManualCheck {
                                            this.set_toast(StatusToast::success(
                                                "Repository check finished.",
                                            ));
                                        } else {
                                            this.set_quiet_message("Repository check finished.");
                                        }
                                    }
                                    should_exit = true;
                                }
                                SchedEvent::Aborted => {
                                    if !batched_updates.is_empty() {
                                        this.apply_repo_updates_batch(
                                            project_id,
                                            std::mem::take(&mut batched_updates),
                                        );
                                    }
                                    this.jobs.finish_job(project_id, job_id, job_kind);
                                    this.trigger_coalescer.complete(project_id, trigger);
                                    should_exit = true;
                                }
                            }
                        }
                        if !batched_updates.is_empty() {
                            this.apply_repo_updates_batch(project_id, batched_updates);
                        }
                        if disconnected && !should_exit {
                            this.jobs.finish_job(project_id, job_id, job_kind);
                            this.trigger_coalescer.complete(project_id, trigger);
                            should_exit = true;
                        }
                        cx.notify();
                    });
                    if should_exit {
                        return;
                    }
                }
            }
        })
        .detach();
    }
}
