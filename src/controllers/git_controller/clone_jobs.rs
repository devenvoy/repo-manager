use super::{CLONE_PER_HOST_CAP, CLONE_WORKERS};
use crate::app::ReleaseDesk;
use crate::controllers::job_registry::{
    CloneBatchSummary, ProjectJobKind, RepoClonePhase, RepoUpdate, StatusToast, WorkerDropGuard,
};
use crate::workspace::ProjectSection;
use crate::workspace_sources::RepoKey;
use gpui_kit::{Context, Window};

impl ReleaseDesk {
    pub(crate) fn execute_clone_plan(
        &mut self,
        source_index: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self
            .selected_project_id
            .and_then(|id| self.projects.iter().find(|p| p.id == id))
            .cloned()
        else {
            return;
        };
        self.source_dialog = crate::views::project_sources::SourceDialog::Closed;
        self.project_section = ProjectSection::Repositories;
        let targets: Vec<_> = match crate::repository_git::targets(&project) {
            Ok(all) => all
                .into_iter()
                .filter(|target| {
                    target.source_index == source_index
                        && release_desk_git::classify_destination(
                            &target.project_root,
                            &target.path,
                        )
                        .is_clonable()
                })
                .collect(),
            Err(error) => {
                self.set_toast(StatusToast::error(error));
                cx.notify();
                return;
            }
        };
        self.start_clone_jobs(project, targets, false, cx);
    }

    pub(crate) fn clone_single_repository(
        &mut self,
        key: RepoKey,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self
            .selected_project_id
            .and_then(|id| self.projects.iter().find(|p| p.id == id))
            .cloned()
        else {
            return;
        };
        let targets: Vec<_> = match crate::repository_git::targets(&project) {
            Ok(all) => all.into_iter().filter(|t| t.key == key).collect(),
            Err(error) => {
                self.set_toast(StatusToast::error(error));
                cx.notify();
                return;
            }
        };
        self.start_clone_jobs(project, targets, false, cx);
    }

    pub(crate) fn retry_repository_clone(
        &mut self,
        key: RepoKey,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self
            .selected_project_id
            .and_then(|id| self.projects.iter().find(|p| p.id == id))
            .cloned()
        else {
            return;
        };
        let targets: Vec<_> = match crate::repository_git::targets(&project) {
            Ok(all) => all.into_iter().filter(|t| t.key == key).collect(),
            Err(error) => {
                self.set_toast(StatusToast::error(error));
                cx.notify();
                return;
            }
        };
        self.start_clone_jobs(project, targets, true, cx);
    }

    pub(crate) fn clone_all_missing_repositories(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self
            .selected_project_id
            .and_then(|id| self.projects.iter().find(|p| p.id == id))
            .cloned()
        else {
            return;
        };
        let targets: Vec<_> = match crate::repository_git::targets(&project) {
            Ok(all) => all
                .into_iter()
                .filter(|target| {
                    release_desk_git::classify_destination(&target.project_root, &target.path)
                        .is_clonable()
                })
                .collect(),
            Err(error) => {
                self.set_toast(StatusToast::error(error));
                cx.notify();
                return;
            }
        };
        self.start_clone_jobs(project, targets, false, cx);
    }

