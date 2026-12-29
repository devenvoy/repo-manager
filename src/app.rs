//! Release Desk main application state, shell orchestration, and layout rendering.

use crate::components::motion_button::Button;
use crate::components::{render_header, render_sidebar};
use crate::settings::{self, Appearance, Settings, StartView};
use crate::state::WorkspaceTab;
use crate::views;
use crate::workspace::{
    AuthModeChoice, ProjectSection, ProviderChoice, WorkspaceProject,
    find_saved_accounts_for_provider,
};
use crate::workspace_sources::WorkspaceSource;
use gpui_kit::base::Disableable as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Styled as _, Window, div,
};
use release_desk_application::event::EventBroadcaster;
use release_desk_application::use_case::auth::AuthenticateProviderUseCase;
use release_desk_core::port::SecretStorePort as _;
use release_desk_core::project::DiskLayout;
use release_desk_store::auth::{ModalWebviewAuthPort, SystemBrowserAuthPort};
use release_desk_store::credentials::OsSecretStore;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum NavLocation {
    ProjectHub,
    Project(u128, ProjectSection),
    AppStore,
    AppDetail(String),
    Settings,
}

fn find_open_settings_window(cx: &mut gpui_kit::App) -> Option<gpui_kit::AnyWindowHandle> {
    use gpui_kit::base::Root;

    let settings_type = std::any::TypeId::of::<views::settings_window::SettingsWindowView>();
    cx.windows().into_iter().find(|handle| {
        handle
            .update(cx, |_, window, app| {
                window
                    .root::<Root>()
                    .flatten()
                    .is_some_and(|root| root.read(app).view().entity_type() == settings_type)
            })
            .unwrap_or(false)
    })
}

/// Opens the single modeless Settings utility window, or brings it to the front.
pub(crate) fn open_settings_window(app: Entity<ReleaseDesk>, cx: &mut gpui_kit::App) {
    if let Some(handle) = find_open_settings_window(cx) {
        let _ = handle.update(cx, |_, window, _| window.activate_window());
        app.update(cx, |this, cx| {
            this.settings_window_handle = Some(handle);
            cx.notify();
        });
        return;
    }
    views::settings_window::SettingsWindowView::open(app.clone(), cx);
    let handle = find_open_settings_window(cx);
    app.update(cx, |this, cx| {
        this.settings_window_handle = handle;
        cx.notify();
    });
}

#[derive(Clone)]
pub struct SchedulerConfig {
    pub clock: Arc<dyn crate::modules::scheduler_service::Clock>,
    pub focus_cooldown: std::time::Duration,
    pub check_interval: std::time::Duration,
    pub startup_delay: std::time::Duration,
    pub auto_start: bool,
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            clock: Arc::new(crate::modules::scheduler_service::SystemClock),
            focus_cooldown: crate::modules::scheduler_service::DEFAULT_FOCUS_COOLDOWN,
            check_interval: crate::modules::scheduler_service::DEFAULT_CHECK_INTERVAL,
            startup_delay: std::time::Duration::from_millis(25),
            auto_start: !cfg!(test),
        }
    }
}

pub struct ReleaseDesk {
    pub(crate) settings: Settings,
    pub(crate) projects: Vec<WorkspaceProject>,
    pub(crate) tab: WorkspaceTab,
    pub(crate) selected_project_id: Option<u128>,
    pub(crate) project_section: ProjectSection,
    pub(crate) delete_confirm: bool,
    pub(crate) delete_confirm_input: Entity<InputState>,
    pub(crate) delete_confirm_error: Option<String>,
    pub(crate) setup_active: bool,
    pub(crate) setup_step: usize,
    pub(crate) editing_project_id: Option<u128>,
    pub(crate) setup_provider: ProviderChoice,
    pub(crate) setup_layout: DiskLayout,
    pub(crate) name_input: Entity<InputState>,
    pub(crate) directory_input: Entity<InputState>,
    pub(crate) account_input: Entity<InputState>,
    pub(crate) custom_host_input: Entity<InputState>,
    pub(crate) token_input: Entity<InputState>,
    pub(crate) source_input: Entity<InputState>,
    pub(crate) source_search: Entity<InputState>,
    pub(crate) repo_search: Entity<InputState>,
    pub(crate) repository_action_confirmation: Entity<InputState>,
    pub(crate) repository_action_dialog: Option<(
        crate::workspace_sources::RepoKey,
        views::project_repository_status::RepositoryAction,
    )>,
    pub(crate) source_dialog: views::project_sources::SourceDialog,
    pub(crate) source_busy: bool,
    pub(crate) source_destinations: std::collections::HashMap<
        crate::workspace_sources::RepoKey,
        release_desk_git::DestinationKind,
    >,
    pub(crate) source_destination_pending: bool,
    pub(crate) source_destination_revision: u64,
    pub(crate) store_items: Vec<crate::store_catalog::StoreApp>,
    pub(crate) selected_app_id: Option<String>,
    pub(crate) selected_store_release: Option<String>,
    pub(crate) selected_store_image: Option<usize>,
    pub(crate) store_search: Entity<InputState>,
    pub(crate) store_category: String,
    pub(crate) store_filter: crate::controllers::store_controller::StoreFilter,
    pub(crate) store_sort: crate::controllers::store_controller::StoreSort,
    pub(crate) store_busy: bool,
    pub(crate) store_revision: u64,
    pub(crate) store_install_states:
        std::collections::HashMap<String, release_desk_core::app_catalog::AppActionState>,
    pub(crate) store_probe_revision: u64,
    pub(crate) store_activities:
        std::collections::HashMap<String, crate::controllers::store_controller::StoreActivity>,
    pub(crate) jobs: crate::controllers::job_registry::JobRegistry,
    pub(crate) repo_cache: Option<Arc<crate::modules::repo_cache::RepoCache>>,
    pub(crate) volume_limiter: Arc<crate::modules::scheduler_service::VolumeConcurrencyLimiter>,
    pub(crate) trigger_coalescer: crate::modules::scheduler_service::TriggerCoalescer,
    pub(crate) scheduler_config: SchedulerConfig,
    pub(crate) visible_repo_keys:
        Arc<std::sync::Mutex<std::collections::HashSet<crate::workspace_sources::RepoKey>>>,
    pub(crate) scheduler_batches_started: usize,
    pub(crate) focus_handle: gpui_kit::FocusHandle,
    pub(crate) repo_list_scroll: gpui_kit::UniformListScrollHandle,
    pub(crate) repo_detail_scroll: gpui_kit::ScrollHandle,
    #[cfg(not(target_os = "macos"))]
    pub(crate) menu_bar: gpui_kit::Entity<gpui_kit::component::menu::AppMenuBar>,
    pub(crate) commits_collapsed: bool,
    pub(crate) selected_editor_id: String,
    pub(crate) available_editors: Vec<views::project_repository_status::ExternalEditor>,
    pub(crate) editor_menu_open: bool,
    pub(crate) git_update_queue: Vec<crate::git_update_queue::GitUpdateJob>,
    pub(crate) git_update_queue_open: bool,
    pub(crate) git_update_project_id: Option<u128>,
    pub(crate) git_update_queue_scroll: gpui_kit::ScrollHandle,
    pub(crate) sidebar_open: bool,
    pub(crate) sidebar_anim_gen: u64,
    pub(crate) expanded_project_id: Option<u128>,
    pub(crate) activity_panel_open: bool,
    pub(crate) activity_tab: views::activity_panel::ActivityTab,
    pub(crate) settings_window_handle: Option<gpui_kit::AnyWindowHandle>,
    pub(crate) project_properties_id: Option<u128>,
    pub(crate) project_properties_tab: views::project_properties_dialog::ProjectPropertiesTab,
    pub(crate) cmdk_open: bool,
    pub(crate) cmdk_search: Entity<InputState>,
    pub(crate) cmdk_selected_index: usize,
    pub(crate) import_picker_open: bool,
    pub(crate) project_cache_status: Option<crate::controllers::git_controller::ProjectCacheStatus>,
    pub(crate) workspace_revision: u64,
    pub(crate) workspace_cancel: Arc<std::sync::atomic::AtomicBool>,
    pub(crate) icon_revision: u64,
    pub(crate) release_state: crate::workspace_releases::ReleaseViewState,
    pub(crate) release_busy: bool,
    pub(crate) release_downloading: std::collections::HashSet<String>,
    pub(crate) release_expanded: std::collections::HashSet<String>,
    pub(crate) release_queue: Vec<crate::release_queue::DownloadJob>,
    pub(crate) release_queue_open: bool,
    pub(crate) release_queue_scroll: gpui_kit::ScrollHandle,
    pub(crate) release_type_busy: bool,
    pub(crate) release_type_menu_open: bool,
    pub(crate) release_scroll_handle: gpui_kit::ScrollHandle,
    pub(crate) release_scroll_generation: std::rc::Rc<std::cell::Cell<u64>>,
    pub(crate) message: String,
    pub(crate) pending_toasts:
        std::collections::VecDeque<crate::controllers::job_registry::StatusToast>,
    #[allow(dead_code)]
    pub(crate) last_toast: Option<crate::controllers::job_registry::StatusToast>,
    pub(crate) nav_history: Vec<NavLocation>,
    pub(crate) nav_index: usize,
    pub(crate) nav_revision: u64,
    pub(crate) nav_direction: f32,
    pub(crate) secret_store: Arc<OsSecretStore>,
    #[allow(dead_code)]
    pub(crate) auth_uc: AuthenticateProviderUseCase,
    pub(crate) selected_saved_account: Option<String>,
    pub(crate) saved_credential_ref: Option<String>,
    pub(crate) auth_mode_choice: AuthModeChoice,
    pub(crate) auth_status_message: Option<String>,
    pub(crate) detected_system_credential: Option<(String, String)>,
    pub(crate) credential_discovery_revision: u64,
    pub(crate) device_flow_user_code: Option<String>,
    pub(crate) device_flow_verification_uri: Option<String>,
    pub(crate) device_flow_canceller: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub(crate) active_webview_child: Option<std::process::Child>,
    pub(crate) last_browser_open: Option<(String, std::time::Instant)>,
    pub(crate) import_dialog: Option<views::import_dialog::ImportDialogState>,
}

pub(crate) fn project_auth_token(
    project: &WorkspaceProject,
    secret_store: &OsSecretStore,
) -> Result<Option<String>, String> {
    let Some(reference) = &project.credential_ref else {
        return Ok(None);
    };
    if reference.starts_with("gcm:") {
        if project
            .provider
            .credential_manager_reference(project.custom_host.as_deref())
            .as_deref()
            != Some(reference)
        {
            return Err("Git Credential Manager account belongs to another provider".into());
        }
        let host = project
            .provider
            .credential_manager_host()
            .ok_or("Unsupported browser account")?;
        let path = (project.provider == ProviderChoice::AzureDevOps).then(|| {
            project
                .custom_host
                .as_deref()
                .unwrap_or_default()
                .trim_start_matches("https://dev.azure.com/")
                .trim_matches('/')
        });
        let (_, token) = OsSecretStore::credential_manager_account(host, path)
            .map_err(|error| error.to_string())?;
        return Ok(Some(token));
    }
    match secret_store.get_secret(reference) {
        Ok(Some(stored)) if !stored.is_empty() => {
            if let Some(mut oauth) =
                release_desk_store::auth::StoredOAuthCredential::decode(&stored)
            {
                let token = oauth.resolve_access_token()?.to_string();
                let refreshed = oauth.encode()?;
                if refreshed != stored {
                    secret_store
                        .set_secret(reference, &refreshed)
                        .map_err(|error| {
                            format!("Cannot save refreshed OAuth credential: {error}")
                        })?;
                }
                Ok(Some(token))
            } else {
                Ok(Some(stored))
            }
        }
        Ok(_) => Err("Selected project credential is missing. Connect the account again.".into()),
        Err(error) => Err(format!("Cannot read selected project credential: {error}")),
    }
}

