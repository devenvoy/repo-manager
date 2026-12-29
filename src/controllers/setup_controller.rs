//! Project setup wizard, project management, and directory coordination controller.

use crate::app::ReleaseDesk;
use crate::controllers::job_registry::StatusToast;
use crate::settings;
use crate::workspace::{
    AuthModeChoice, ProjectSection, ProviderChoice, WorkspaceProject, expand_directory,
};
use crate::workspace_sources::RepositoryListMode;
use gpui_kit::{Context, PathPromptOptions, Window};
use release_desk_core::project::DiskLayout;

impl ReleaseDesk {
    pub(crate) fn begin_setup(
        &mut self,
        editing: Option<u128>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(cancelled) = self.device_flow_canceller.take() {
            cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        let original = editing
            .and_then(|id| self.projects.iter().find(|project| project.id == id))
            .cloned();
        self.editing_project_id = editing;
        self.setup_step = 0;
        self.setup_active = true;
        self.setup_provider = original
            .as_ref()
            .map_or(ProviderChoice::GitHub, |project| project.provider);
        self.setup_layout = original
            .as_ref()
            .map_or(DiskLayout::Grouped, |project| project.disk_layout);
        let name = original
            .as_ref()
            .map_or("", |project| project.name.as_str())
            .to_string();
        let directory = original.as_ref().map_or(String::new(), |project| {
            project.directory.display().to_string()
        });
        let account = original
            .as_ref()
            .map_or("", |project| project.account.as_str())
            .to_string();
        let host = original
            .as_ref()
            .and_then(|project| project.custom_host.as_deref())
            .unwrap_or_default()
            .to_string();

        self.detected_system_credential = None;
        self.credential_discovery_revision = self.credential_discovery_revision.wrapping_add(1);
        if original
            .as_ref()
            .is_none_or(|project| project.credential_ref.is_none())
        {
            self.discover_setup_credential(false, cx);
        }

        if let Some(ref orig) = original {
            self.saved_credential_ref = orig.credential_ref.clone();
            self.selected_saved_account =
                orig.credential_ref.as_ref().map(|_| orig.account.clone());
            self.auth_mode_choice = if self.saved_credential_ref.is_some() {
                AuthModeChoice::SavedAccount
            } else if crate::controllers::auth_controller::browser_auth_available(
                self.setup_provider,
            ) {
                AuthModeChoice::OAuthBrowser
            } else {
                AuthModeChoice::Token
            };
            self.auth_status_message = None;
        } else {
            self.selected_saved_account = None;
            self.saved_credential_ref = None;
            self.auth_mode_choice =
                if crate::controllers::auth_controller::browser_auth_available(self.setup_provider)
                {
                    AuthModeChoice::OAuthBrowser
                } else {
                    AuthModeChoice::Token
                };
            self.auth_status_message = None;
        }

        let initial_account = if !account.is_empty() {
            account
        } else if let Some(ref sel) = self.selected_saved_account {
            sel.clone()
        } else {
            String::new()
        };

        self.name_input
            .update(cx, |input, cx| input.set_value(name, window, cx));
        self.directory_input
            .update(cx, |input, cx| input.set_value(directory, window, cx));
        self.account_input
            .update(cx, |input, cx| input.set_value(initial_account, window, cx));
        self.custom_host_input
            .update(cx, |input, cx| input.set_value(host, window, cx));
        self.token_input
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.notify();
    }

    pub(crate) fn change_setup_provider(
        &mut self,
        provider: ProviderChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(cancelled) = self.device_flow_canceller.take() {
            cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        self.setup_provider = provider;
        self.detected_system_credential = None;
        self.discover_setup_credential(false, cx);

        self.selected_saved_account = None;
        self.saved_credential_ref = None;
        self.auth_mode_choice =
            if crate::controllers::auth_controller::browser_auth_available(provider) {
                AuthModeChoice::OAuthBrowser
            } else {
                AuthModeChoice::Token
            };
        self.auth_status_message = None;
        self.account_input
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        self.token_input
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        self.custom_host_input
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.notify();
    }

    pub(crate) fn find_setup_credential(&mut self, cx: &mut Context<Self>) {
        self.discover_setup_credential(true, cx);
    }

    fn discover_setup_credential(&mut self, manual: bool, cx: &mut Context<Self>) {
        self.credential_discovery_revision = self.credential_discovery_revision.wrapping_add(1);
        let revision = self.credential_discovery_revision;
        if !manual
            && matches!(
                self.setup_provider,
                ProviderChoice::Forgejo | ProviderChoice::Custom
            )
        {
            self.detected_system_credential = None;
            return;
        }
        let host = if matches!(
            self.setup_provider,
            ProviderChoice::Forgejo | ProviderChoice::Custom
        ) {
            let raw = self.custom_host_input.read(cx).value().trim().to_string();
            url::Url::parse(&raw)
                .ok()
                .filter(|url| {
                    url.scheme() == "https" && url.username().is_empty() && url.password().is_none()
                })
                .and_then(|url| url.host_str().map(str::to_string))
                .unwrap_or_default()
        } else {
            self.setup_provider.default_host().to_string()
        };
        if host.is_empty() || self.setup_provider == ProviderChoice::AwsCodeCommit {
            self.detected_system_credential = None;
            if manual {
                self.auth_status_message = Some(
                    "Enter a valid HTTPS server address before checking Git credentials.".into(),
                );
                cx.notify();
            }
            return;
        }
        if manual {
            self.auth_status_message = Some("Looking for an existing Git credential…".into());
            cx.notify();
        }
        let secret_store = self.secret_store.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let credential = if manual {
                release_desk_store::credentials::OsSecretStore::discover_system_git_credentials(
                    &host,
                )
            } else {
                secret_store.discover_cached_system_git_credentials(&host)
            };
            let _ = tx.send(credential);
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                match rx.try_recv() {
                    Ok(credential) => {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, |this, cx| {
                                if this.setup_active
                                    && this.credential_discovery_revision == revision
                                {
                                    this.detected_system_credential = credential;
                                    if manual {
                                        this.auth_status_message = Some(if this.detected_system_credential.is_some() {
                                            "Found an existing Git credential. Use the account shown below to connect.".into()
                                        } else {
                                            "No existing Git credential was found for this host.".into()
                                        });
                                    }
                                    cx.notify();
                                }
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

    pub(crate) fn setup_back(&mut self, cx: &mut Context<Self>) {
        if self.setup_step == 0 {
            self.setup_active = false;
            self.editing_project_id = None;
            self.selected_saved_account = None;
            self.saved_credential_ref = None;
            self.auth_status_message = None;
        } else {
            self.setup_step -= 1;
        }
        cx.notify();
    }

    pub(crate) fn browse_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose project folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.directory_input.update(cx, |input, cx| {
                            input.set_value(path.display().to_string(), window, cx);
                        });
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub(crate) fn setup_next(&mut self, cx: &mut Context<Self>) {
        let name = self.name_input.read(cx).value().trim().to_string();
        let directory = expand_directory(self.directory_input.read(cx).value().as_ref());
        let host = self.custom_host_input.read(cx).value().trim().to_string();

        if self.setup_step == 0 && (name.is_empty() || !directory.is_dir()) {
            self.set_toast(StatusToast::warning(
                "Enter a name and choose an existing directory.",
            ));
            cx.notify();
            return;
        }
        if self.setup_step == 1 && self.setup_provider.requires_endpoint() && host.is_empty() {
            self.set_toast(StatusToast::warning(format!(
                "Enter {}.",
                self.setup_provider.endpoint_label()
            )));
            cx.notify();
            return;
        }
        if self.setup_step < 1 {
            self.setup_step += 1;
            self.message.clear();
            cx.notify();
            return;
        }

        let id = self.editing_project_id.unwrap_or_else(|| {
            self.projects
                .iter()
                .map(|project| project.id)
                .max()
                .unwrap_or(0)
                + 1
        });
        let account = self.account_input.read(cx).value().trim().to_string();
        let token = self.token_input.read(cx).value().trim().to_string();
        if !token.is_empty() && self.saved_credential_ref.is_none() {
            self.set_toast(StatusToast::warning(
                "Click Save Token to validate this credential before creating the project.",
            ));
            cx.notify();
            return;
        }
        let previous = self
            .editing_project_id
            .and_then(|id| self.projects.iter().find(|project| project.id == id));
        if let Some(previous) = previous {
            if previous.provider == self.setup_provider
                && previous.provider.requires_endpoint()
                && previous.custom_host.as_deref() != Some(host.as_str())
                && self.saved_credential_ref == previous.credential_ref
                && self.saved_credential_ref.is_some()
            {
                self.set_toast(StatusToast::warning(
                    "Provider address changed. Connect a token for the new address or disconnect the old credential.",
                ));
                cx.notify();
                return;
            }
        }
        let credential_ref = self.saved_credential_ref.clone();
        if let Some(reference) = credential_ref.as_deref() {
            let expected = release_desk_store::provider_sources::connection::credential_key(
                self.setup_provider.as_str(),
                &account,
                self.setup_provider
                    .requires_endpoint()
                    .then_some(host.as_str()),
            );
            let expected_oauth =
                release_desk_store::provider_sources::connection::oauth_credential_key(
                    self.setup_provider.as_str(),
                    &account,
                    self.setup_provider
                        .requires_endpoint()
                        .then_some(host.as_str()),
                );
            let unchanged_legacy = previous.is_some_and(|project| {
                project.provider == self.setup_provider
                    && project.account == account
                    && project.custom_host.as_deref()
                        == self
                            .setup_provider
                            .requires_endpoint()
                            .then_some(host.as_str())
                    && project.credential_ref.as_deref() == Some(reference)
            });
            let managed_browser = self
                .setup_provider
                .credential_manager_reference(
                    self.setup_provider
                        .requires_endpoint()
                        .then_some(host.as_str()),
                )
                .as_deref()
                == Some(reference);
            if reference != expected
                && reference != expected_oauth
                && !unchanged_legacy
                && !managed_browser
            {
                self.set_toast(StatusToast::warning(
                    "The saved credential belongs to another account or provider address. Connect again.",
                ));
                cx.notify();
                return;
            }
        }
        let project = WorkspaceProject {
            id,
            name,
            directory,
            provider: self.setup_provider,
            account,
            custom_host: self.setup_provider.requires_endpoint().then_some(host),
            credential_ref,
            disk_layout: self.setup_layout,
            sources: self
                .editing_project_id
                .and_then(|id| self.projects.iter().find(|project| project.id == id))
                .filter(|project| project.provider == self.setup_provider)
                .map_or_else(Vec::new, |project| project.sources.clone()),
            repository_list_mode: self
                .editing_project_id
                .and_then(|id| self.projects.iter().find(|project| project.id == id))
                .map_or(RepositoryListMode::Grouped, |project| {
                    project.repository_list_mode
                }),
        };
        if let Err(error) = project.validate() {
            self.set_toast(StatusToast::warning(error));
            cx.notify();
            return;
        }
        if self
            .projects
            .iter()
            .any(|other| other.id != id && other.directory == project.directory)
        {
            self.set_toast(StatusToast::warning(
                "That directory already belongs to another project.",
            ));
            cx.notify();
            return;
        }
        let mut updated = self.settings.clone();
        if let Some(existing) = updated
            .projects
            .iter_mut()
            .find(|existing| existing.id == id)
        {
            *existing = project;
        } else {
            updated.projects.push(project);
        }
        if let Err(error) = settings::save(&updated) {
            self.set_toast(StatusToast::error(error));
            cx.notify();
            return;
        }
        self.projects = updated.projects.clone();
        self.settings = updated;
        self.selected_project_id = Some(id);
        self.project_section = ProjectSection::Overview;
        self.setup_active = false;
        self.editing_project_id = None;
        self.set_toast(StatusToast::success("Project saved on this computer."));
        cx.notify();
    }

    pub(crate) fn open_delete_confirm(
        &mut self,
        properties_project_id: Option<u128>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.project_properties_id = properties_project_id;
        self.delete_confirm = true;
        self.delete_confirm_error = None;
        self.delete_confirm_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn cancel_delete_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_confirm = false;
        self.delete_confirm_error = None;
        self.delete_confirm_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    pub(crate) fn delete_selected_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.delete_confirm {
            return;
        }
        let Some(id) = self.project_properties_id.or(self.selected_project_id) else {
            self.cancel_delete_confirm(window, cx);
            return;
        };
        let Some(project_name) = self
            .projects
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.clone())
        else {
            self.cancel_delete_confirm(window, cx);
            return;
        };
        let typed = self.delete_confirm_input.read(cx).value();
        if !crate::views::project_delete_dialog::delete_name_matches(&typed, &project_name) {
            return;
        }
        let mut updated = self.settings.clone();
        updated.projects.retain(|project| project.id != id);
        if let Err(error) = settings::save(&updated) {
            self.delete_confirm_error = Some(error.clone());
            self.set_toast(StatusToast::error(error));
            cx.notify();
            return;
        }
        self.projects = updated.projects.clone();
        self.settings = updated;
        self.jobs.remove_project(id);
        if let Some(cache) = &self.repo_cache
            && let Err(error) = cache.delete_project(id)
        {
            eprintln!("Warning: failed to clear cached rows for removed project {id}: {error}");
        }
        self.cleanup_after_project_removed(id);
        self.delete_confirm = false;
        self.delete_confirm_error = None;
        self.delete_confirm_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.set_toast(StatusToast::success(
            "Project removed from Release Desk. Local files were left untouched.",
        ));
        cx.notify();
    }

    pub(crate) fn cleanup_after_project_removed(&mut self, id: u128) {
        prune_deleted_project_history(&mut self.nav_history, &mut self.nav_index, id);
        if self.selected_project_id == Some(id) {
            self.workspace_cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            self.workspace_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            self.workspace_revision = self.workspace_revision.wrapping_add(1);
            self.selected_project_id = None;
            self.project_section = ProjectSection::Overview;
            self.tab = crate::state::WorkspaceTab::ProjectHub;
            self.release_state = Default::default();
            self.release_busy = false;
            self.release_type_busy = false;
            self.release_type_menu_open = false;
            self.release_scroll_handle
                .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
            self.release_scroll_generation
                .set(self.release_scroll_generation.get().wrapping_add(1));
            self.source_dialog = crate::views::project_sources::SourceDialog::Closed;
            self.repository_action_dialog = None;
            self.import_dialog = None;
        }
        if self.expanded_project_id == Some(id) {
            self.expanded_project_id = None;
        }
        if self.project_properties_id == Some(id) {
            self.project_properties_id = None;
        }
        if self.editing_project_id == Some(id) {
            self.editing_project_id = None;
            self.setup_active = false;
        }
        if self.git_update_project_id == Some(id) {
            self.git_update_project_id = None;
        }
        if self
            .project_cache_status
            .as_ref()
            .is_some_and(|status| status.project_id == id)
        {
            self.project_cache_status = None;
        }
    }

    pub(crate) fn change_selected_project(
        &mut self,
        change: impl FnOnce(&mut WorkspaceProject),
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.selected_project_id else {
            return;
        };
        let mut updated = self.settings.clone();
        let Some(project) = updated.projects.iter_mut().find(|project| project.id == id) else {
            return;
        };
        change(project);
        let valid_keys = project.selected_repo_keys();
        self.workspace_revision = self.workspace_revision.wrapping_add(1);
        self.jobs.project_mut(id).retain_valid_keys(&valid_keys);
        if let Some(cache) = &self.repo_cache {
            let _ = cache.retain_project_keys(id, &valid_keys);
        }
        self.release_state = Default::default();
        if let Err(error) = settings::save(&updated) {
            self.set_toast(StatusToast::error(error));
        } else {
            self.projects = updated.projects.clone();
            self.settings = updated;
            self.set_toast(StatusToast::success(
                "Project choices saved on this computer.",
            ));
        }
        cx.notify();
    }
}

pub(crate) fn prune_deleted_project_history(
    history: &mut Vec<crate::app::NavLocation>,
    index: &mut usize,
    deleted_id: u128,
) {
    let is_deleted = |loc: &crate::app::NavLocation| matches!(loc, crate::app::NavLocation::Project(pid, _) if *pid == deleted_id);
    let old_index = (*index).min(history.len().saturating_sub(1));
    let current_deleted = history.get(old_index).is_some_and(is_deleted);
    let mut removed_before = 0usize;
    let mut cursor = 0usize;
    history.retain(|loc| {
        let drop = is_deleted(loc);
        if drop && cursor < old_index {
            removed_before += 1;
        }
        cursor += 1;
        !drop
    });
    if history.is_empty() {
        history.push(crate::app::NavLocation::ProjectHub);
        *index = 0;
        return;
    }
    let adjusted = old_index
        .saturating_sub(removed_before)
        .min(history.len() - 1);
    if current_deleted {
        if let Some(hub_pos) = history
            .iter()
            .position(|loc| *loc == crate::app::NavLocation::ProjectHub)
        {
            *index = hub_pos;
        } else {
            history.push(crate::app::NavLocation::ProjectHub);
            *index = history.len() - 1;
        }
    } else {
        *index = adjusted;
    }
}

#[cfg(test)]
mod delete_history_tests {
    use super::prune_deleted_project_history;
    use crate::app::NavLocation;
    use crate::workspace::ProjectSection;

    #[test]
    fn prunes_deleted_project_and_preserves_current_other_location() {
        let mut history = vec![
            NavLocation::ProjectHub,
            NavLocation::Project(1, ProjectSection::Overview),
            NavLocation::AppStore,
            NavLocation::Project(1, ProjectSection::Releases),
            NavLocation::Project(2, ProjectSection::Repositories),
        ];
        let mut index = 4;

        prune_deleted_project_history(&mut history, &mut index, 1);

        assert_eq!(
            history,
            vec![
                NavLocation::ProjectHub,
                NavLocation::AppStore,
                NavLocation::Project(2, ProjectSection::Repositories),
            ]
        );
        assert_eq!(
            history[index],
            NavLocation::Project(2, ProjectSection::Repositories)
        );
    }

    #[test]
    fn navigates_to_project_hub_when_current_project_is_deleted() {
        let mut history = vec![
            NavLocation::ProjectHub,
            NavLocation::Project(1, ProjectSection::Overview),
            NavLocation::AppStore,
        ];
        let mut index = 1;

        prune_deleted_project_history(&mut history, &mut index, 1);

        assert_eq!(
            history,
            vec![NavLocation::ProjectHub, NavLocation::AppStore]
        );
        assert_eq!(history[index], NavLocation::ProjectHub);
    }

    #[test]
    fn restores_project_hub_when_all_history_entries_are_deleted() {
        let mut history = vec![NavLocation::Project(7, ProjectSection::Overview)];
        let mut index = 0;

        prune_deleted_project_history(&mut history, &mut index, 7);

        assert_eq!(history, vec![NavLocation::ProjectHub]);
        assert_eq!(index, 0);
    }

    #[test]
    fn appends_project_hub_when_current_project_deleted_without_existing_hub() {
        let mut history = vec![
            NavLocation::Project(2, ProjectSection::Overview),
            NavLocation::Project(1, ProjectSection::Overview),
        ];
        let mut index = 1;

        prune_deleted_project_history(&mut history, &mut index, 1);

        assert_eq!(
            history,
            vec![
                NavLocation::Project(2, ProjectSection::Overview),
                NavLocation::ProjectHub,
            ]
        );
        assert_eq!(history[index], NavLocation::ProjectHub);
    }
}
