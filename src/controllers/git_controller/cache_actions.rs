use super::{ProjectCacheEvent, ProjectCacheStatus};
use crate::app::ReleaseDesk;
use crate::controllers::job_registry::{RepoUpdate, RepoUpdateKind, StatusToast};
use crate::workspace_sources::RepoKey;
use gpui_kit::Context;

impl ReleaseDesk {
    pub(crate) fn clear_selected_project_cache(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.selected_project_id {
            self.run_project_cache_action_for(id, false, cx);
        }
    }

    pub(crate) fn recreate_selected_project_icons(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.selected_project_id {
            self.run_project_cache_action_for(id, true, cx);
        }
    }

    pub(crate) fn clear_project_cache(&mut self, project_id: u128, cx: &mut Context<Self>) {
        self.run_project_cache_action_for(project_id, false, cx);
    }

    pub(crate) fn recreate_project_icons(&mut self, project_id: u128, cx: &mut Context<Self>) {
        self.run_project_cache_action_for(project_id, true, cx);
    }

    fn run_project_cache_action_for(
        &mut self,
        target_project_id: u128,
        recreate: bool,
        cx: &mut Context<Self>,
    ) {
        if self
            .project_cache_status
            .as_ref()
            .is_some_and(|status| status.running)
        {
            self.set_toast(StatusToast::warning(
                "An icon operation is already running. Wait for it to finish.",
            ));
            cx.notify();
            return;
        }
        let Some(project) = self
            .projects
            .iter()
            .find(|project| project.id == target_project_id)
            .cloned()
        else {
            return;
        };
        let project_id = project.id;
        self.project_cache_status = Some(ProjectCacheStatus {
            project_id,
            running: true,
            recreate,
            completed: 0,
            total: 0,
            detail: if recreate {
                "Finding cloned repositories…"
            } else {
                "Clearing icon cache…"
            }
            .into(),
            failed: false,
        });
        self.set_quiet_message(if recreate {
            "Recreating repository icons…"
        } else {
            "Clearing project cache…"
        });
        cx.notify();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = if recreate {
                crate::modules::icon_agent::recreate_project_icons_with_progress(
                    &project,
                    |progress| {
                        let _ = tx.send(ProjectCacheEvent::Progress(progress));
                    },
                )
                .map(|report| {
                    let failed = !report.failures.is_empty();
                    let message = if failed {
                        let examples = report
                            .failures
                            .iter()
                            .take(3)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" · ");
                        format!(
                            "Updated {} of {} repository icons; {} had no usable icon; {} failed. {}{}",
                            report.updated,
                            report.total,
                            report.skipped,
                            report.failures.len(),
                            examples,
                            if report.failures.len() > 3 {
                                " · More failures omitted"
                            } else {
                                ""
                            }
                        )
                    } else {
                        format!(
                            "Updated {} of {} repository icons; {} had no usable icon.",
                            report.updated, report.total, report.skipped
                        )
                    };
                    (message, failed)
                })
            } else {
                crate::modules::icon_agent::clear_project_cache(&project.directory)
                    .map(|()| ("Project cache cleared, including icons.".to_string(), false))
                    .map_err(|error| error.to_string())
            };
            let _ = tx.send(ProjectCacheEvent::Finished(result));
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                match rx.try_recv() {
                    Ok(ProjectCacheEvent::Progress(progress)) => {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, |this, cx| {
                                if this
                                    .project_cache_status
                                    .as_ref()
                                    .is_some_and(|status| status.project_id == project_id)
                                {
                                    if let Some(status) = &mut this.project_cache_status {
                                        if progress.completed < status.completed {
                                            return;
                                        }
                                        status.completed = progress.completed;
                                        status.total = progress.total;
                                        status.detail = if progress.repository.is_empty() {
                                            format!(
                                                "Scanning 0 of {} repositories…",
                                                progress.total
                                            )
                                        } else {
                                            format!(
                                                "Scanned {} of {} repositories · {}",
                                                progress.completed,
                                                progress.total,
                                                progress.repository
                                            )
                                        };
                                    }
                                    cx.notify();
                                }
                            });
                        }
                    }
                    Ok(ProjectCacheEvent::Finished(result)) => {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, |this, cx| {
                                if this
                                    .project_cache_status
                                    .as_ref()
                                    .is_some_and(|status| status.project_id == project_id)
                                {
                                    match result {
                                        Ok((message, failed)) => {
                                            if this.selected_project_id == Some(project_id) {
                                                this.refresh_project_icon_views(project_id, cx);
                                            }
                                            if this.selected_project_id == Some(project_id) {
                                                this.set_toast(if failed {
                                                    StatusToast::warning(message.clone())
                                                } else {
                                                    StatusToast::success(message.clone())
                                                });
                                            }
                                            if let Some(status) = &mut this.project_cache_status {
                                                status.running = false;
                                                status.failed = failed;
                                                status.detail = message;
                                            }
                                        }
                                        Err(error) => {
                                            let message =
                                                format!("Project cache action failed: {error}");
                                            if this.selected_project_id == Some(project_id) {
                                                this.set_toast(StatusToast::error(message.clone()));
                                            }
                                            if let Some(status) = &mut this.project_cache_status {
                                                status.running = false;
                                                status.failed = true;
                                                status.detail = message;
                                            }
                                        }
                                    }
                                }
                                cx.notify();
                            });
                        }
                        return;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, |this, cx| {
                                this.set_toast(StatusToast::error(
                                    "Project cache action stopped unexpectedly.",
                                ));
                                if let Some(status) = &mut this.project_cache_status {
                                    status.running = false;
                                    status.failed = true;
                                    status.detail = this.message.clone();
                                }
                                cx.notify();
                            });
                        }
                        return;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                }
            }
        })
        .detach();
    }

    pub(crate) fn refresh_project_icon_views(&mut self, project_id: u128, cx: &mut Context<Self>) {
        let Some(project) = self
            .projects
            .iter()
            .find(|project| project.id == project_id)
            .cloned()
        else {
            return;
        };
        self.icon_revision = self.icon_revision.wrapping_add(1);
        let icon_revision = self.icon_revision;
        let workspace_revision = self.workspace_revision;
        let store_revision = self.store_revision;
        let projects = self.projects.clone();
        let mut store_items = self.store_items.clone();
        let release_keys = match &self.release_state {
            crate::workspace_releases::ReleaseViewState::Loaded { repositories, .. } => {
                repositories
                    .iter()
                    .map(|repo| {
                        (
                            repo.provider.clone(),
                            repo.owner.clone(),
                            repo.repository.clone(),
                        )
                    })
                    .collect::<Vec<_>>()
            }
            _ => Vec::new(),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut icons = Vec::new();
            for source in &project.sources {
                for repo in &source.repositories {
                    let path = crate::modules::icon_agent::resolve_icon_for(
                        Some(&project.directory),
                        &source.provider,
                        crate::repository_git::repository_owner(source, repo),
                        &repo.name,
                    );
                    icons.push((project.repo_key(source, repo), path));
                }
            }
            let releases = release_keys
                .into_iter()
                .map(|(provider, owner, repository)| {
                    let path = crate::modules::icon_agent::resolve_icon_for(
                        Some(&project.directory),
                        &provider,
                        &owner,
                        &repository,
                    );
                    ((provider, owner, repository), path)
                })
                .collect::<Vec<_>>();
            crate::store_catalog::refresh_local_artwork(&mut store_items, &projects);
            let _ = tx.send((icons, releases, store_items));
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                match rx.try_recv() {
                    Ok((icons, releases, store_items)) => {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, |this, cx| {
                                if this.icon_revision != icon_revision {
                                    return;
                                }
                                if this.projects.iter().any(|p| p.id == project_id)
                                    && this.workspace_revision == workspace_revision
                                {
                                    let updates = icons
                                        .into_iter()
                                        .map(|(key, icon)| (key, RepoUpdate::SetIcon(icon)))
                                        .collect();
                                    this.apply_repo_updates_batch(project_id, updates);
                                }
                                if this.selected_project_id == Some(project_id)
                                    && let crate::workspace_releases::ReleaseViewState::Loaded {
                                        repositories,
                                        presentations,
                                        ..
                                    } = &mut this.release_state
                                {
                                    for (repository, presentation) in
                                        repositories.iter().zip(presentations.iter_mut())
                                    {
                                        if let Some((_, path)) = releases.iter().find(|(key, _)| {
                                            key.0 == repository.provider
                                                && key.1 == repository.owner
                                                && key.2 == repository.repository
                                        }) {
                                            presentation.icon_path = path.clone();
                                        }
                                    }
                                }
                                if this.store_revision == store_revision {
                                    this.store_items = store_items;
                                    this.store_revision = this.store_revision.wrapping_add(1);
                                }
                                cx.notify();
                            });
                        }
                        return;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                }
            }
        })
        .detach();
    }

    /// Single authoritative mutation path for per-repository state (updates memory, bumps
    /// per-repo version, checks D3 invariants in debug builds, and persists to SQLite).
    pub(crate) fn apply_repo_update(&mut self, project_id: u128, key: RepoKey, update: RepoUpdate) {
        self.apply_repo_updates_batch(project_id, vec![(key, update)]);
    }

    /// Batched version of [`Self::apply_repo_update`] so multi-repo checks and probes
    /// persist in a single SQLite transaction.
    pub(crate) fn apply_repo_updates_batch(
        &mut self,
        project_id: u128,
        updates: Vec<(RepoKey, RepoUpdate)>,
    ) {
        if updates.is_empty() {
            return;
        }
        let valid_keys = self
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .map(crate::workspace::WorkspaceProject::selected_repo_keys)
            .unwrap_or_default();
        let mut to_upsert = Vec::new();
        let mut to_remove = Vec::new();
        {
            let runtime = self.jobs.project_mut(project_id);
            for (key, update) in updates {
                let is_remove = matches!(update, RepoUpdate::Remove);
                if !is_remove && !valid_keys.contains(&key) {
                    continue;
                }
                if is_remove {
                    runtime.apply_repo_update_in_memory(&key, RepoUpdate::Remove);
                    to_remove.push(key);
                } else if let Some(rec) = runtime.apply_repo_update_in_memory(&key, update) {
                    to_upsert.push(rec);
                }
            }
        }
        if let Some(ref cache) = self.repo_cache {
            if !to_upsert.is_empty() {
                let _ = cache.upsert_repos_batch(&to_upsert);
            }
            for key in to_remove {
                let _ = cache.delete_repo(project_id, &key);
            }
        }
    }

    pub(crate) fn select_repository(&mut self, key: RepoKey, cx: &mut Context<Self>) {
        let Some(project_id) = self.selected_project_id else {
            self.editor_menu_open = false;
            cx.notify();
            return;
        };
        let needs_lazy_load = {
            let runtime = self.jobs.project_mut(project_id);
            if runtime.selected_repository.as_ref() != Some(&key) {
                self.repo_detail_scroll
                    .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
            }
            runtime.selected_repository = Some(key.clone());
            match runtime.repo(&key) {
                None => true,
                Some(entry) => entry.is_cloned() && entry.presentation().recent_commits.is_empty(),
            }
        };
        self.editor_menu_open = false;
        cx.notify();

        if needs_lazy_load
            && let Some(project) = self.projects.iter().find(|p| p.id == project_id).cloned()
            && let Ok(targets) = crate::repository_git::targets(&project)
            && let Some(target) = targets.into_iter().find(|t| t.key == key)
        {
            let existing_is_repo = self
                .jobs
                .project(project_id)
                .and_then(|r| r.repo(&key))
                .is_some_and(|e| {
                    e.record().destination == release_desk_git::DestinationKind::GitRepo
                });
            let icon_map =
                crate::modules::icon_agent::db::load_project_icons(Some(&project.directory));
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let load_commits_and_untracked = |path: &std::path::Path| {
                    let commits = crate::repository_git::load_recent_commits(path, 15)
                        .into_iter()
                        .map(|c| crate::modules::repo_cache::StoredCommit {
                            hash: c.hash,
                            short_hash: c.short_hash,
                            author_name: c.author_name,
                            date: c.date,
                            message: c.message,
                        })
                        .collect();
                    let has_untracked = release_desk_git::GitClient::new()
                        .with_timeout(std::time::Duration::from_secs(10))
                        .inspect_untracked_present(path)
                        .ok()
                        .map(|u| (u, crate::modules::repo_cache::now_unix_secs()));
                    (commits, has_untracked)
                };
                let update = if existing_is_repo {
                    let (commits, has_untracked) = load_commits_and_untracked(&target.path);
                    RepoUpdate::SetLazyDetail {
                        commits,
                        has_untracked,
                    }
                } else {
                    let mut rec = crate::repository_git::revalidate_or_inspect_target_with_policy(
                        project_id,
                        &target,
                        None,
                        false,
                        false,
                        &icon_map,
                        std::time::Duration::from_secs(10),
                    )
                    .0;
                    if rec.destination == release_desk_git::DestinationKind::GitRepo {
                        let (commits, has_untracked) = load_commits_and_untracked(&target.path);
                        rec.recent_commits = commits;
                        if let Some((u, ts)) = has_untracked {
                            rec.has_untracked = Some(u);
                            rec.has_untracked_at = Some(ts);
                        }
                    }
                    RepoUpdate::replace(rec, RepoUpdateKind::Inspect)
                };
                let _ = tx.send(update);
            });
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(60))
                        .await;
                    match rx.try_recv() {
                        Ok(update) => {
                            let Some(this) = this.upgrade() else {
                                return;
                            };
                            this.update(cx, |this, cx| {
                                this.apply_repo_update(project_id, key.clone(), update);
                                cx.notify();
                            });
                            return;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                        Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    }
                }
            })
            .detach();
        }
    }
}