pub(crate) fn find_webview_binary() -> Option<std::path::PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("release-desk-webview");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let local = std::path::PathBuf::from("bin/release-desk-webview");
    if local.is_file() {
        return Some(local);
    }
    let target = std::path::PathBuf::from("target/release/release-desk-webview");
    if target.is_file() {
        return Some(target);
    }
    None
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ProjectLoadAction {
    None,
    Releases,
}

pub(crate) fn project_load_action(
    section: ProjectSection,
    _git_busy: bool,
    _no_status: bool,
    release_busy: bool,
    releases_not_loaded: bool,
) -> ProjectLoadAction {
    // Repositories paints cached state immediately (<100ms) and NEVER auto-runs inspect/fetch on tab visit;
    // revalidation runs from the project-scoped scheduler (startup, focus, 15m interval, or manual Check now).
    match section {
        ProjectSection::Releases if !release_busy && releases_not_loaded => {
            ProjectLoadAction::Releases
        }
        _ => ProjectLoadAction::None,
    }
}

impl ReleaseDesk {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new_with_config(SchedulerConfig::default(), window, cx)
    }

    pub fn new_with_config(
        scheduler_config: SchedulerConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (settings, mut message) = match settings::load() {
            Ok(settings) => (settings, String::new()),
            Err(error) => (Settings::default(), error),
        };
        let projects = settings.projects.clone();
        let (tab, initial_loc) = match settings.start_view {
            StartView::ProjectHub => (WorkspaceTab::ProjectHub, NavLocation::ProjectHub),
            StartView::AppStore => (WorkspaceTab::AppStore, NavLocation::AppStore),
        };
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("e.g. Product Suite"));
        let directory_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("/path/to/project/directory"));
        let account_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Account or organization"));
        let custom_host_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://git.example.com"));
        let token_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Personal access token"));
        let source_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Handle or profile URL"));
        let source_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search repositories"));
        cx.observe(&source_search, |_, _, cx| cx.notify()).detach();
        let repo_search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a repository"));
        cx.observe(&repo_search, |_, _, cx| cx.notify()).detach();
        let repository_action_confirmation =
            cx.new(|cx| InputState::new(window, cx).placeholder("Type repository name"));
        let store_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search apps and releases"));
        cx.observe(&store_search, |_, _, cx| cx.notify()).detach();
        let secret_store = Arc::new(OsSecretStore::new());
        let browser_auth = Arc::new(SystemBrowserAuthPort::new());
        let webview_auth = Arc::new(ModalWebviewAuthPort::new());
        let auth_uc = AuthenticateProviderUseCase::new(
            secret_store.clone(),
            browser_auth.clone(),
            webview_auth.clone(),
            EventBroadcaster::default(),
        );
        let selected_editor_id = "finder".to_string();
        let (editor_tx, editor_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = editor_tx.send(views::project_repository_status::available_editors());
        });
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                match editor_rx.try_recv() {
                    Ok(editors) => {
                        let _ = this.update_in(cx, |this, _, cx| {
                            if this.selected_editor_id == "finder" {
                                if let Some(editor) = editors.iter().find(|editor| {
                                    matches!(
                                        editor.id,
                                        "vscode" | "cursor" | "xcode" | "android-studio"
                                    )
                                }) {
                                    this.selected_editor_id = editor.id.to_string();
                                }
                            }
                            this.available_editors = editors;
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
        let catalog_path = crate::store_catalog::catalog_path(&crate::workspace::expand_directory(
            &settings.library_dir,
        ));
        let store_items = match crate::store_catalog::load_for_startup(&catalog_path) {
            Ok(items) => items,
            Err(error) => {
                message = error;
                Vec::new()
            }
        };
        let store_projects = projects.clone();
        let mut artwork_items = store_items.clone();
        let (store_tx, store_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            crate::store_catalog::validate_cached_artwork(&mut artwork_items);
            crate::store_catalog::refresh_local_artwork(&mut artwork_items, &store_projects);
            let _ = store_tx.send(artwork_items);
        });
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(100))
                    .await;
                match store_rx.try_recv() {
                    Ok(items) => {
                        let _ = this.update_in(cx, |this, _, cx| {
                            if this.store_revision == 0 {
                                this.store_items = items;
                                cx.notify();
                            }
                        });
                        return;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                }
            }
        })
        .detach();
        let cmdk_search = cx
            .new(|cx| InputState::new(window, cx).placeholder("Jump to view, window, or command…"));
        cx.observe(&cmdk_search, |this: &mut Self, _, cx| {
            this.cmdk_selected_index = 0;
            cx.notify();
        })
        .detach();
        let delete_confirm_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Type project name to confirm"));
        cx.observe(&delete_confirm_input, |this: &mut Self, _, cx| {
            this.delete_confirm_error = None;
            cx.notify();
        })
        .detach();
        let mut app = Self {
            settings,
            projects,
            tab,
            selected_project_id: None,
            project_section: ProjectSection::Overview,
            delete_confirm: false,
            delete_confirm_input,
            delete_confirm_error: None,
            setup_active: false,
            setup_step: 0,
            editing_project_id: None,
            setup_provider: ProviderChoice::GitHub,
            setup_layout: DiskLayout::Grouped,
            name_input,
            directory_input,
            account_input,
            custom_host_input,
            token_input,
            source_input,
            source_search,
            repo_search,
            repository_action_confirmation,
            repository_action_dialog: None,
            source_dialog: Default::default(),
            source_busy: false,
            source_destinations: Default::default(),
            source_destination_pending: false,
            source_destination_revision: 0,
            store_items,
            selected_app_id: None,
            selected_store_release: None,
            selected_store_image: None,
            store_search,
            store_category: "All".into(),
            store_filter: Default::default(),
            store_sort: Default::default(),
            store_busy: false,
            store_revision: 0,
            store_install_states: Default::default(),
            store_probe_revision: 0,
            store_activities: Default::default(),
            jobs: Default::default(),
            repo_cache: {
                #[cfg(test)]
                {
                    None
                }
                #[cfg(not(test))]
                {
                    crate::modules::repo_cache::RepoCache::open_default()
                        .ok()
                        .map(Arc::new)
                }
            },
            volume_limiter: Arc::new(
                crate::modules::scheduler_service::VolumeConcurrencyLimiter::with_clock(
                    scheduler_config.clock.clone(),
                ),
            ),
            trigger_coalescer: crate::modules::scheduler_service::TriggerCoalescer::new(
                scheduler_config.clock.clone(),
            ),
            scheduler_config,
            visible_repo_keys: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
            scheduler_batches_started: 0,
            focus_handle: cx.focus_handle(),
            repo_list_scroll: gpui_kit::UniformListScrollHandle::new(),
            repo_detail_scroll: gpui_kit::ScrollHandle::new(),
            #[cfg(not(target_os = "macos"))]
            menu_bar: gpui_kit::component::menu::AppMenuBar::new(cx),
            commits_collapsed: false,
            selected_editor_id,
            available_editors: Vec::new(),
            editor_menu_open: false,
            git_update_queue: Vec::new(),
            git_update_queue_open: false,
            git_update_project_id: None,
            git_update_queue_scroll: gpui_kit::ScrollHandle::new(),
            sidebar_open: true,
            sidebar_anim_gen: 0,
            expanded_project_id: None,
            activity_panel_open: false,
            activity_tab: views::activity_panel::ActivityTab::GitUpdates,
            settings_window_handle: None,
            project_properties_id: None,
            project_properties_tab: views::project_properties_dialog::ProjectPropertiesTab::General,
            cmdk_open: false,
            cmdk_search,
            cmdk_selected_index: 0,
            import_picker_open: false,
            project_cache_status: None,
            workspace_revision: 0,
            workspace_cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            icon_revision: 0,
            release_state: Default::default(),
            release_busy: false,
            release_downloading: Default::default(),
            release_expanded: Default::default(),
            release_queue: Vec::new(),
            release_queue_open: false,
            release_queue_scroll: gpui_kit::ScrollHandle::new(),
            release_type_busy: false,
            release_type_menu_open: false,
            release_scroll_handle: gpui_kit::ScrollHandle::new(),
            release_scroll_generation: std::rc::Rc::new(std::cell::Cell::new(0)),
            message,
            pending_toasts: std::collections::VecDeque::new(),
            last_toast: None,
            nav_history: vec![initial_loc],
            nav_index: 0,
            nav_revision: 0,
            nav_direction: 1.0,
            secret_store,
            auth_uc,
            selected_saved_account: None,
            saved_credential_ref: None,
            auth_mode_choice: AuthModeChoice::OAuthBrowser,
            auth_status_message: None,
            detected_system_credential: None,
            credential_discovery_revision: 0,
            device_flow_user_code: None,
            device_flow_verification_uri: None,
            device_flow_canceller: None,
            active_webview_child: None,
            last_browser_open: None,
            import_dialog: None,
        };
        app.hydrate_all_projects_from_cache();
        app.apply_appearance(window, cx);
        app.focus_handle.focus(window, cx);
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.on_window_focus(cx);
            }
        })
        .detach();
        if app.scheduler_config.auto_start {
            app.start_scheduler_loop(window, cx);
        }
        cx.spawn_in(window, async move |this, cx| {
            let _ = this.update_in(cx, |this, _, cx| this.refresh_store_install_states(cx));
        })
        .detach();
        let cleanup_dirs: Vec<std::path::PathBuf> =
            app.projects.iter().map(|p| p.directory.clone()).collect();
        if !cleanup_dirs.is_empty() {
            std::thread::spawn(move || {
                let _ = release_desk_git::cleanup_stale_partial_clones(&cleanup_dirs);
            });
        }
        let download_requests: Vec<(String, std::path::PathBuf)> = app
            .projects
            .iter()
            .flat_map(|project| &project.sources)
            .filter_map(WorkspaceSource::avatar_cache_request)
            .collect();

        if !download_requests.is_empty() {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                for (url, path) in download_requests {
                    if !path.is_file() {
                        let _ = release_desk_store::source_fetcher::cache_avatar(&url, &path);
                    }
                }
                let _ = tx.send(());
            });
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(100))
                        .await;
                    if rx.try_recv().is_ok() {
                        let _ = this.update_in(cx, |_, _, cx| cx.notify());
                        return;
                    }
                }
            })
            .detach();
        }
        app
    }

    pub(crate) fn navigate_to(&mut self, loc: NavLocation, cx: &mut Context<Self>) {
        if self.nav_index < self.nav_history.len() && self.nav_history[self.nav_index] == loc {
            return;
        }
        if self.nav_index + 1 < self.nav_history.len() {
            self.nav_history.truncate(self.nav_index + 1);
        }
        self.nav_history.push(loc.clone());
        self.nav_index = self.nav_history.len() - 1;
        self.nav_revision = self.nav_revision.wrapping_add(1);
        self.nav_direction = 1.0;
        self.apply_nav_location(loc, cx);
        cx.notify();
    }

    pub(crate) fn apply_nav_location(&mut self, loc: NavLocation, cx: &mut Context<Self>) {
        self.selected_store_image = None;
        let next_project = match &loc {
            NavLocation::Project(id, _) => Some(*id),
            _ => None,
        };
        let project_changed = next_project != self.selected_project_id;
        if project_changed {
            self.workspace_cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            self.workspace_cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
            self.workspace_revision = self.workspace_revision.wrapping_add(1);
            self.release_state = Default::default();
            self.release_busy = false;
            self.release_type_busy = false;
            self.release_type_menu_open = false;
            self.release_scroll_handle
                .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
            self.release_scroll_generation
                .set(self.release_scroll_generation.get().wrapping_add(1));
            self.source_dialog = views::project_sources::SourceDialog::Closed;
        }
        match loc {
            NavLocation::ProjectHub => {
                self.tab = WorkspaceTab::ProjectHub;
                self.selected_project_id = None;
                self.setup_active = false;
            }
            NavLocation::Project(id, section) => {
                self.tab = WorkspaceTab::ProjectHub;
                self.selected_project_id = Some(id);
                self.expanded_project_id = Some(id);
                self.project_section = section;
                self.setup_active = false;
            }
            NavLocation::AppStore => {
                self.selected_project_id = None;
                self.tab = WorkspaceTab::AppStore;
                self.selected_app_id = None;
                self.selected_store_release = None;
            }
            NavLocation::AppDetail(id) => {
                self.selected_project_id = None;
                self.tab = WorkspaceTab::AppStore;
                if self.selected_app_id.as_deref() != Some(id.as_str()) {
                    self.selected_store_release = None;
                }
                self.selected_app_id = Some(id);
            }
            NavLocation::Settings => {
                self.selected_project_id = None;
                self.tab = WorkspaceTab::Settings;
                self.setup_active = false;
            }
        }
        if let Some(project_id) = self.selected_project_id {
            self.prefetch_project_data(project_id, cx);
        } else if self.tab == WorkspaceTab::AppStore {
            self.refresh_store_install_states(cx);
        }
    }

    pub(crate) fn set_toast(&mut self, toast: crate::controllers::job_registry::StatusToast) {
        self.message = toast.text.clone();
        self.last_toast = Some(toast.clone());
        self.pending_toasts.push_back(toast);
    }

    pub(crate) fn set_quiet_message(&mut self, message: impl Into<String>) {
        self.message = message.into();
    }

    pub fn set_repo_cache(&mut self, cache: Arc<crate::modules::repo_cache::RepoCache>) {
        self.repo_cache = Some(cache);
        for project in &self.projects {
            let pid = project.id;
            if let Some(state) = self.jobs.project(pid)
                && state.cache_hydrated
            {
                self.jobs.project_mut(pid).cache_hydrated = false;
            }
        }
        self.hydrate_all_projects_from_cache();
    }

    pub(crate) fn hydrate_all_projects_from_cache(&mut self) {
        let ids: Vec<u128> = self.projects.iter().map(|p| p.id).collect();
        for id in ids {
            self.hydrate_project_from_cache(id);
        }
    }

    pub(crate) fn hydrate_project_from_cache(&mut self, project_id: u128) {
        let Some(cache) = &self.repo_cache else {
            return;
        };
        let valid_keys = self
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .map(WorkspaceProject::selected_repo_keys)
            .unwrap_or_default();
        let runtime = self.jobs.project_mut(project_id);
        if runtime.cache_hydrated {
            return;
        }
        let mut records = cache.load_project_repos(project_id);
        if !valid_keys.is_empty() {
            records.retain(|k, _| valid_keys.contains(k));
        }
        if !records.is_empty() {
            runtime.hydrate_from_records(records);
        } else {
            runtime.cache_hydrated = true;
        }
    }

    pub(crate) fn start_scheduler_loop(&self, window: &mut Window, cx: &mut Context<Self>) {
        let startup_delay = self.scheduler_config.startup_delay;
        let check_interval = self.scheduler_config.check_interval;
        cx.spawn_in(window, async move |this, cx| {
            if !startup_delay.is_zero() {
                cx.background_executor().timer(startup_delay).await;
            }
            let Ok(()) = this.update_in(cx, |this, _, cx| this.trigger_startup_scheduler(cx))
            else {
                return;
            };
            loop {
                cx.background_executor().timer(check_interval).await;
                let Ok(()) = this.update_in(cx, |this, _, cx| this.trigger_interval_scheduler(cx))
                else {
                    return;
                };
            }
        })
        .detach();
    }

    pub(crate) fn on_window_focus(&mut self, cx: &mut Context<Self>) {
        if let Some(pid) = self.selected_project_id {
            self.schedule_revalidation(
                pid,
                crate::modules::scheduler_service::TriggerKind::Focus,
                cx,
            );
        }
    }

    #[allow(dead_code)]
    pub(crate) fn trigger_startup_scheduler(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<u128> = if let Some(selected) = self.selected_project_id {
            let mut order = vec![selected];
            order.extend(
                self.projects
                    .iter()
                    .map(|p| p.id)
                    .filter(|&id| id != selected),
            );
            order
        } else {
            self.projects.iter().map(|p| p.id).collect()
        };
        for id in ids {
            self.schedule_revalidation(
                id,
                crate::modules::scheduler_service::TriggerKind::Startup,
                cx,
            );
        }
    }

    #[allow(dead_code)]
    pub(crate) fn trigger_interval_scheduler(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<u128> = self.projects.iter().map(|p| p.id).collect();
        for id in ids {
            self.schedule_revalidation(
                id,
                crate::modules::scheduler_service::TriggerKind::Interval,
                cx,
            );
        }
    }

    pub(crate) fn prefetch_project_data(&mut self, project_id: u128, cx: &mut Context<Self>) {
        if self.selected_project_id != Some(project_id) {
            return;
        }
        self.hydrate_project_from_cache(project_id);
        let runtime = self.jobs.project(project_id);
        let git_busy = runtime.is_some_and(|s| s.is_inspect_or_check_busy() || s.is_clone_busy());
        let no_status = runtime.is_none_or(|s| s.repos().is_empty());
        match project_load_action(
            self.project_section,
            git_busy,
            no_status,
            self.release_busy,
            matches!(
                self.release_state,
                crate::workspace_releases::ReleaseViewState::NotLoaded
            ),
        ) {
            ProjectLoadAction::Releases => self.refresh_releases(cx),
            ProjectLoadAction::None => {}
        }
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        self.sidebar_anim_gen = self.sidebar_anim_gen.wrapping_add(1).max(1);
        cx.notify();
    }

    pub(crate) fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.nav_index > 0 {
            self.nav_index -= 1;
            self.nav_revision = self.nav_revision.wrapping_add(1);
            self.nav_direction = -1.0;
            let loc = self.nav_history[self.nav_index].clone();
            self.apply_nav_location(loc, cx);
            cx.notify();
        }
    }

    pub(crate) fn go_forward(&mut self, cx: &mut Context<Self>) {
        if self.nav_index + 1 < self.nav_history.len() {
            self.nav_index += 1;
            self.nav_revision = self.nav_revision.wrapping_add(1);
            self.nav_direction = 1.0;
            let loc = self.nav_history[self.nav_index].clone();
            self.apply_nav_location(loc, cx);
            cx.notify();
        }
    }

    pub(crate) fn apply_appearance(&self, window: &Window, cx: &mut Context<Self>) {
        let mode = match self.settings.appearance {
            Appearance::System => ThemeMode::from(window.appearance()),
            Appearance::Light => ThemeMode::Light,
            Appearance::Dark => ThemeMode::Dark,
        };
        Theme::change(mode, None, cx);
        Theme::sync_scrollbar_appearance(cx);
        let is_dark = mode.is_dark();
        let accent = self.settings.accent;
        Theme::update(cx, |theme| {
            crate::styles::apply_theme(theme, is_dark, accent);
        });
    }

    pub(crate) fn set_accent(
        &mut self,
        accent: crate::styles::AccentPreset,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.accent = accent;
        let _ = settings::save(&self.settings);
        self.apply_appearance(window, cx);
        self.set_toast(crate::controllers::job_registry::StatusToast::success(
            format!("Accent changed to {}", accent.label()),
        ));
        cx.notify();
    }

    pub(crate) fn set_appearance(
        &mut self,
        appearance: Appearance,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.appearance = appearance;
        let _ = settings::save(&self.settings);
        self.apply_appearance(window, cx);
        self.set_toast(crate::controllers::job_registry::StatusToast::success(
            format!("Theme changed to {:?}", appearance),
        ));
        cx.notify();
    }

    pub(crate) fn dismiss_active_dialog(&mut self, cx: &mut Context<Self>) {
        if self.cmdk_open {
            self.cmdk_open = false;
            cx.notify();
        } else if self.delete_confirm {
            self.delete_confirm = false;
            self.delete_confirm_error = None;
            cx.notify();
        } else if self.project_properties_id.take().is_some() {
            cx.notify();
        } else if self.repository_action_dialog.is_some() {
            self.cancel_repository_action(cx);
        } else if self.import_dialog.is_some() {
            self.cancel_import_dialog(cx);
        } else if self.import_picker_open {
            self.import_picker_open = false;
            cx.notify();
        } else if self.selected_store_image.take().is_some() {
            cx.notify();
        } else if self.activity_panel_open {
            self.activity_panel_open = false;
            cx.notify();
        } else if self.git_update_queue_open {
            self.git_update_queue_open = false;
            cx.notify();
        } else if self.source_dialog != views::project_sources::SourceDialog::Closed {
            self.source_dialog = views::project_sources::SourceDialog::Closed;
            cx.notify();
        } else if self.editor_menu_open {
            self.editor_menu_open = false;
            cx.notify();
        } else if self.release_type_menu_open {
            self.release_type_menu_open = false;
            cx.notify();
        } else if self.release_queue_open {
            self.release_queue_open = false;
            cx.notify();
        }
    }

    fn sidebar_project_statuses(
        &self,
    ) -> std::collections::HashMap<u128, crate::components::sidebar::ProjectSidebarStatus> {
        let mut statuses = std::collections::HashMap::with_capacity(self.projects.len());
        for project in &self.projects {
            let Some(runtime) = self.jobs.project(project.id) else {
                continue;
            };
            let mut updates = 0usize;
            let mut issues = 0usize;
            for key in project.selected_repo_keys() {
                if let Some(entry) = runtime.repo(&key) {
                    let row = entry.row_summary();
                    if row.has_update {
                        updates += 1;
                    }
                    if row.has_failed
                        || !entry.record().stale_locks.is_empty()
                        || entry.is_incomplete()
                    {
                        issues += 1;
                    }
                }
            }
            statuses.insert(
                project.id,
                crate::components::sidebar::ProjectSidebarStatus { updates, issues },
            );
        }
        statuses
    }

    fn hub_project_healths(&self) -> std::collections::HashMap<u128, views::hub::HubProjectHealth> {
        let mut healths = std::collections::HashMap::with_capacity(self.projects.len());
        for project in &self.projects {
            // Prefer the first source's cached org avatar (matching `docs/redesign-app.html`).
            let mut health = views::hub::HubProjectHealth {
                artwork_path: project
                    .sources
                    .iter()
                    .find_map(|source| source.avatar_cache_request().map(|(_, path)| path)),
                ..Default::default()
            };

            if let Some(runtime) = self.jobs.project(project.id) {
                health.last_checked_at = runtime.last_checked_at;
                for key in project.selected_repo_keys() {
                    if let Some(entry) = runtime.repo(&key) {
                        if health.artwork_path.is_none() {
                            health.artwork_path = entry.presentation().icon_path.clone();
                        }
                        let row = entry.row_summary();
                        let has_stale_lock = !entry.record().stale_locks.is_empty();
                        let has_other_issue = row.has_failed || entry.is_incomplete();
                        if has_stale_lock {
                            health.locks += 1;
                        } else if has_other_issue {
                            health.issues += 1;
                        } else if row.has_update {
                            health.updates += 1;
                        } else if row.is_checked {
                            health.clean += 1;
                        }
                    }
                }
            }
            healths.insert(project.id, health);
        }
        healths
    }

    fn build_breadcrumbs(&self) -> Vec<crate::components::header::Breadcrumb> {
        use crate::components::header::{Breadcrumb, BreadcrumbTarget};
        match self.tab {
            WorkspaceTab::AppStore => {
                if let Some(app_title) = self
                    .selected_app_id
                    .as_deref()
                    .and_then(|id| self.store_items.iter().find(|item| item.key == id))
                    .map(crate::store_catalog::StoreApp::display_name)
                {
                    vec![
                        Breadcrumb::link("App Store", BreadcrumbTarget::AppStore),
                        Breadcrumb::current(app_title),
                    ]
                } else {
                    vec![Breadcrumb::current("App Store")]
                }
            }
            WorkspaceTab::Settings => vec![Breadcrumb::current("Settings")],
            WorkspaceTab::ProjectHub => {
                if self.setup_active {
                    let label = if self.editing_project_id.is_some() {
                        "Edit Project"
                    } else {
                        "New Project"
                    };
                    vec![
                        Breadcrumb::link("Projects", BreadcrumbTarget::ProjectHub),
                        Breadcrumb::current(label),
                    ]
                } else if let Some(project) = self
                    .selected_project_id
                    .and_then(|id| self.projects.iter().find(|p| p.id == id))
                {
                    let section_label = match self.project_section {
                        ProjectSection::Settings => "Project Settings",
                        other => other.label(),
                    };
                    vec![
                        Breadcrumb::link("Projects", BreadcrumbTarget::ProjectHub),
                        Breadcrumb::link(
                            project.name.clone(),
                            BreadcrumbTarget::ProjectOverview(project.id),
                        ),
                        Breadcrumb::current(section_label),
                    ]
                } else {
                    vec![Breadcrumb::current("Projects")]
                }
            }
            _ => vec![Breadcrumb::current("Workspace")],
        }
    }
}