    fn start_clone_jobs(
        &mut self,
        project: crate::workspace::WorkspaceProject,
        targets: Vec<crate::repository_git::RepositoryTarget>,
        allow_repair_empty_git: bool,
        cx: &mut Context<Self>,
    ) {
        let project_id = project.id;
        if targets.is_empty() {
            self.set_toast(StatusToast::info("No selected repositories need cloning."));
            cx.notify();
            return;
        }
        let Some((job_id, cancel)) = self.jobs.begin_job(project_id, ProjectJobKind::Clone) else {
            self.set_toast(StatusToast::info(
                "A clone operation is already running for this project.",
            ));
            cx.notify();
            return;
        };
        {
            let runtime = self.jobs.project_mut(project_id);
            for target in &targets {
                runtime
                    .clone_states
                    .insert(target.key.clone(), RepoClonePhase::Queued);
            }
        }
        self.set_quiet_message(format!("Cloning {} repositories…", targets.len()));
        cx.notify();

        enum CloneEvent {
            Phase(RepoKey, RepoClonePhase),
            Finished(CloneBatchSummary),
            Aborted,
        }

        let (tx, rx) = std::sync::mpsc::channel::<CloneEvent>();
        std::thread::spawn(move || {
            let tx_guard = tx.clone();
            let mut guard = WorkerDropGuard::new(move || {
                let _ = tx_guard.send(CloneEvent::Aborted);
            });

            let outcomes = crate::modules::parallel::map_bounded_per_host(
                &targets,
                CLONE_WORKERS,
                CLONE_PER_HOST_CAP,
                |target| target.key.host.clone(),
                |target| {
                    if cancel.load(std::sync::atomic::Ordering::Acquire) {
                        let _ = tx.send(CloneEvent::Phase(
                            target.key.clone(),
                            RepoClonePhase::Cancelled,
                        ));
                        return (target.key.clone(), Err("Cancelled".to_string()), true);
                    }
                    let _ = tx.send(CloneEvent::Phase(
                        target.key.clone(),
                        RepoClonePhase::Cloning {
                            percent: Some(0),
                            detail: "Starting git clone…".into(),
                        },
                    ));
                    let res = crate::repository_git::clone_target_with_progress(
                        target,
                        allow_repair_empty_git,
                        &cancel,
                        |progress| {
                            let _ = tx.send(CloneEvent::Phase(
                                target.key.clone(),
                                RepoClonePhase::Cloning {
                                    percent: progress.percent,
                                    detail: progress.detail,
                                },
                            ));
                        },
                    );
                    let _ = tx.send(CloneEvent::Phase(
                        target.key.clone(),
                        RepoClonePhase::Verifying,
                    ));
                    match res {
                        Ok(release_desk_git::SyncOutcome::Cloned { .. }) => {
                            let _ = tx
                                .send(CloneEvent::Phase(target.key.clone(), RepoClonePhase::Done));
                            (target.key.clone(), Ok(()), false)
                        }
                        Ok(release_desk_git::SyncOutcome::Skipped(state)) => {
                            let err = state.message.unwrap_or_else(|| {
                                format!("clone needs attention ({:?})", state.status)
                            });
                            let _ = tx.send(CloneEvent::Phase(
                                target.key.clone(),
                                RepoClonePhase::Failed(err.clone()),
                            ));
                            (target.key.clone(), Err(err), false)
                        }
                        Ok(_) => {
                            let _ = tx
                                .send(CloneEvent::Phase(target.key.clone(), RepoClonePhase::Done));
                            (target.key.clone(), Ok(()), false)
                        }
                        Err(error) => {
                            let cancelled = cancel.load(std::sync::atomic::Ordering::Acquire)
                                && error == "Git operation cancelled";
                            if cancelled {
                                let _ = tx.send(CloneEvent::Phase(
                                    target.key.clone(),
                                    RepoClonePhase::Cancelled,
                                ));
                                (target.key.clone(), Err(error), true)
                            } else {
                                let _ = tx.send(CloneEvent::Phase(
                                    target.key.clone(),
                                    RepoClonePhase::Failed(error.clone()),
                                ));
                                (target.key.clone(), Err(error), false)
                            }
                        }
                    }
                },
            );

            let mut summary = CloneBatchSummary {
                total: outcomes.len(),
                ..Default::default()
            };
            let mut cloned_targets = Vec::new();
            for (target, (key, res, cancelled)) in targets.iter().zip(outcomes) {
                if cancelled {
                    summary.cancelled.push(key);
                } else if let Err(err) = res {
                    summary.failed.push((key, err));
                } else {
                    summary.succeeded.push(key);
                    cloned_targets.push(target.clone());
                }
            }
            if !cloned_targets.is_empty() {
                let _ = crate::modules::parallel::map_bounded(
                    &cloned_targets,
                    crate::modules::parallel::IO_WORKERS,
                    |target| crate::modules::icon_agent::generate_for_target(&project, target),
                );
            }

            guard.disarm();
            let _ = tx.send(CloneEvent::Finished(summary));
        });

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(50))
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
                        for ev in events {
                            match ev {
                                CloneEvent::Phase(key, phase) => {
                                    this.jobs
                                        .project_mut(project_id)
                                        .clone_states
                                        .insert(key, phase);
                                }
                                CloneEvent::Finished(summary) => {
                                    this.jobs
                                        .finish_job(project_id, job_id, ProjectJobKind::Clone);
                                    let succeeded_keys = summary.succeeded.clone();
                                    let toast = summary.to_toast();
                                    if this.selected_project_id == Some(project_id) {
                                        this.set_toast(toast);
                                    }
                                    if !succeeded_keys.is_empty() {
                                        this.refresh_project_icon_views(project_id, cx);
                                        this.inspect_repo_keys(project_id, succeeded_keys, cx);
                                    }
                                    should_exit = true;
                                }
                                CloneEvent::Aborted => {
                                    this.jobs
                                        .finish_job(project_id, job_id, ProjectJobKind::Clone);
                                    if this.selected_project_id == Some(project_id) {
                                        this.set_toast(StatusToast::error(
                                            "Clone operation stopped unexpectedly.",
                                        ));
                                    }
                                    should_exit = true;
                                }
                            }
                        }
                        if disconnected && !should_exit {
                            this.jobs
                                .finish_job(project_id, job_id, ProjectJobKind::Clone);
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

    pub(crate) fn import_local_repositories(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.begin_import_dialog(window, cx);
    }

    /// Toggles opt-in `auto_fetch` (full git fetch during scheduled checks) for one project.
    pub(crate) fn toggle_auto_fetch(&mut self, project_id: u128, cx: &mut Context<Self>) {
        if !self.settings.auto_fetch_projects.remove(&project_id) {
            self.settings.auto_fetch_projects.insert(project_id);
        }
        let _ = crate::settings::save(&self.settings);
        cx.notify();
    }

    /// Toggles opt-in automatic index refresh (at most once per 6h per repo when stale).
    pub(crate) fn toggle_auto_refresh_stale_index(
        &mut self,
        project_id: u128,
        cx: &mut Context<Self>,
    ) {
        if !self
            .settings
            .auto_refresh_stale_index_projects
            .remove(&project_id)
        {
            self.settings
                .auto_refresh_stale_index_projects
                .insert(project_id);
        }
        let _ = crate::settings::save(&self.settings);
        cx.notify();
    }

    /// Refresh `.git/index` stat cache ONLY if no `index.lock` exists, at low I/O priority.
    pub(crate) fn refresh_repository_index(&mut self, key: RepoKey, cx: &mut Context<Self>) {
        let Some(project_id) = self.selected_project_id else {
            return;
        };
        let Some(project) = self.projects.iter().find(|p| p.id == project_id).cloned() else {
            return;
        };
        let Ok(targets) = crate::repository_git::targets(&project) else {
            return;
        };
        let Some(target) = targets.into_iter().find(|t| t.key == key) else {
            return;
        };
        let path = target.path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let res = release_desk_git::GitClient::new()
                .refresh_index_if_unlocked(&path)
                .map_err(|e| e.to_string());
            let _ = tx.send(res);
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(60))
                    .await;
                if let Ok(res) = rx.try_recv() {
                    let Some(this) = this.upgrade() else {
                        return;
                    };
                    this.update(cx, |this, cx| {
                        match res {
                            Ok(true) => {
                                this.apply_repo_update(
                                    project_id,
                                    key.clone(),
                                    RepoUpdate::ClearStaleIndex {
                                        refreshed_at: crate::modules::repo_cache::now_unix_secs(),
                                    },
                                );
                                this.set_toast(StatusToast::success(
                                    "Refreshed Git index stat cache.",
                                ));
                            }
                            Ok(false) => {
                                this.set_toast(StatusToast::warning(
                                    "Skipped index refresh: .git/index.lock is active.",
                                ));
                            }
                            Err(err) => {
                                this.set_toast(StatusToast::error(format!(
                                    "Index refresh failed: {err}"
                                )));
                            }
                        }
                        cx.notify();
                    });
                    return;
                }
            }
        })
        .detach();
    }

    /// Explicitly remove stale lock files ONLY via confirmation dialog (`RepositoryAction::RemoveStaleLocks`).
    pub(crate) fn remove_repository_stale_locks(&mut self, key: RepoKey, cx: &mut Context<Self>) {
        let Some(project_id) = self.selected_project_id else {
            return;
        };
        let Some(project) = self.projects.iter().find(|p| p.id == project_id).cloned() else {
            return;
        };
        let Ok(targets) = crate::repository_git::targets(&project) else {
            return;
        };
        let Some(target) = targets.into_iter().find(|t| t.key == key) else {
            return;
        };
        match release_desk_git::remove_stale_locks_explicit(&target.path) {
            Ok(count) => {
                self.apply_repo_update(project_id, key.clone(), RepoUpdate::ClearStaleLocks);
                self.set_toast(StatusToast::success(format!(
                    "Removed {count} stale lock file(s)."
                )));
            }
            Err(err) => {
                self.set_toast(StatusToast::error(format!(
                    "Failed to remove stale locks: {err}"
                )));
            }
        }
        cx.notify();
    }
}
