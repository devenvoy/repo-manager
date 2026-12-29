use super::GitActivity;
use crate::app::ReleaseDesk;
use crate::controllers::job_registry::{
    ProjectJobKind, RepoUpdate, RepoUpdateKind, StatusToast, WorkerDropGuard,
};
use crate::workspace_sources::RepoKey;
use gpui_kit::{Context, Window};
use std::collections::HashSet;

impl ReleaseDesk {
    pub(crate) fn check_repository_updates(&mut self, local_only: bool, cx: &mut Context<Self>) {
        if !local_only {
            if let Some(pid) = self.selected_project_id {
                self.schedule_revalidation(
                    pid,
                    crate::modules::scheduler_service::TriggerKind::ManualCheck,
                    cx,
                );
            }
            return;
        }
        self.run_repository_operation(GitActivity::Inspecting, None, cx);
    }

    pub(crate) fn inspect_repo_keys(
        &mut self,
        project_id: u128,
        keys: Vec<RepoKey>,
        cx: &mut Context<Self>,
    ) {
        if keys.is_empty() {
            return;
        }
        let filter: HashSet<RepoKey> = keys.into_iter().collect();
        self.run_repository_operation_for_project(
            project_id,
            GitActivity::Inspecting,
            Some(filter),
            false,
            cx,
        );
    }

    pub(crate) fn pull_repository_updates(
        &mut self,
        key: RepoKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.enqueue_repository_pull(key, window, cx);
    }