impl Render for ReleaseDesk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        while let Some(toast) = self.pending_toasts.pop_front() {
            let text = toast.text.trim().to_string();
            if !text.is_empty() {
                let notification = notification_for_toast(toast.severity, text);
                cx.spawn_in(window, async move |_, cx| {
                    let _ = cx.update(|window, cx| window.push_notification(notification, cx));
                })
                .detach();
            }
        }
        let breadcrumbs = self.build_breadcrumbs();
        let project_statuses = self.sidebar_project_statuses();
        let store_updates_count = self
            .store_install_states
            .values()
            .filter(|state| {
                matches!(
                    state,
                    release_desk_core::app_catalog::AppActionState::UpdateAvailable { .. }
                )
            })
            .count();

        let on_project_overview = self.tab == WorkspaceTab::ProjectHub
            && !self.setup_active
            && self.selected_project_id.is_some()
            && self.project_section == ProjectSection::Overview;
        let overview_model = if on_project_overview {
            self.selected_project_id
                .and_then(|id| self.projects.iter().find(|p| p.id == id))
                .map(|project| {
                    let runtime = self.jobs.project(project.id);
                    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
                    views::project_workspace::overview::build_overview_model(
                        views::project_workspace::overview::OverviewInput {
                            project,
                            runtime,
                            release_state: &self.release_state,
                            disk_state:
                                views::project_workspace::overview::detect_project_disk_state(
                                    &project.directory,
                                ),
                            installer_extension: &self.settings.installer_extension,
                            check_busy: runtime.is_some_and(|rt| rt.is_inspect_or_check_busy()),
                            home: home.as_deref(),
                            now_unix: views::project_workspace::overview::current_unix_secs(),
                        },
                    )
                })
        } else {
            None
        };

        let content = match self.tab {
            WorkspaceTab::AppStore => views::render_store(
                &self.store_items,
                self.selected_app_id.as_deref(),
                self.selected_store_release.as_deref(),
                &self.store_search,
                &self.store_category,
                self.store_filter,
                self.store_sort,
                &self.store_install_states,
                self.store_busy,
                &self.store_activities,
                cx,
                |id, this: &mut Self, cx| {
                    this.navigate_to(NavLocation::AppDetail(id), cx);
                },
                |id, this: &mut Self, cx| this.store_action(id, cx),
                |tag, this: &mut Self, cx| {
                    this.selected_store_release = Some(tag);
                    cx.notify();
                },
                |this: &mut Self, cx| {
                    this.navigate_to(NavLocation::AppStore, cx);
                },
                |category, this: &mut Self, cx| {
                    this.store_category = category;
                    cx.notify();
                },
                |filter, this: &mut Self, cx| {
                    this.store_filter = filter;
                    cx.notify();
                },
                |sort, this: &mut Self, cx| {
                    this.store_sort = sort;
                    cx.notify();
                },
                |this: &mut Self, cx| this.refresh_store(cx),
                |index, this: &mut Self, cx| {
                    this.selected_store_image = Some(index);
                    cx.notify();
                },
            )
            .into_any_element(),
            WorkspaceTab::Settings => views::render_settings(
                &self.settings,
                cx,
                |this: &mut Self, appearance, window, cx| {
                    this.set_appearance(appearance, window, cx);
                },
                |this: &mut Self, accent, window, cx| {
                    this.set_accent(accent, window, cx);
                },
                |this: &mut Self, start_view, cx| {
                    this.settings.start_view = start_view;
                    let _ = settings::save(&this.settings);
                    this.set_toast(crate::controllers::job_registry::StatusToast::success(
                        format!("Startup view changed to {start_view:?}"),
                    ));
                    cx.notify();
                },
                |this: &mut Self, layout, cx| {
                    this.settings.hub_view_mode = layout;
                    let _ = settings::save(&this.settings);
                    this.set_toast(crate::controllers::job_registry::StatusToast::success(
                        format!("Default layout changed to {layout:?}"),
                    ));
                    cx.notify();
                },
                |this: &mut Self, cx| {
                    let _ = settings::save(&this.settings);
                    this.set_toast(crate::controllers::job_registry::StatusToast::success(
                        "Settings saved successfully.",
                    ));
                    cx.notify();
                },
            )
            .into_any_element(),
            _ if self.setup_active => {
                let endpoint = self.custom_host_input.read(cx).value().trim().to_string();
                let saved_accounts = find_saved_accounts_for_provider(
                    &self.projects,
                    self.setup_provider,
                    (!endpoint.is_empty()).then_some(endpoint.as_str()),
                );
                let has_existing_credential = self
                    .editing_project_id
                    .and_then(|id| self.projects.iter().find(|p| p.id == id))
                    .is_some_and(|p| p.credential_ref.is_some());

                views::render_project_setup(
                    views::ProjectSetupProps {
                        editing: self.editing_project_id.is_some(),
                        step: self.setup_step,
                        provider: self.setup_provider,
                        browser_auth_available:
                            crate::controllers::auth_controller::browser_auth_available(
                                self.setup_provider,
                            ),
                        supported_providers: ProviderChoice::ALL
                            .into_iter()
                            .filter(|provider| {
                                release_desk_store::provider_sources::supports(provider.as_str())
                            })
                            .collect(),
                        disk_layout: self.setup_layout,
                        name: &self.name_input,
                        directory: &self.directory_input,
                        custom_host: &self.custom_host_input,
                        token: &self.token_input,
                        system_credential: self.detected_system_credential.clone(),
                        saved_accounts,
                        selected_saved_account: self.selected_saved_account.clone(),
                        auth_mode: self.auth_mode_choice,
                        auth_status_message: self.auth_status_message.clone(),
                        has_existing_credential,
                        device_user_code: self.device_flow_user_code.clone(),
                    },
                    cx,
                    views::ProjectSetupActions {
                        on_provider: |this: &mut Self, provider, window, cx| {
                            this.change_setup_provider(provider, window, cx);
                        },
                        on_layout: |this: &mut Self, layout, cx: &mut Context<Self>| {
                            this.setup_layout = layout;
                            cx.notify();
                        },
                        on_next: |this: &mut Self, cx| this.setup_next(cx),
                        on_back: |this: &mut Self, cx| this.setup_back(cx),
                        on_browse: |this: &mut Self, window, cx| {
                            this.browse_directory(window, cx);
                        },
                        on_connect_system_credential: |this: &mut Self, window, cx| {
                            this.connect_system_credential(window, cx);
                        },
                        on_find_system_credential: |this: &mut Self, cx| {
                            this.find_setup_credential(cx);
                        },
                        on_disconnect_credential: |this: &mut Self, window, cx| {
                            this.disconnect_credential(window, cx);
                        },
                        on_select_account: |this: &mut Self, handle, window, cx| {
                            this.select_saved_account(handle, window, cx);
                        },
                        on_select_auth_tab: |this: &mut Self, mode, cx| {
                            this.select_auth_tab(mode, cx);
                        },
                        on_auth_browser: |this: &mut Self, window, cx| {
                            this.trigger_browser_auth(window, cx);
                        },
                        on_cancel_browser_auth: |this: &mut Self, cx| {
                            this.cancel_browser_auth(cx);
                        },
                        on_copy_code: |this: &mut Self, code, cx| {
                            this.copy_user_code(code, cx);
                        },
                        on_auth_webview: |this: &mut Self, window, cx| {
                            this.trigger_webview_auth(window, cx);
                        },
                        on_save_token: |this: &mut Self, window, cx| {
                            this.save_token_input(window, cx);
                        },
                        on_open_token_url: |this: &mut Self, window, cx| {
                            this.open_token_creation_url(window, cx);
                        },
                    },
                )
                .into_any_element()
            }
            _ => {
                if let Some(project) = self
                    .selected_project_id
                    .and_then(|id| self.projects.iter().find(|project| project.id == id))
                {
                    let section_content = match self.project_section {
                        ProjectSection::Overview => {
                            let available_width_px = f32::from(window.viewport_size().width)
                                - if self.sidebar_open {
                                    crate::styles::theme::metrics::SIDEBAR_W
                                } else {
                                    0.
                                };
                            overview_model.as_ref().map(|model| {
                                views::project_workspace::overview::render_overview(
                                    model,
                                    available_width_px,
                                    views::project_workspace::overview::OverviewActions {
                                        on_section: |this: &mut Self, section, _window, cx| {
                                            this.delete_confirm = false;
                                            this.delete_confirm_error = None;
                                            if section != ProjectSection::Releases {
                                                this.release_type_menu_open = false;
                                            }
                                            if let Some(project_id) = this.selected_project_id {
                                                this.navigate_to(
                                                    NavLocation::Project(project_id, section),
                                                    cx,
                                                );
                                            }
                                        },
                                        on_open_repo: |this: &mut Self, key, _window, cx| {
                                            this.delete_confirm = false;
                                            this.delete_confirm_error = None;
                                            this.release_type_menu_open = false;
                                            if let Some(project_id) = this.selected_project_id {
                                                this.navigate_to(
                                                    NavLocation::Project(
                                                        project_id,
                                                        ProjectSection::Repositories,
                                                    ),
                                                    cx,
                                                );
                                            }
                                            this.select_repository(key, cx);
                                        },
                                        on_inspect_lock: |this: &mut Self, key, window, cx| {
                                            this.begin_repository_action(
                                                key,
                                                views::project_repository_status::RepositoryAction::RemoveStaleLocks,
                                                window,
                                                cx,
                                            );
                                        },
                                        on_import: |this: &mut Self, window, cx| {
                                            this.import_local_repositories(window, cx);
                                        },
                                    },
                                    cx,
                                )
                                .into_any_element()
                            })
                        }
                        ProjectSection::Sources => Some(
                            views::render_project_sources(
                                &project.sources,
                                &project.directory,
                                project.disk_layout,
                                &self.source_input,
                                &self.source_search,
                                self.source_dialog,
                                self.source_busy,
                                &self.source_destinations,
                                self.source_destination_pending,
                                cx,
                                |this: &mut Self, window, cx| this.add_source(window, cx),
                                |index, this: &mut Self, cx| this.remove_source(index, cx),
                                |index, this: &mut Self, window, cx| {
                                    this.refresh_source(index, window, cx)
                                },
                                |source, repo, this: &mut Self, cx| {
                                    this.toggle_source_repo(source, repo, cx)
                                },
                                |source, this: &mut Self, window, cx| {
                                    this.execute_clone_plan(source, window, cx)
                                },
                                |dialog, this: &mut Self, cx| {
                                    this.set_source_dialog(dialog, cx);
                                },
                                |url, this: &mut Self, cx| this.open_source_url(&url, cx),
                            )
                            .into_any_element(),
                        ),
                        ProjectSection::Repositories => {
                            let empty_runtime =
                                crate::controllers::job_registry::ProjectRuntimeState::default();
                            let runtime = self.jobs.project(project.id).unwrap_or(&empty_runtime);
                            Some(
                                views::render_project_repository_status(
                                    project,
                                    runtime.repos(),
                                    &runtime.clone_states,
                                    runtime.selected_repository.as_ref(),
                                    &self.repo_search,
                                    runtime.is_inspect_or_check_busy(),
                                    runtime.is_clone_busy(),
                                    runtime.check_completed,
                                    runtime.check_total,
                                    runtime.activity,
                                    &runtime.pending,
                                    &self.visible_repo_keys,
                                    &self.repo_list_scroll,
                                    &self.repo_detail_scroll,
                                    runtime.last_checked_at,
                                    self.settings.is_auto_fetch_enabled(project.id),
                                    self.commits_collapsed,
                                    &runtime.languages_expanded,
                                    &runtime.language_breakdowns,
                                    &self.selected_editor_id,
                                    &self.available_editors,
                                    self.editor_menu_open,
                                    cx,
                                    |this: &mut Self, _window, cx| {
                                        this.check_repository_updates(false, cx)
                                    },
                                    |pid, this: &mut Self, cx| {
                                        this.toggle_auto_fetch(pid, cx);
                                    },
                                    |key, this: &mut Self, _window, cx| {
                                        this.check_one_repository(key, cx)
                                    },
                                    |key, this: &mut Self, window, cx| {
                                        this.pull_repository_updates(key, window, cx)
                                    },
                                    |this: &mut Self, window, cx| this.pull_all_updates(window, cx),
                                    |key, this: &mut Self, window, cx| {
                                        this.clone_single_repository(key, window, cx)
                                    },
                                    |key, this: &mut Self, window, cx| {
                                        this.retry_repository_clone(key, window, cx)
                                    },
                                    |key, this: &mut Self, window, cx| {
                                        this.remove_incomplete_repository(key, window, cx)
                                    },
                                    |this: &mut Self, window, cx| {
                                        this.clone_all_missing_repositories(window, cx)
                                    },
                                    |key, this: &mut Self, cx| {
                                        this.select_repository(key, cx);
                                    },
                                    |url, this: &mut Self, cx| this.open_source_url(&url, cx),
                                    |this: &mut Self, _window, cx| {
                                        if let Some(project_id) = this.selected_project_id {
                                            this.navigate_to(
                                                NavLocation::Project(
                                                    project_id,
                                                    ProjectSection::Sources,
                                                ),
                                                cx,
                                            );
                                        }
                                    },
                                    |this: &mut Self, cx| {
                                        this.commits_collapsed = !this.commits_collapsed;
                                        cx.notify();
                                    },
                                    |key, this: &mut Self, window, cx| {
                                        this.toggle_repository_languages(key, window, cx)
                                    },
                                    |this: &mut Self, cx| {
                                        this.editor_menu_open = !this.editor_menu_open;
                                        cx.notify();
                                    },
                                    |editor_id, this: &mut Self, cx| {
                                        this.selected_editor_id = editor_id;
                                        this.editor_menu_open = false;
                                        cx.notify();
                                    },
                                    |path, editor_id, this: &mut Self, cx| {
                                        this.editor_menu_open = false;
                                        std::thread::spawn(move || {
                                            views::project_repository_status::open_path_in_editor(
                                                &path, &editor_id,
                                            )
                                        });
                                        cx.notify();
                                    },
                                    |key, action, this: &mut Self, window, cx| {
                                        this.begin_repository_action(key, action, window, cx)
                                    },
                                )
                                .into_any_element(),
                            )
                        }
                        ProjectSection::Releases => Some(
                            views::project_releases::render_live_releases(
                                &self.release_state,
                                views::project_releases::ReleaseShelfControls {
                                    busy: self.release_busy || self.release_type_busy,
                                    downloading: &self.release_downloading,
                                    expanded_rows: &self.release_expanded,
                                    project_id: self.selected_project_id.unwrap_or_default(),
                                    queue: &self.release_queue,
                                    queue_open: self.release_queue_open,
                                    extension: &self.settings.installer_extension,
                                    type_menu_open: self.release_type_menu_open,
                                    scroll_handle: &self.release_scroll_handle,
                                    queue_scroll_handle: &self.release_queue_scroll,
                                    scroll_generation: &self.release_scroll_generation,
                                },
                                window,
                                cx,
                                |this: &mut Self, _window, cx| this.refresh_releases(cx),
                                |this: &mut Self, cx| {
                                    this.release_type_menu_open = !this.release_type_menu_open;
                                    cx.notify();
                                },
                                |extension, this: &mut Self, cx| {
                                    this.select_release_type(extension, cx)
                                },
                                |provider,
                                 owner,
                                 repo,
                                 tag,
                                 name,
                                 url,
                                 size,
                                 this: &mut Self,
                                 window,
                                 cx| {
                                    this.download_release(
                                        provider, owner, repo, tag, name, url, size, window, cx,
                                    )
                                },
                                |requests, this: &mut Self, window, cx| {
                                    for (provider, owner, repo, tag, name, url, size) in requests {
                                        this.download_release(
                                            provider, owner, repo, tag, name, url, size, window, cx,
                                        );
                                    }
                                },
                                |row_key, this: &mut Self, cx| {
                                    if !this.release_expanded.remove(&row_key) {
                                        this.release_expanded.insert(row_key);
                                    }
                                    cx.notify();
                                },
                                |this: &mut Self, cx| this.toggle_release_queue(cx),
                                |key, this: &mut Self, cx| this.cancel_release_download(key, cx),
                                |this: &mut Self, cx| this.clear_completed_release_downloads(cx),
                            )
                            .into_any_element(),
                        ),
                        _ => None,
                    };
                    let stale_refresh_enabled = self
                        .settings
                        .is_auto_refresh_stale_index_enabled(project.id);
                    let project_id_for_stale = project.id;
                    views::render_project_workspace(
                        project,
                        self.project_section,
                        self.delete_confirm,
                        stale_refresh_enabled,
                        self.project_cache_status.as_ref(),
                        section_content,
                        cx,
                        |section, this: &mut Self, _window, cx| {
                            this.delete_confirm = false;
                            this.delete_confirm_error = None;
                            if section != ProjectSection::Releases {
                                this.release_type_menu_open = false;
                            }
                            if let Some(project_id) = this.selected_project_id {
                                this.navigate_to(NavLocation::Project(project_id, section), cx);
                            }
                        },
                        |this: &mut Self, cx| {
                            this.project_properties_id = this.selected_project_id;
                            this.project_properties_tab =
                                views::project_properties_dialog::ProjectPropertiesTab::General;
                            cx.notify();
                        },
                        |this: &mut Self, window, cx| {
                            this.begin_setup(this.selected_project_id, window, cx)
                        },
                        |this: &mut Self, window, cx| {
                            this.open_delete_confirm(None, window, cx);
                        },
                        |this: &mut Self, window, cx| this.import_local_repositories(window, cx),
                        |this: &mut Self, cx| this.clear_selected_project_cache(cx),
                        |this: &mut Self, cx| this.recreate_selected_project_icons(cx),
                        move |this: &mut Self, cx| {
                            this.toggle_auto_refresh_stale_index(project_id_for_stale, cx)
                        },
                    )
                    .into_any_element()
                } else {
                    let hub_healths = self.hub_project_healths();
                    views::render_hub(
                        &self.projects,
                        &hub_healths,
                        self.settings.hub_display_mode,
                        cx,
                        |this: &mut Self, window, cx| this.begin_setup(None, window, cx),
                        |id, this: &mut Self, cx| {
                            this.navigate_to(
                                NavLocation::Project(id, ProjectSection::Overview),
                                cx,
                            );
                        },
                        |layout, this: &mut Self, cx| {
                            if this.settings.hub_display_mode != layout {
                                this.settings.hub_display_mode = layout;
                                let _ = settings::save(&this.settings);
                                cx.notify();
                            }
                        },
                    )
                    .into_any_element()
                }
            }
        };

        let active_jobs_count = self
            .git_update_queue
            .iter()
            .filter(|job| !job.status.is_terminal())
            .count()
            + self
                .release_queue
                .iter()
                .filter(|job| job.is_active())
                .count();

        let settings_open = self
            .settings_window_handle
            .is_some_and(|handle| cx.windows().contains(&handle));

        let mut body_row = div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .overflow_hidden()
            .relative();
        body_row = body_row.child(crate::styles::animate_sidebar_panel(
            self.sidebar_anim_gen,
            self.sidebar_open,
            crate::styles::theme::metrics::SIDEBAR_W,
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .h_full()
                .overflow_hidden()
                .child(render_sidebar(
                    crate::components::sidebar::SidebarProps {
                        current_tab: self.tab,
                        projects: &self.projects,
                        project_statuses: &project_statuses,
                        selected_project_id: self.selected_project_id,
                        expanded_project_id: self.expanded_project_id,
                        active_section: self.project_section,
                        properties_project_id: self.project_properties_id,
                        store_updates_count,
                        active_jobs_count,
                        activity_open: self.activity_panel_open,
                        settings_open,
                    },
                    crate::components::sidebar::SidebarActions {
                        on_select_tab: |this: &mut Self, tab, cx| match tab {
                            WorkspaceTab::AppStore => this.navigate_to(NavLocation::AppStore, cx),
                            WorkspaceTab::Settings => {
                                let entity = cx.entity().clone();
                                cx.defer(move |cx| open_settings_window(entity, cx));
                            }
                            _ => this.navigate_to(NavLocation::ProjectHub, cx),
                        },
                        on_toggle_project: |this: &mut Self, pid, cx| {
                            if this.expanded_project_id == Some(pid) {
                                this.expanded_project_id = None;
                                cx.notify();
                            } else if this.selected_project_id == Some(pid) {
                                this.expanded_project_id = Some(pid);
                                cx.notify();
                            } else {
                                this.navigate_to(
                                    NavLocation::Project(pid, ProjectSection::Overview),
                                    cx,
                                );
                            }
                        },
                        on_select_project_section: |this: &mut Self, pid, section, cx| {
                            this.navigate_to(NavLocation::Project(pid, section), cx);
                        },
                        on_open_project_properties: |this: &mut Self, pid, cx| {
                            this.project_properties_id = Some(pid);
                            this.project_properties_tab =
                                views::project_properties_dialog::ProjectPropertiesTab::General;
                            cx.notify();
                        },
                        on_new_project: |this: &mut Self, window, cx| {
                            this.begin_setup(None, window, cx);
                        },
                        on_open_activity: |this: &mut Self, cx| {
                            this.activity_panel_open = !this.activity_panel_open;
                            cx.notify();
                        },
                    },
                    cx,
                )),
        ));
        let on_hub_root = self.tab == WorkspaceTab::ProjectHub
            && !self.setup_active
            && self.selected_project_id.is_none();
        let toolbar_actions = if on_hub_root {
            let can_import = !self.projects.is_empty();
            let mut import_btn = Button::new("toolbar-hub-import").label("Import…").outline();
            if can_import {
                import_btn = import_btn.on_click(cx.listener(|this: &mut Self, _, window, cx| {
                    if this.projects.len() == 1 {
                        let first_id = this.projects[0].id;
                        this.navigate_to(
                            NavLocation::Project(first_id, ProjectSection::Overview),
                            cx,
                        );
                        this.import_local_repositories(window, cx);
                    } else if this.projects.len() > 1 {
                        this.import_picker_open = true;
                        cx.notify();
                    }
                }));
            } else {
                import_btn = import_btn
                    .disabled(true)
                    .tooltip("Create a project first to import local repositories");
            }
            let new_btn = Button::new("toolbar-hub-new-project")
                .icon(crate::components::icons::plus_icon())
                .label("New Project…")
                .primary()
                .on_click(cx.listener(|this: &mut Self, _, window, cx| {
                    this.begin_setup(None, window, cx);
                }));
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .flex_shrink_0()
                    .child(import_btn)
                    .child(new_btn)
                    .into_any_element(),
            )
        } else {
            overview_model.as_ref().map(|model| {
                views::project_workspace::overview::render_overview_toolbar_actions(
                    model,
                    views::project_workspace::overview::OverviewToolbarActions {
                        on_open_properties: |this: &mut Self, cx| {
                            this.project_properties_id = this.selected_project_id;
                            this.project_properties_tab =
                                views::project_properties_dialog::ProjectPropertiesTab::General;
                            cx.notify();
                        },
                        on_edit_project: |this: &mut Self, window, cx| {
                            this.begin_setup(this.selected_project_id, window, cx)
                        },
                        on_pull_all: |this: &mut Self, window, cx| {
                            this.pull_all_updates(window, cx)
                        },
                        on_check_updates: |this: &mut Self, _window, cx| {
                            this.check_repository_updates(false, cx)
                        },
                    },
                    cx,
                )
            })
        };
        let body_row = body_row.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(render_header(
                    crate::components::header::HeaderProps {
                        sidebar_open: self.sidebar_open,
                        can_go_back: self.nav_index > 0,
                        can_go_forward: self.nav_index + 1 < self.nav_history.len(),
                        breadcrumbs: &breadcrumbs,
                        active_jobs_count,
                        activity_open: self.activity_panel_open,
                        toolbar_actions,
                    },
                    crate::components::header::HeaderActions {
                        on_toggle_sidebar: |this: &mut Self, cx| this.toggle_sidebar(cx),
                        on_back: |this: &mut Self, cx| this.go_back(cx),
                        on_forward: |this: &mut Self, cx| this.go_forward(cx),
                        on_navigate: |this: &mut Self, target, cx| {
                            use crate::components::header::BreadcrumbTarget;
                            match target {
                                BreadcrumbTarget::ProjectHub => {
                                    this.navigate_to(NavLocation::ProjectHub, cx)
                                }
                                BreadcrumbTarget::AppStore => {
                                    this.navigate_to(NavLocation::AppStore, cx)
                                }
                                BreadcrumbTarget::ProjectOverview(id) => this.navigate_to(
                                    NavLocation::Project(id, ProjectSection::Overview),
                                    cx,
                                ),
                            }
                        },
                        on_open_activity: |this: &mut Self, cx| {
                            this.activity_panel_open = !this.activity_panel_open;
                            cx.notify();
                        },
                        on_cmdk: |this: &mut Self, window, cx| {
                            this.cmdk_open = true;
                            this.cmdk_selected_index = 0;
                            this.cmdk_search.update(cx, |s, cx| {
                                s.set_value("", window, cx);
                                s.focus(window, cx);
                            });
                            cx.notify();
                        },
                    },
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .size_full()
                        .overflow_hidden()
                        .child(crate::styles::animate_page_enter(
                            format!("page-enter-{}", self.nav_revision),
                            self.nav_direction,
                            div()
                                .relative()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .min_h_0()
                                .size_full()
                                .child(content),
                        )),
                ),
        );

        let mut root = div()
            .flex()
            .flex_col()
            .size_full()
            .relative()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .track_focus(&self.focus_handle)
            .key_context("ReleaseDesk")
            .on_action(cx.listener(|_, _: &crate::menu::CloseWindow, window, _| {
                window.remove_window();
            }))
            .on_action(cx.listener(|_, _: &crate::menu::OpenSettings, _, cx| {
                let entity = cx.entity().clone();
                cx.defer(move |cx| open_settings_window(entity, cx));
            }))
            .on_action(
                cx.listener(|this, _: &crate::menu::OpenCommandPalette, window, cx| {
                    this.cmdk_open = !this.cmdk_open;
                    if this.cmdk_open {
                        this.cmdk_selected_index = 0;
                        this.cmdk_search.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                            s.focus(window, cx);
                        });
                    }
                    cx.notify();
                }),
            )
            .on_action(cx.listener(|this, _: &crate::menu::NavProjectHub, _, cx| {
                this.navigate_to(NavLocation::ProjectHub, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::menu::NavAppStore, _, cx| {
                this.navigate_to(NavLocation::AppStore, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::menu::NavSettings, _, cx| {
                this.navigate_to(NavLocation::Settings, cx);
            }))
            .on_action(
                cx.listener(|this, _: &crate::menu::NewProject, window, cx| {
                    this.begin_setup(None, window, cx);
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::menu::CheckForUpdates, _, cx| {
                    this.check_repository_updates(false, cx);
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::menu::ImportRepositories, window, cx| {
                    this.import_local_repositories(window, cx);
                }),
            )
            .on_action(cx.listener(|this, _: &crate::menu::RefreshIcons, _, cx| {
                this.recreate_selected_project_icons(cx);
            }))
            .on_action(
                cx.listener(|this, _: &crate::menu::ToggleUpdateQueue, _, cx| {
                    this.activity_panel_open = !this.activity_panel_open;
                    cx.notify();
                }),
            )
            .on_action(cx.listener(|this, _: &crate::menu::ToggleSidebar, _, cx| {
                this.toggle_sidebar(cx);
            }))
            .on_action(
                cx.listener(|this, _: &crate::menu::ToggleAppearance, window, cx| {
                    let next = if crate::styles::theme::is_dark_theme(cx.theme()) {
                        Appearance::Light
                    } else {
                        Appearance::Dark
                    };
                    this.set_appearance(next, window, cx);
                }),
            )
            .on_action(cx.listener(|this, _: &crate::menu::GoBack, _, cx| {
                this.go_back(cx);
            }))
            .on_action(cx.listener(|this, _: &crate::menu::GoForward, _, cx| {
                this.go_forward(cx);
            }))
            .on_action(
                cx.listener(|this, _: &crate::menu::DismissDialog, window, cx| {
                    if !this.cmdk_open && this.delete_confirm {
                        this.cancel_delete_confirm(window, cx);
                    } else {
                        this.dismiss_active_dialog(cx);
                    }
                }),
            );

        #[cfg(not(target_os = "macos"))]
        {
            root = root.child(div().w_full().flex_shrink_0().child(self.menu_bar.clone()));
        }

        root = root.child(body_row);

        if self.import_picker_open && self.projects.len() > 1 {
            let hub_healths = self.hub_project_healths();
            root = root.child(views::hub::render_import_project_picker(
                &self.projects,
                &hub_healths,
                cx,
                |project_id, this: &mut Self, window, cx| {
                    this.import_picker_open = false;
                    this.navigate_to(
                        NavLocation::Project(project_id, ProjectSection::Overview),
                        cx,
                    );
                    this.import_local_repositories(window, cx);
                },
                |this: &mut Self, cx| {
                    this.import_picker_open = false;
                    cx.notify();
                },
            ));
        }

        if let Some(ref dialog) = self.import_dialog {
            root = root.child(views::render_import_dialog(
                dialog,
                cx,
                |idx, this: &mut Self, _window, cx| this.toggle_import_repo(idx, cx),
                |select, this: &mut Self, _window, cx| this.select_all_import_repos(select, cx),
                |handle, this: &mut Self, window, cx| {
                    this.confirm_import_dialog(handle, window, cx)
                },
                |this: &mut Self, _window, cx| this.cancel_import_dialog(cx),
            ));
        }

        if let Some((ref repo_key, action)) = self.repository_action_dialog
            && let Some(project) = self
                .selected_project_id
                .and_then(|id| self.projects.iter().find(|project| project.id == id))
            && let Some((_, _, source, repo)) = project.find_repo_by_key(repo_key)
        {
            let target_path = crate::repository_git::resolve_target_path(
                &project.directory,
                project.disk_layout,
                crate::repository_git::repository_owner(source, repo),
                &repo.name,
            );
            let contents_preview = (action
                == views::project_repository_status::RepositoryAction::DeleteFromDisk
                && release_desk_git::classify_destination(&project.directory, &target_path)
                    == release_desk_git::DestinationKind::NonGitDir)
                .then(|| release_desk_git::list_directory_preview(&target_path, 8).0);
            root = root.child(views::repository_action_dialog::render(
                &repo.name,
                action,
                contents_preview.as_deref(),
                &self.repository_action_confirmation,
                cx,
                |this: &mut Self, cx| this.cancel_repository_action(cx),
                |this: &mut Self, window, cx| this.confirm_repository_action(window, cx),
            ));
        }

        if let Some((item, index)) = self
            .selected_app_id
            .as_deref()
            .and_then(|id| self.store_items.iter().find(|item| item.key == id))
            .zip(self.selected_store_image)
            && let Some(path) = item.images.get(index)
        {
            root = root.child(views::store::render_store_preview(
                path,
                &item.display_name(),
                index,
                item.images.len(),
                cx,
                |next, this: &mut Self, cx| {
                    this.selected_store_image = next;
                    cx.notify();
                },
            ));
        }

        if self.selected_project_id.is_some()
            && self.project_section == ProjectSection::Repositories
            && self.git_update_project_id == self.selected_project_id
        {
            root = root.child(views::git_update_queue::render(
                views::git_update_queue::GitUpdateQueueProps {
                    queue: &self.git_update_queue,
                    open: self.git_update_queue_open,
                    scroll_handle: &self.git_update_queue_scroll,
                },
                window,
                cx,
                |this: &mut Self, cx| this.toggle_git_update_queue(cx),
                |key, this: &mut Self, cx| this.cancel_git_update(key, cx),
                |this: &mut Self, cx| this.cancel_all_git_updates(cx),
                |this: &mut Self, cx| this.clear_completed_git_updates(cx),
            ));
        }

        if let Some(project) = self
            .project_properties_id
            .and_then(|id| self.projects.iter().find(|p| p.id == id))
        {
            let stale_refresh_enabled = self
                .settings
                .is_auto_refresh_stale_index_enabled(project.id);
            root = root.child(
                views::project_properties_dialog::render_project_properties_dialog(
                    views::project_properties_dialog::ProjectPropertiesProps {
                        project,
                        tab: self.project_properties_tab,
                        auto_refresh_stale_index: stale_refresh_enabled,
                        cache_status: self.project_cache_status.as_ref(),
                    },
                    views::project_properties_dialog::ProjectPropertiesActions {
                        on_tab: |this: &mut Self, tab, cx| {
                            this.project_properties_tab = tab;
                            cx.notify();
                        },
                        on_close: |this: &mut Self, cx| {
                            this.project_properties_id = None;
                            cx.notify();
                        },
                        on_edit: |this: &mut Self, pid, window, cx| {
                            this.project_properties_id = None;
                            this.begin_setup(Some(pid), window, cx);
                        },
                        on_import: |this: &mut Self, pid, window, cx| {
                            this.project_properties_id = None;
                            if this.selected_project_id != Some(pid) {
                                this.navigate_to(
                                    NavLocation::Project(pid, ProjectSection::Overview),
                                    cx,
                                );
                            }
                            this.import_local_repositories(window, cx);
                        },
                        on_clear_cache: |this: &mut Self, pid, cx| {
                            this.clear_project_cache(pid, cx);
                        },
                        on_recreate_icons: |this: &mut Self, pid, cx| {
                            this.recreate_project_icons(pid, cx);
                        },
                        on_toggle_stale_refresh: |this: &mut Self, pid, cx| {
                            this.toggle_auto_refresh_stale_index(pid, cx);
                        },
                        on_request_delete: |this: &mut Self, pid, window, cx| {
                            this.open_delete_confirm(Some(pid), window, cx);
                        },
                    },
                    cx,
                ),
            );
        }

        if self.delete_confirm
            && let Some(project) = self
                .project_properties_id
                .or(self.selected_project_id)
                .and_then(|id| self.projects.iter().find(|p| p.id == id))
        {
            let name = project.name.clone();
            let directory = project.directory.display().to_string();
            root = root.child(views::project_delete_dialog::render_project_delete_dialog(
                views::project_delete_dialog::ProjectDeleteDialogProps {
                    project_name: &name,
                    directory: &directory,
                    input: &self.delete_confirm_input,
                    save_error: self.delete_confirm_error.as_deref(),
                },
                cx,
                |this: &mut Self, window, cx| this.cancel_delete_confirm(window, cx),
                |this: &mut Self, window, cx| this.delete_selected_project(window, cx),
            ));
        }

        if self.activity_panel_open {
            root = root.child(views::activity_panel::render_activity_panel(
                views::activity_panel::ActivityPanelProps {
                    tab: self.activity_tab,
                    git_jobs: &self.git_update_queue,
                    download_jobs: &self.release_queue,
                },
                cx,
                |tab, this: &mut Self, cx| {
                    this.activity_tab = tab;
                    cx.notify();
                },
                |this: &mut Self, cx| {
                    this.activity_panel_open = false;
                    cx.notify();
                },
                |key, this: &mut Self, cx| this.cancel_git_update(key, cx),
                |key, this: &mut Self, cx| this.cancel_release_download(key, cx),
                |this: &mut Self, cx| {
                    this.git_update_queue.retain(|j| !j.status.is_terminal());
                    this.release_queue.retain(|j| j.is_active());
                    cx.notify();
                },
            ));
        }

        if self.cmdk_open {
            root = root.child(views::command_palette::render_command_palette(
                &self.cmdk_search,
                self.cmdk_selected_index,
                cx,
                |delta, this: &mut Self, cx| {
                    let count = views::command_palette::filtered_commands(
                        &this.cmdk_search.read(cx).value(),
                    )
                    .len();
                    this.cmdk_selected_index = views::command_palette::step_selection(
                        this.cmdk_selected_index,
                        count,
                        delta,
                    );
                    cx.notify();
                },
                |cmd, this: &mut Self, window, cx| {
                    use views::command_palette::PaletteCommand;
                    this.cmdk_open = false;
                    match cmd {
                        PaletteCommand::OpenHub => this.navigate_to(NavLocation::ProjectHub, cx),
                        PaletteCommand::OpenStore => this.navigate_to(NavLocation::AppStore, cx),
                        PaletteCommand::NewProject => this.begin_setup(None, window, cx),
                        PaletteCommand::ProjectProperties => {
                            if let Some(pid) = this
                                .selected_project_id
                                .or_else(|| this.projects.first().map(|p| p.id))
                            {
                                this.project_properties_id = Some(pid);
                                this.project_properties_tab =
                                    views::project_properties_dialog::ProjectPropertiesTab::General;
                            } else {
                                this.set_toast(
                                    crate::controllers::job_registry::StatusToast::info(
                                        "Create a project first to view its properties.",
                                    ),
                                );
                            }
                        }
                        PaletteCommand::OpenSettings => {
                            let entity = cx.entity().clone();
                            cx.defer(move |cx| open_settings_window(entity, cx));
                        }
                        PaletteCommand::ToggleActivity => {
                            this.activity_panel_open = !this.activity_panel_open;
                        }
                        PaletteCommand::CheckUpdates => this.check_repository_updates(false, cx),
                        PaletteCommand::ImportRepos => this.import_local_repositories(window, cx),
                        PaletteCommand::ToggleTheme => {
                            let next = if crate::styles::theme::is_dark_theme(cx.theme()) {
                                Appearance::Light
                            } else {
                                Appearance::Dark
                            };
                            this.set_appearance(next, window, cx);
                        }
                    }
                    cx.notify();
                },
                |this: &mut Self, cx| {
                    this.cmdk_open = false;
                    cx.notify();
                },
            ));
        }

        root
    }
}

pub(crate) fn notification_for_toast(
    severity: crate::controllers::job_registry::ToastSeverity,
    text: String,
) -> Notification {
    use crate::controllers::job_registry::ToastSeverity;
    match severity {
        ToastSeverity::Error => Notification::error(text),
        ToastSeverity::Warning => Notification::warning(text),
        ToastSeverity::Success => Notification::success(text),
        ToastSeverity::Info => Notification::info(text),
    }
}

#[cfg(test)]
mod project_loading_tests {
    use super::{ProjectLoadAction, project_load_action};
    use crate::workspace::ProjectSection;

    #[test]
    fn only_opened_sections_start_their_missing_work() {
        assert_eq!(
            project_load_action(ProjectSection::Overview, false, true, false, true),
            ProjectLoadAction::None
        );
        // Repositories paints cached rows immediately and never auto-runs inspect/fetch on tab visit.
        assert_eq!(
            project_load_action(ProjectSection::Repositories, false, true, false, true),
            ProjectLoadAction::None
        );
        assert_eq!(
            project_load_action(ProjectSection::Repositories, true, true, false, true),
            ProjectLoadAction::None
        );
        assert_eq!(
            project_load_action(ProjectSection::Repositories, false, false, false, true),
            ProjectLoadAction::None
        );
        assert_eq!(
            project_load_action(ProjectSection::Releases, false, true, false, true),
            ProjectLoadAction::Releases
        );
        assert_eq!(
            project_load_action(ProjectSection::Releases, false, true, true, true),
            ProjectLoadAction::None
        );
        assert_eq!(
            project_load_action(ProjectSection::Releases, false, true, false, false),
            ProjectLoadAction::None
        );
    }

    #[test]
    fn toast_queue_preserves_order_and_ignores_quiet_messages() {
        use super::notification_for_toast;
        use crate::controllers::git_queue_controller::classify_queue_toast;
        use crate::controllers::job_registry::{StatusToast, ToastSeverity};

        assert_eq!(
            classify_queue_toast(0, 0, 1, 0).severity,
            ToastSeverity::Error
        );
        assert_eq!(
            classify_queue_toast(2, 0, 1, 0).severity,
            ToastSeverity::Warning
        );
        assert_eq!(
            classify_queue_toast(0, 1, 0, 0).severity,
            ToastSeverity::Warning
        );
        assert_eq!(
            classify_queue_toast(0, 0, 0, 1).severity,
            ToastSeverity::Warning
        );
        assert_eq!(
            classify_queue_toast(2, 0, 0, 0).severity,
            ToastSeverity::Success
        );

        let mut queue = std::collections::VecDeque::new();
        queue.push_back(StatusToast::error("error-handler repo check"));
        queue.push_back(StatusToast::warning("offline-sync warning"));
        queue.push_back(StatusToast::success("done"));
        queue.push_back(StatusToast::info("note"));
        assert_eq!(queue.len(), 4);
        assert_eq!(queue.pop_front().unwrap().severity, ToastSeverity::Error);
        assert_eq!(queue.pop_front().unwrap().severity, ToastSeverity::Warning);
        assert_eq!(queue.pop_front().unwrap().severity, ToastSeverity::Success);
        assert_eq!(queue.pop_front().unwrap().severity, ToastSeverity::Info);

        let _ = notification_for_toast(ToastSeverity::Error, "err".into());
        let _ = notification_for_toast(ToastSeverity::Warning, "warn".into());
        let _ = notification_for_toast(ToastSeverity::Success, "ok".into());
        let _ = notification_for_toast(ToastSeverity::Info, "info".into());
    }

    #[gpui_kit::test]
    async fn render_drains_toast_fifo_without_falling_back_to_quiet_messages(
        cx: &mut gpui_kit::TestAppContext,
    ) {
        use super::{ReleaseDesk, SchedulerConfig};
        use crate::controllers::job_registry::{StatusToast, ToastSeverity};
        use gpui_kit::AppContext as _;

        cx.update(gpui_kit::init);
        let config = SchedulerConfig {
            auto_start: false,
            ..Default::default()
        };
        let (window, view) = cx.update(|cx| {
            gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| ReleaseDesk::new_with_config(config, window, cx))
            })
            .unwrap()
        });
        let vcx = gpui_kit::VisualTestContext::from_window(window, cx);

        view.update(cx, |this, cx| {
            this.set_quiet_message("Quiet background failure word without toast");
            this.set_toast(StatusToast::error("error-handler repo failed"));
            this.set_toast(StatusToast::warning("Offline — showing cached state."));
            this.set_toast(StatusToast::success("Repository check finished."));
            cx.notify();
        });
        vcx.run_until_parked();

        view.read_with(cx, |this, _| {
            assert!(
                this.pending_toasts.is_empty(),
                "all queued toasts should be drained during render"
            );
            assert_eq!(
                this.last_toast.as_ref().map(|t| t.severity),
                Some(ToastSeverity::Success)
            );
        });

        view.update(cx, |this, cx| {
            this.set_quiet_message("error keyword inside quiet label");
            cx.notify();
        });
        vcx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert!(this.pending_toasts.is_empty());
            assert_eq!(
                this.last_toast.as_ref().map(|t| t.text.as_str()),
                Some("Repository check finished.")
            );
        });
    }
}

#[cfg(test)]
mod shell_tests {
    use super::{ReleaseDesk, SchedulerConfig, open_settings_window};
    use crate::views::settings_window::SettingsWindowView;
    use gpui_kit::{AppContext as _, TestAppContext};

    #[gpui_kit::test]
    async fn opening_settings_reuses_single_modeless_window(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let config = SchedulerConfig {
                auto_start: false,
                ..Default::default()
            };
            let (_window, view) =
                gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                    cx.new(|cx| ReleaseDesk::new_with_config(config, window, cx))
                })
                .unwrap();

            open_settings_window(view.clone(), cx);
            open_settings_window(view.clone(), cx);

            let settings_type = std::any::TypeId::of::<SettingsWindowView>();
            let mut settings_windows = 0usize;
            for handle in cx.windows() {
                let is_settings = handle
                    .update(cx, |_, window, app| {
                        window
                            .root::<gpui_kit::base::Root>()
                            .flatten()
                            .is_some_and(|root| {
                                root.read(app).view().entity_type() == settings_type
                            })
                    })
                    .unwrap_or(false);
                if is_settings {
                    settings_windows += 1;
                }
            }
            assert_eq!(
                settings_windows, 1,
                "Settings must reuse one modeless window instead of spawning duplicates"
            );
        });
    }

    #[gpui_kit::test]
    async fn escape_dismisses_delete_alert_before_project_properties(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let config = SchedulerConfig {
            auto_start: false,
            ..Default::default()
        };
        let (_window, view) = cx.update(|cx| {
            gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| ReleaseDesk::new_with_config(config, window, cx))
            })
            .unwrap()
        });

        view.update(cx, |this, cx| {
            this.project_properties_id = Some(42);
            this.delete_confirm = true;
            this.dismiss_active_dialog(cx);
            assert!(!this.delete_confirm);
            assert_eq!(this.project_properties_id, Some(42));

            this.dismiss_active_dialog(cx);
            assert_eq!(this.project_properties_id, None);
        });
    }

    #[gpui_kit::test]
    async fn delete_confirm_lifecycle_clears_stale_input_and_guards_removal(
        cx: &mut TestAppContext,
    ) {
        use super::{
            DiskLayout, NavLocation, ProjectSection, ProviderChoice, WorkspaceProject, WorkspaceTab,
        };

        cx.update(gpui_kit::init);
        let config = SchedulerConfig {
            auto_start: false,
            ..Default::default()
        };
        let (window, view) = cx.update(|cx| {
            gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| ReleaseDesk::new_with_config(config, window, cx))
            })
            .unwrap()
        });

        window
            .update(cx, |_, window, cx| {
                view.update(cx, |this, cx| {
                    let project = WorkspaceProject {
                        id: 99,
                        name: "Sample Suite".to_string(),
                        directory: std::path::PathBuf::from("/tmp/sample-suite"),
                        provider: ProviderChoice::GitHub,
                        account: "octocat".to_string(),
                        custom_host: None,
                        credential_ref: None,
                        disk_layout: DiskLayout::Grouped,
                        sources: Vec::new(),
                        repository_list_mode: Default::default(),
                    };
                    this.projects.push(project.clone());
                    this.settings.projects.push(project);
                    this.selected_project_id = Some(99);
                    this.expanded_project_id = Some(99);
                    this.editing_project_id = Some(99);
                    this.git_update_project_id = Some(99);
                    this.setup_active = true;
                    this.nav_history = vec![
                        NavLocation::ProjectHub,
                        NavLocation::Project(99, ProjectSection::Overview),
                    ];
                    this.nav_index = 1;

                    // Pre-populate stale text and verify opening clears it.
                    this.delete_confirm_input
                        .update(cx, |input, cx| input.set_value("Sample Suite", window, cx));
                    this.open_delete_confirm(Some(99), window, cx);
                    assert!(this.delete_confirm);
                    assert_eq!(this.delete_confirm_input.read(cx).value(), "");
                    assert!(this.delete_confirm_error.is_none());

                    // Mismatched confirmation leaves the project intact.
                    this.delete_confirm_input
                        .update(cx, |input, cx| input.set_value("Wrong Name", window, cx));
                    this.delete_selected_project(window, cx);
                    assert!(this.projects.iter().any(|p| p.id == 99));
                    assert!(this.delete_confirm);

                    // Cancel clears stale typed name and error.
                    this.delete_confirm_error = Some("Disk full".to_string());
                    this.delete_confirm_input
                        .update(cx, |input, cx| input.set_value("Sample Suite", window, cx));
                    this.cancel_delete_confirm(window, cx);
                    assert!(!this.delete_confirm);
                    assert!(this.delete_confirm_error.is_none());
                    assert_eq!(this.delete_confirm_input.read(cx).value(), "");

                    // Calling delete while dialog is closed must never open or delete.
                    this.delete_confirm_input
                        .update(cx, |input, cx| input.set_value("Sample Suite", window, cx));
                    this.delete_selected_project(window, cx);
                    assert!(!this.delete_confirm);
                    assert!(this.projects.iter().any(|p| p.id == 99));

                    // Cleanup resets dangling selection, editing, queue, and history state.
                    this.cleanup_after_project_removed(99);
                    assert_eq!(this.selected_project_id, None);
                    assert_eq!(this.expanded_project_id, None);
                    assert_eq!(this.project_properties_id, None);
                    assert_eq!(this.editing_project_id, None);
                    assert!(!this.setup_active);
                    assert_eq!(this.git_update_project_id, None);
                    assert_eq!(this.tab, WorkspaceTab::ProjectHub);
                    assert_eq!(this.nav_history[this.nav_index], NavLocation::ProjectHub);
                });
            })
            .unwrap();
    }

    #[gpui_kit::test]
    async fn sidebar_toggle_and_history_buttons_work_with_git_queue_mounted(
        cx: &mut TestAppContext,
    ) {
        use super::{DiskLayout, NavLocation, ProjectSection, ProviderChoice, WorkspaceProject};
        use crate::git_update_queue::{GitUpdateJob, GitUpdateStatus};
        use std::sync::{Arc, atomic::AtomicBool};

        cx.update(gpui_kit::init);
        let config = SchedulerConfig {
            auto_start: false,
            ..Default::default()
        };
        let (window, view) = cx.update(|cx| {
            gpui_kit::open_window(
                gpui_kit::WindowOptions {
                    window_bounds: Some(gpui_kit::WindowBounds::Windowed(gpui_kit::Bounds::new(
                        gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)),
                        gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(760.)),
                    ))),
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| ReleaseDesk::new_with_config(config, window, cx)),
            )
            .unwrap()
        });

        view.update(cx, |this, cx| {
            let project = WorkspaceProject {
                id: 77,
                name: "Test Suite".to_string(),
                directory: std::path::PathBuf::from("/tmp/test-suite"),
                provider: ProviderChoice::GitHub,
                account: "octocat".to_string(),
                custom_host: None,
                credential_ref: None,
                disk_layout: DiskLayout::Grouped,
                sources: Vec::new(),
                repository_list_mode: Default::default(),
            };
            this.projects.push(project.clone());
            this.settings.projects.push(project);
            this.git_update_project_id = Some(77);
            this.git_update_queue.push(GitUpdateJob {
                key: "1".into(),
                repository: "demo".into(),
                status: GitUpdateStatus::Complete("Updated".into()),
                cancel: Arc::new(AtomicBool::new(false)),
            });
            this.navigate_to(NavLocation::Project(77, ProjectSection::Repositories), cx);
            assert!(this.sidebar_open);
            assert!(this.nav_index > 0);
        });
        let mut vcx = gpui_kit::VisualTestContext::from_window(window, cx);
        vcx.run_until_parked();

        // Click sidebar toggle to close, then click again to reopen!
        let bounds_close = vcx
            .debug_bounds("nav-toggle-sidebar-wrap")
            .expect("sidebar toggle bounds (open)");
        vcx.simulate_click(bounds_close.center(), gpui_kit::Modifiers::default());
        vcx.run_until_parked();
        assert!(
            !view.read_with(&vcx, |this, _| this.sidebar_open),
            "first click must close sidebar (bounds={bounds_close:?})"
        );

        std::thread::sleep(std::time::Duration::from_millis(250));
        vcx.background_executor
            .advance_clock(std::time::Duration::from_millis(250));
        vcx.run_until_parked();

        let bounds_open = vcx
            .debug_bounds("nav-toggle-sidebar-wrap")
            .expect("sidebar toggle bounds (closed)");
        vcx.simulate_click(bounds_open.center(), gpui_kit::Modifiers::default());
        vcx.run_until_parked();
        assert!(
            view.read_with(&vcx, |this, _| this.sidebar_open),
            "second click must reopen sidebar (bounds={bounds_open:?})"
        );

        // Wait for the sidebar slide animation to settle before clicking Back/Forward.
        std::thread::sleep(std::time::Duration::from_millis(250));
        vcx.background_executor
            .advance_clock(std::time::Duration::from_millis(250));
        vcx.update(|window, cx| {
            window.refresh();
            let _ = window.draw(cx);
        });
        vcx.run_until_parked();

        // Click Back and Forward with git update queue snackbar mounted!
        let back_bounds = vcx.debug_bounds("nav-back-wrap").expect("back bounds");
        vcx.simulate_click(back_bounds.center(), gpui_kit::Modifiers::default());
        vcx.run_until_parked();
        assert_eq!(
            view.read_with(&vcx, |this, _| this.selected_project_id),
            None,
            "Back arrow must return to ProjectHub (back_bounds={back_bounds:?})"
        );

        std::thread::sleep(std::time::Duration::from_millis(250));
        vcx.background_executor
            .advance_clock(std::time::Duration::from_millis(250));
        vcx.update(|window, cx| {
            window.refresh();
            let _ = window.draw(cx);
        });
        vcx.run_until_parked();
        let fwd_bounds = vcx.debug_bounds("nav-fwd-wrap").expect("fwd bounds");
        vcx.simulate_click(fwd_bounds.center(), gpui_kit::Modifiers::default());
        vcx.run_until_parked();
        assert_eq!(
            view.read_with(&vcx, |this, _| this.selected_project_id),
            Some(77),
            "Forward arrow must navigate forward to project (fwd_bounds={fwd_bounds:?})"
        );

        let _ = window;
    }
}