    pub(crate) fn pull_all_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.enqueue_available_repository_pulls(window, cx);
    }

    pub(crate) fn check_one_repository(&mut self, key: RepoKey, cx: &mut Context<Self>) {
        let filter = HashSet::from([key]);
        self.run_repository_operation(GitActivity::Checking, Some(filter), cx);
    }

    fn run_repository_operation(
        &mut self,
        activity: GitActivity,
        filter: Option<HashSet<RepoKey>>,
        cx: &mut Context<Self>,
    ) {
        let Some(project_id) = self.selected_project_id else {
            return;
        };
        let auto_check_after = false;
        self.run_repository_operation_for_project(
            project_id,
            activity,
            filter,
            auto_check_after,
            cx,
        );
    }

    fn run_repository_operation_for_project(
        &mut self,
        project_id: u128,
        activity: GitActivity,
        filter: Option<HashSet<RepoKey>>,
        auto_check_after: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.projects.iter().find(|p| p.id == project_id).cloned() else {
            return;
        };
        let kind = match activity {
            GitActivity::Inspecting => ProjectJobKind::Inspect,
            GitActivity::Checking | GitActivity::Pulling => ProjectJobKind::Check,
        };
        let Some((job_id, cancel)) = self.jobs.begin_job(project_id, kind) else {
            return;
        };
        {
            let runtime = self.jobs.project_mut(project_id);
            runtime.activity = Some(activity);
            runtime.check_completed = 0;
            runtime.check_total = 0;
        }
        let revision = self.workspace_revision;
        self.set_quiet_message("Preparing repositories…");
        cx.notify();

        enum OpEvent {
            Icon(RepoKey, Option<std::path::PathBuf>),
            Row(Box<crate::modules::repo_cache::CachedRepoRecord>),
            TargetsError(String),
            Finished(Option<StatusToast>),
            Aborted,
        }

        let (tx, rx) = std::sync::mpsc::channel::<OpEvent>();
        let cached_records = self
            .jobs
            .project(project_id)
            .map(|r| r.repo_records_cloned())
            .unwrap_or_default();
        let selected_repo = self
            .jobs
            .project(project_id)
            .and_then(|r| r.selected_repository.clone());
        let pull_eligible: HashSet<RepoKey> = if activity == GitActivity::Pulling {
            self.jobs
                .project(project_id)
                .map(|r| {
                    r.repos()
                        .values()
                        .filter(|e| e.can_pull())
                        .map(|e| e.record().key.clone())
                        .collect()
                })
                .unwrap_or_default()
        } else {
            HashSet::new()
        };

        if let Ok(targets) = crate::repository_git::targets(&project) {
            let matching: Vec<RepoKey> = targets
                .into_iter()
                .filter(|t| filter.as_ref().is_none_or(|f| f.contains(&t.key)))
                .filter(|t| activity != GitActivity::Pulling || pull_eligible.contains(&t.key))
                .map(|t| t.key)
                .collect();
            let runtime = self.jobs.project_mut(project_id);
            runtime.check_total = matching.len();
            runtime.pending = matching.into_iter().collect();
            self.set_quiet_message(match activity {
                GitActivity::Inspecting => "Inspecting local repositories…",
                GitActivity::Checking => "Checking repositories for updates…",
                GitActivity::Pulling => "Pulling repository updates…",
            });
            cx.notify();
        }

        std::thread::spawn(move || {
            let tx_guard = tx.clone();
            let mut guard = WorkerDropGuard::new(move || {
                let _ = tx_guard.send(OpEvent::Aborted);
            });

            let all_targets = match crate::repository_git::targets(&project) {
                Ok(t) => t,
                Err(error) => {
                    guard.disarm();
                    let _ = tx.send(OpEvent::TargetsError(error));
                    return;
                }
            };
            let mut targets: Vec<_> = all_targets
                .into_iter()
                .filter(|target| filter.as_ref().is_none_or(|f| f.contains(&target.key)))
                .filter(|target| {
                    activity != GitActivity::Pulling || pull_eligible.contains(&target.key)
                })
                .collect();

            if targets.is_empty() {
                guard.disarm();
                let toast = (activity == GitActivity::Pulling).then(|| {
                    StatusToast::info(
                        "No repositories have confirmed updates. Check for updates first.",
                    )
                });
                let _ = tx.send(OpEvent::Finished(toast));
                return;
            }

            let icon_map =
                crate::modules::icon_agent::db::load_project_icons(Some(&project.directory));
            if activity == GitActivity::Inspecting {
                for target in &targets {
                    let icon_key = (
                        target.provider.to_ascii_lowercase(),
                        target.key.owner.to_ascii_lowercase(),
                        target.name.to_ascii_lowercase(),
                    );
                    if let Some(path) = icon_map.get(&icon_key) {
                        let _ = tx.send(OpEvent::Icon(target.key.clone(), Some(path.clone())));
                    }
                }
                crate::modules::scheduler_service::sort_slowest_first(&mut targets, |t| {
                    t.path.clone()
                });
            }

            let messages = crate::modules::parallel::map_bounded_per_host(
                &targets,
                if activity == GitActivity::Inspecting {
                    crate::modules::scheduler_service::INITIAL_VOLUME_CONCURRENCY
                } else {
                    crate::modules::parallel::IO_WORKERS
                },
                if activity == GitActivity::Inspecting {
                    crate::modules::scheduler_service::INITIAL_VOLUME_CONCURRENCY
                } else {
                    8
                },
                |target| target.key.host.clone(),
                |target| {
                    if cancel.load(std::sync::atomic::Ordering::Acquire) {
                        return None;
                    }
                    let (status, result) = match activity {
                        GitActivity::Inspecting => (crate::repository_git::inspect(target), None),
                        GitActivity::Checking => {
                            (crate::repository_git::check_for_updates(target), None)
                        }
                        GitActivity::Pulling => {
                            match crate::repository_git::pull_existing(target) {
                                Ok(outcome) => {
                                    let (message, status) = match outcome {
                                        release_desk_git::SyncOutcome::FastForwarded { .. } => {
                                            ("updated successfully".to_string(), None)
                                        }
                                        release_desk_git::SyncOutcome::AlreadyCurrent => {
                                            ("already up to date".to_string(), None)
                                        }
                                        release_desk_git::SyncOutcome::Cloned { .. } => {
                                            ("cloned".to_string(), None)
                                        }
                                        release_desk_git::SyncOutcome::Skipped(state) => {
                                            let message =
                                                format!("not updated ({:?})", state.status);
                                            (
                                                message,
                                                Some(crate::repository_git::RepositoryStatus {
                                                    key: target.key.clone(),
                                                    destination:
                                                        release_desk_git::classify_destination(
                                                            &target.project_root,
                                                            &target.path,
                                                        ),
                                                    state: Ok(state),
                                                    fetched: false,
                                                }),
                                            )
                                        }
                                    };
                                    let status = status.unwrap_or_else(|| {
                                        let mut inspected = crate::repository_git::inspect(target);
                                        inspected.fetched = inspected.state.is_ok();
                                        inspected
                                    });
                                    let succeeded = status.state.is_ok() && status.fetched;
                                    (
                                        status,
                                        Some((succeeded, format!("{}: {message}", target.name))),
                                    )
                                }
                                Err(error) => (
                                    crate::repository_git::RepositoryStatus {
                                        key: target.key.clone(),
                                        destination: release_desk_git::classify_destination(
                                            &target.project_root,
                                            &target.path,
                                        ),
                                        state: Err(error.clone()),
                                        fetched: false,
                                    },
                                    Some((false, format!("{}: {error}", target.name))),
                                ),
                            }
                        }
                    };
                    let load_commits = activity == GitActivity::Pulling
                        || selected_repo.as_ref() == Some(&target.key)
                        || targets.len() == 1;
                    let rec = crate::repository_git::record_from_status(
                        project_id,
                        target,
                        &status,
                        cached_records.get(&target.key),
                        &icon_map,
                        load_commits,
                    );
                    let _ = tx.send(OpEvent::Row(Box::new(rec)));
                    result
                },
            );

            let results: Vec<_> = messages.into_iter().flatten().collect();
            let toast = if activity == GitActivity::Pulling && results.len() > 1 {
                let succeeded = results.iter().filter(|(success, _)| *success).count();
                let unupdated = results.len() - succeeded;
                let text = format!("Pulled {succeeded} repositories; {unupdated} need attention.");
                Some(if succeeded == 0 {
                    StatusToast::error(text)
                } else if unupdated > 0 {
                    StatusToast::warning(text)
                } else {
                    StatusToast::success(text)
                })
            } else {
                results.into_iter().next().map(|(succeeded, message)| {
                    if succeeded {
                        StatusToast::success(message)
                    } else if message.contains("not updated") {
                        StatusToast::warning(message)
                    } else {
                        StatusToast::error(message)
                    }
                })
            };
            guard.disarm();
            let _ = tx.send(OpEvent::Finished(toast));
        });

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                let mut events = Vec::new();
                while let Ok(ev) = rx.try_recv() {
                    events.push(ev);
                }
                let disconnected = matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected));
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
                        let stale_revision = this.workspace_revision != revision;

                        for ev in events {
                            match ev {
                                OpEvent::Icon(key, icon) => {
                                    if !stale_revision && valid_keys.contains(&key) {
                                        this.apply_repo_update(
                                            project_id,
                                            key,
                                            RepoUpdate::SetIcon(icon),
                                        );
                                    }
                                }
                                OpEvent::Row(rec) => {
                                    let rec = *rec;
                                    {
                                        let runtime = this.jobs.project_mut(project_id);
                                        runtime.check_completed += 1;
                                        runtime.pending.remove(&rec.key);
                                    }
                                    if valid_keys.contains(&rec.key) {
                                        let update_kind = match activity {
                                            GitActivity::Inspecting => RepoUpdateKind::Inspect,
                                            GitActivity::Checking => RepoUpdateKind::Check,
                                            GitActivity::Pulling => RepoUpdateKind::Pull,
                                        };
                                        let rkey = rec.key.clone();
                                        this.apply_repo_update(
                                            project_id,
                                            rkey,
                                            RepoUpdate::replace(rec, update_kind),
                                        );
                                    }
                                }
                                OpEvent::TargetsError(error) => {
                                    this.jobs.finish_job(project_id, job_id, kind);
                                    if this.selected_project_id == Some(project_id) {
                                        this.set_toast(StatusToast::error(error));
                                    }
                                    should_exit = true;
                                }
                                OpEvent::Finished(toast) => {
                                    this.jobs.finish_job(project_id, job_id, kind);
                                    if matches!(
                                        activity,
                                        GitActivity::Checking | GitActivity::Pulling
                                    ) {
                                        let runtime = this.jobs.project_mut(project_id);
                                        runtime.last_checked_at =
                                            Some(crate::modules::repo_cache::now_unix_secs());
                                    }
                                    if this.selected_project_id == Some(project_id) {
                                        if let Some(toast) = toast {
                                            this.set_toast(toast);
                                        } else {
                                            match activity {
                                                GitActivity::Inspecting => {
                                                    this.set_quiet_message(
                                                        "Local repository inspection finished.",
                                                    );
                                                }
                                                GitActivity::Checking => {
                                                    this.set_toast(StatusToast::success(
                                                        "Repository check finished. See each repository for its status.",
                                                    ));
                                                }
                                                GitActivity::Pulling => {
                                                    this.set_toast(StatusToast::success(
                                                        "Repository pulls finished. See each repository for its status.",
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                    if auto_check_after && !stale_revision {
                                        this.check_repository_updates(false, cx);
                                    }
                                    should_exit = true;
                                }
                                OpEvent::Aborted => {
                                    this.jobs.finish_job(project_id, job_id, kind);
                                    if this.selected_project_id == Some(project_id) {
                                        this.set_toast(StatusToast::error(
                                            "Repository check stopped unexpectedly.",
                                        ));
                                    }
                                    should_exit = true;
                                }
                            }
                        }
                        if disconnected && !should_exit {
                            this.jobs.finish_job(project_id, job_id, kind);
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
