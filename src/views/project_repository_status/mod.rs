//! Repository master/detail browser modeled on Fork/Tower & `docs/redesign-app.html`.

mod header;
mod rail;
mod tabs;
mod types;

pub(crate) use types::status_text;
pub use types::{
    EditorIconKind, ExternalEditor, LanguageBreakdownState, RepoInspectorTab, RepoRailFilter,
    RepositoryAction, RepositoryPresentation, available_editors, build_repository_presentation,
    build_repository_presentation_with_icon, is_app_installed, open_path_in_editor,
};

use crate::components::icons::{download_icon, refresh_icon};
use crate::components::motion_button::Button;
use crate::controllers::git_controller::GitActivity;
use crate::controllers::job_registry::{RepoClonePhase, RepoStateEntry};
use crate::repository_git::repository_owner;
use crate::styles::theme::is_dark_theme;
use crate::workspace::WorkspaceProject;
use crate::workspace_sources::RepoKey;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    App, Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    RenderOnce, ScrollHandle, ScrollStrategy, StatefulInteractiveElement as _, Styled as _,
    UniformListScrollHandle, Window, black, div, px, white,
};
use header::{InspectorHeaderProps, render_inspector_header};
use rail::{RailRenderProps, render_repo_rail};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tabs::{
    render_action_notice, render_details_section, render_history_section, render_inspector_tabs,
    render_manage_section,
};
use types::{
    ActionCb, InspectorSnapshot, InspectorTabCb, OpenInEditorCb, ProjectIdCb, RailCounts,
    RailFilterCb, RepoActionCb, RepoHealthBucket, RepoKeyCb, StringCb, VirtualRowData,
    classify_health_bucket, derive_rail_badge, format_age_minutes, is_stale_lock, row_activity,
};

#[derive(Clone)]
struct RepoViewCallbacks {
    on_check: ActionCb,
    on_toggle_auto_fetch: ProjectIdCb,
    on_check_selected: RepoKeyCb,
    on_update: RepoKeyCb,
    on_pull_all: ActionCb,
    on_clone: RepoKeyCb,
    on_retry_clone: RepoKeyCb,
    on_remove_incomplete: RepoKeyCb,
    on_clone_all: ActionCb,
    on_select: RepoKeyCb,
    on_open: StringCb,
    on_toggle_commits: ActionCb,
    on_toggle_languages: RepoKeyCb,
    on_toggle_editor_menu: ActionCb,
    on_select_editor: StringCb,
    on_open_in_editor: OpenInEditorCb,
    on_repository_action: RepoActionCb,
}

struct PreparedRepoRow {
    row: VirtualRowData,
    bucket: RepoHealthBucket,
    snapshot: InspectorSnapshot,
}

#[derive(IntoElement)]
struct RepositorySplitView {
    project_id: u128,
    prepared: Vec<PreparedRepoRow>,
    counts: RailCounts,
    selected_key: Option<RepoKey>,
    has_search_query: bool,
    search_input: Entity<InputState>,
    inspect_busy: bool,
    clone_busy: bool,
    check_completed: usize,
    check_total: usize,
    visible_keys_sink: Arc<Mutex<HashSet<RepoKey>>>,
    list_scroll: UniformListScrollHandle,
    detail_scroll: ScrollHandle,
    last_checked_at: Option<u64>,
    auto_fetch_enabled: bool,
    commits_collapsed: bool,
    selected_editor_id: String,
    editors: Vec<ExternalEditor>,
    editor_menu_open: bool,
    callbacks: RepoViewCallbacks,
}

impl RenderOnce for RepositorySplitView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let filter_state =
            window.use_keyed_state("repo-rail-filter", cx, |_, _| RepoRailFilter::default());
        let tab_state =
            window.use_keyed_state("repo-inspector-tab", cx, |_, _| RepoInspectorTab::default());
        let rail_focus = window
            .use_keyed_state("repo-rail-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();

        let active_filter = *filter_state.read(cx);
        let active_tab = *tab_state.read(cx);

        let busy = self.inspect_busy || self.clone_busy;
        let is_dark = is_dark_theme(cx.theme());
        let divider = if is_dark {
            white().opacity(0.065)
        } else {
            black().opacity(0.07)
        };

        let filtered_indices: Vec<usize> = self
            .prepared
            .iter()
            .enumerate()
            .filter(|(_, item)| active_filter.matches(item.bucket))
            .map(|(idx, _)| idx)
            .collect();

        let active_filtered_pos = self
            .selected_key
            .as_ref()
            .and_then(|sel| {
                filtered_indices
                    .iter()
                    .position(|&i| &self.prepared[i].row.key == sel)
            })
            .or(if filtered_indices.is_empty() {
                None
            } else {
                Some(0)
            });

        let active_snapshot = active_filtered_pos.map(|pos| {
            let idx = filtered_indices[pos];
            &self.prepared[idx].snapshot
        });
        let active_key = active_snapshot.map(|s| &s.key);

        let rows: Vec<VirtualRowData> = filtered_indices
            .iter()
            .map(|&idx| {
                let mut row = self.prepared[idx].row.clone();
                row.is_active = active_key == Some(&row.key);
                row
            })
            .collect();

        let nav_keys: Vec<RepoKey> = rows.iter().map(|r| r.key.clone()).collect();
        let nav_scroll = self.list_scroll.clone();
        let nav_select = self.callbacks.on_select.clone();

        let filter_state_setter = filter_state.clone();
        let on_set_filter: RailFilterCb = Rc::new(move |next, _, cx| {
            filter_state_setter.update(cx, |cur, cx| {
                if *cur != next {
                    *cur = next;
                    cx.notify();
                }
            });
        });

        let tab_state_setter = tab_state.clone();
        let on_set_tab: InspectorTabCb = Rc::new(move |next, _, cx| {
            tab_state_setter.update(cx, |cur, cx| {
                if *cur != next {
                    *cur = next;
                    cx.notify();
                }
            });
        });

        let rail = render_repo_rail(
            RailRenderProps {
                rows,
                counts: self.counts,
                filter: active_filter,
                has_search_query: self.has_search_query,
                search_input: self.search_input,
                list_scroll: self.list_scroll,
                visible_keys_sink: self.visible_keys_sink,
                rail_focus: rail_focus.clone(),
                on_select: self.callbacks.on_select.clone(),
                on_set_filter,
            },
            cx,
        );

        let selected_editor = self
            .editors
            .iter()
            .find(|e| e.id == self.selected_editor_id)
            .or_else(|| self.editors.first());
        let editor_id = selected_editor.map_or("finder", |e| e.id);
        let editor_short = selected_editor.map_or("Editor", ExternalEditor::short_name);

        let inspector = if let Some(repo) = active_snapshot {
            let (status_label, _, _) = status_text(repo.status.as_ref());
            let has_lock_warning = is_stale_lock(repo.status.as_ref(), &repo.stale_locks);

            let header = render_inspector_header(
                InspectorHeaderProps {
                    repo,
                    busy,
                    selected_editor_id: &self.selected_editor_id,
                    editors: &self.editors,
                    editor_menu_open: self.editor_menu_open,
                    on_check_selected: self.callbacks.on_check_selected.clone(),
                    on_update: self.callbacks.on_update.clone(),
                    on_clone: self.callbacks.on_clone.clone(),
                    on_retry_clone: self.callbacks.on_retry_clone.clone(),
                    on_open: self.callbacks.on_open.clone(),
                    on_toggle_editor_menu: self.callbacks.on_toggle_editor_menu.clone(),
                    on_select_editor: self.callbacks.on_select_editor.clone(),
                    on_open_in_editor: self.callbacks.on_open_in_editor.clone(),
                    on_repository_action: self.callbacks.on_repository_action.clone(),
                },
                cx,
            );

            let tab_bar = render_inspector_tabs(active_tab, has_lock_warning, cx, on_set_tab);

            let mut body_inner = div().w_full().max_w(px(780.)).flex().flex_col().gap_3();
            if let Some(notice) = render_action_notice(
                repo,
                busy,
                editor_id,
                editor_short,
                cx,
                self.callbacks.on_remove_incomplete.clone(),
                self.callbacks.on_retry_clone.clone(),
                self.callbacks.on_open_in_editor.clone(),
                self.callbacks.on_repository_action.clone(),
            ) {
                body_inner = body_inner.child(notice);
            }

            let tab_content = match active_tab {
                RepoInspectorTab::History => render_history_section(
                    repo,
                    self.commits_collapsed,
                    cx,
                    self.callbacks.on_toggle_commits.clone(),
                )
                .into_any_element(),
                RepoInspectorTab::Details => render_details_section(
                    repo,
                    cx,
                    self.callbacks.on_toggle_languages.clone(),
                    self.callbacks.on_open_in_editor.clone(),
                )
                .into_any_element(),
                RepoInspectorTab::Manage => render_manage_section(
                    repo,
                    busy,
                    cx,
                    self.callbacks.on_check_selected.clone(),
                    self.callbacks.on_repository_action.clone(),
                )
                .into_any_element(),
            };
            body_inner = body_inner.child(tab_content);

            let body_scroll = div()
                .id("repo-inspector-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .track_scroll(&self.detail_scroll)
                .px_5()
                .py_3p5()
                .pb_8()
                .child(body_inner);

            let checked_label = if self.inspect_busy && self.check_total > 0 {
                format!("Checking {}/{}…", self.check_completed, self.check_total)
            } else if let Some(ts) = self.last_checked_at {
                format!("Checked {}", format_age_minutes(ts))
            } else {
                status_label.to_string()
            };

            let footer = render_footer(
                self.project_id,
                self.counts,
                busy,
                self.auto_fetch_enabled,
                checked_label,
                divider,
                cx,
                &self.callbacks,
            );

            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .debug_selector(|| "repo-detail-panel".into())
                .child(header)
                .child(tab_bar)
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .child(body_scroll)
                        .vertical_scrollbar(&self.detail_scroll),
                )
                .child(footer)
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.5))
                .text_color(cx.theme().muted_foreground)
                .debug_selector(|| "repo-detail-panel".into())
                .child(
                    if self.has_search_query || active_filter != RepoRailFilter::All {
                        "No repositories match the current filter."
                    } else {
                        "Select a repository to inspect."
                    },
                )
                .into_any_element()
        };

        div()
            .flex()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .track_focus(&rail_focus)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if nav_keys.is_empty() {
                    return;
                }
                let next_pos = match event.keystroke.key.as_str() {
                    "down" => Some(match active_filtered_pos {
                        Some(pos) => (pos + 1).min(nav_keys.len() - 1),
                        None => 0,
                    }),
                    "up" => Some(match active_filtered_pos {
                        Some(pos) => pos.saturating_sub(1),
                        None => 0,
                    }),
                    _ => None,
                };
                if let Some(pos) = next_pos
                    && Some(pos) != active_filtered_pos
                {
                    let key = nav_keys[pos].clone();
                    nav_scroll.scroll_to_item(pos, ScrollStrategy::Center);
                    nav_select(key, window, cx);
                    cx.stop_propagation();
                }
            })
            .child(rail)
            .child(inspector)
    }
}

#[allow(clippy::too_many_arguments)]
fn render_footer(
    project_id: u128,
    counts: RailCounts,
    busy: bool,
    auto_fetch_enabled: bool,
    checked_label: String,
    divider: gpui_kit::Hsla,
    cx: &App,
    callbacks: &RepoViewCallbacks,
) -> impl IntoElement {
    let on_autofetch = callbacks.on_toggle_auto_fetch.clone();
    let on_pull_all = callbacks.on_pull_all.clone();
    let on_clone_all = callbacks.on_clone_all.clone();
    let on_check = callbacks.on_check.clone();

    let mut foot_right = div().flex().items_center().flex_shrink_0().gap_1p5();
    foot_right = foot_right.child(
        Button::new("repo-foot-autofetch")
            .label(if auto_fetch_enabled {
                "Auto-fetch: On"
            } else {
                "Auto-fetch: Off"
            })
            .compact()
            .ghost()
            .on_click(move |_, window, cx| on_autofetch(project_id, window, cx)),
    );
    if counts.behind > 0 {
        foot_right = foot_right.child(
            Button::new("repo-foot-pull-all")
                .icon(download_icon())
                .label(format!("Pull ({})", counts.behind))
                .compact()
                .outline()
                .disabled(busy)
                .on_click(move |_, window, cx| on_pull_all(window, cx)),
        );
    }
    if counts.missing > 0 {
        foot_right = foot_right.child(
            Button::new("repo-foot-clone-all")
                .label(format!("Clone ({})", counts.missing))
                .compact()
                .outline()
                .disabled(busy)
                .on_click(move |_, window, cx| on_clone_all(window, cx)),
        );
    }
    foot_right = foot_right.child(
        Button::new("repo-foot-check")
            .icon(refresh_icon())
            .label("Check")
            .compact()
            .ghost()
            .disabled(busy)
            .on_click(move |_, window, cx| on_check(window, cx)),
    );

    div()
        .min_h(px(36.))
        .px_4()
        .py_1()
        .border_t_1()
        .border_color(divider)
        .bg(cx.theme().secondary)
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_2()
        .flex_shrink_0()
        .overflow_hidden()
        .text_size(px(10.5))
        .text_color(cx.theme().muted_foreground)
        .child(
            div()
                .flex()
                .items_center()
                .min_w_0()
                .gap_2p5()
                .truncate()
                .child(checked_label)
                .child("↑↓ · ⌘, · ⌘K"),
        )
        .child(foot_right)
}

#[allow(clippy::too_many_arguments)]
pub fn render_project_repository_status<
    T: 'static,
    FCheck: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FToggleAutoFetch: Fn(u128, &mut T, &mut Context<T>) + Copy + 'static,
    FCheckSelected: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FUpdate: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FPullAll: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FClone: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FRetryClone: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FRemoveIncomplete: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FCloneAll: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FSelect: Fn(RepoKey, &mut T, &mut Context<T>) + Copy + 'static,
    FOpen: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FBrowseSources: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FToggleCommits: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FToggleLanguages: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FToggleEditorMenu: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FSelectEditor: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FOpenInEditor: Fn(PathBuf, String, &mut T, &mut Context<T>) + Copy + 'static,
    FRepositoryAction: Fn(RepoKey, RepositoryAction, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
>(
    project: &WorkspaceProject,
    repos: &HashMap<RepoKey, RepoStateEntry>,
    clone_states: &HashMap<RepoKey, RepoClonePhase>,
    selected: Option<&RepoKey>,
    search_input: &Entity<InputState>,
    inspect_busy: bool,
    clone_busy: bool,
    check_completed: usize,
    check_total: usize,
    activity: Option<GitActivity>,
    pending: &HashSet<RepoKey>,
    visible_keys_sink: &Arc<Mutex<HashSet<RepoKey>>>,
    list_scroll: &UniformListScrollHandle,
    detail_scroll: &ScrollHandle,
    last_checked_at: Option<u64>,
    auto_fetch_enabled: bool,
    commits_collapsed: bool,
    languages_expanded: &HashSet<RepoKey>,
    language_breakdowns: &HashMap<RepoKey, LanguageBreakdownState>,
    selected_editor_id: &str,
    editors: &[ExternalEditor],
    editor_menu_open: bool,
    cx: &Context<T>,
    on_check: FCheck,
    on_toggle_auto_fetch: FToggleAutoFetch,
    on_check_selected: FCheckSelected,
    on_update: FUpdate,
    on_pull_all: FPullAll,
    on_clone: FClone,
    on_retry_clone: FRetryClone,
    on_remove_incomplete: FRemoveIncomplete,
    on_clone_all: FCloneAll,
    on_select: FSelect,
    on_open: FOpen,
    on_browse_sources: FBrowseSources,
    on_toggle_commits: FToggleCommits,
    on_toggle_languages: FToggleLanguages,
    on_toggle_editor_menu: FToggleEditorMenu,
    on_select_editor: FSelectEditor,
    on_open_in_editor: FOpenInEditor,
    on_repository_action: FRepositoryAction,
) -> impl IntoElement {
    let mut seen_keys = HashSet::new();
    let all_repositories: Vec<_> = project
        .sources
        .iter()
        .flat_map(|source| {
            source
                .repositories
                .iter()
                .filter(|repo| repo.selected)
                .map(move |repo| (project.repo_key(source, repo), source, repo))
        })
        .filter(|(key, _, _)| seen_keys.insert(key.clone()))
        .collect();

    if all_repositories.is_empty() {
        return div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .flex_1()
            .size_full()
            .gap_3()
            .p_6()
            .child(
                div()
                    .text_size(px(15.))
                    .font_semibold()
                    .child("No repositories tracked yet"),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(cx.theme().muted_foreground)
                    .child("Choose repositories in Sources to inspect status and history."),
            )
            .child(
                Button::new("repos-empty-browse-sources")
                    .label("Browse Sources")
                    .primary()
                    .on_click(
                        cx.listener(move |this, _, window, cx| on_browse_sources(this, window, cx)),
                    ),
            )
            .into_any_element();
    }

    let query = search_input.read(cx).value().trim().to_lowercase();
    let has_search_query = !query.is_empty();

    let mut counts = RailCounts {
        total: all_repositories.len(),
        ..Default::default()
    };
    let mut prepared = Vec::with_capacity(all_repositories.len());

    for (key, source, repo) in all_repositories {
        let entry = repos.get(&key);
        let status = entry.map(RepoStateEntry::status);
        let pres = entry.map(RepoStateEntry::presentation);
        let record = entry.map(RepoStateEntry::record);
        let clone_phase = clone_states.get(&key);
        let stale_locks = record.map(|r| r.stale_locks.as_slice()).unwrap_or(&[]);

        let bucket = classify_health_bucket(status, clone_phase, stale_locks);
        match bucket {
            RepoHealthBucket::Behind => counts.behind += 1,
            RepoHealthBucket::Issue => counts.issues += 1,
            RepoHealthBucket::Clean => counts.clean += 1,
            RepoHealthBucket::Missing => counts.missing += 1,
            RepoHealthBucket::Other => {}
        }

        let owner_handle = repository_owner(source, repo);
        let matches_search = query.is_empty()
            || repo.name.to_lowercase().contains(&query)
            || owner_handle.to_lowercase().contains(&query)
            || repo
                .description
                .as_ref()
                .is_some_and(|d| d.to_lowercase().contains(&query));
        if !matches_search {
            continue;
        }

        let act = row_activity(activity, pending, &key);
        let ahead_count = record.and_then(|r| r.ahead_count);
        let behind_count = record.and_then(|r| r.behind_count);
        let (badge_label, badge_tone) = derive_rail_badge(
            act,
            clone_phase,
            status,
            ahead_count,
            behind_count,
            stale_locks,
        );

        let default_branch = if repo.default_branch.is_empty() {
            "main"
        } else {
            repo.default_branch.as_str()
        };
        let branch = record
            .and_then(|r| r.branch.as_deref())
            .filter(|b| !b.is_empty())
            .unwrap_or(default_branch)
            .to_string();

        let icon_path = pres.and_then(|p| p.icon_path.clone());
        let version_tag = pres.and_then(|p| p.version_tag.clone());
        let local_path = crate::repository_git::resolve_target_path(
            &project.directory,
            project.disk_layout,
            owner_handle,
            &repo.name,
        );

        let row = VirtualRowData {
            key: key.clone(),
            name: repo.name.clone(),
            owner_handle: owner_handle.to_string(),
            provider: source.provider.clone(),
            branch: branch.clone(),
            icon_path: icon_path.clone(),
            version_tag: version_tag.clone(),
            badge_label,
            badge_tone,
            is_active: false,
        };

        let snapshot = InspectorSnapshot {
            key: key.clone(),
            name: repo.name.clone(),
            owner: owner_handle.to_string(),
            provider: source.provider.clone(),
            branch,
            version_tag,
            language: repo.primary_language.clone(),
            description: repo.description.clone().unwrap_or_default(),
            is_private: repo.is_private,
            icon_path,
            browser_url: source.repository_browser_url(repo),
            local_path,
            present: pres.is_some_and(|p| p.present),
            status: status.cloned(),
            clone_phase: clone_phase.cloned(),
            activity: act,
            ahead_count,
            behind_count,
            local_sha: record.and_then(|r| r.head_sha.clone()),
            remote_sha: record.and_then(|r| r.remote_sha.clone()),
            stale_locks: stale_locks.to_vec(),
            stale_index_suspected: record.is_some_and(|r| r.stale_index_suspected),
            dirty_tracked: record.and_then(|r| r.dirty_tracked),
            has_untracked: record.and_then(|r| r.has_untracked),
            can_pull_clean: entry.is_some_and(RepoStateEntry::can_pull),
            commits: pres.map(|p| p.recent_commits.clone()).unwrap_or_default(),
            languages_expanded: languages_expanded.contains(&key),
            language_state: language_breakdowns.get(&key).cloned(),
            last_checked_at: record
                .and_then(|r| {
                    r.last_fetched_at
                        .or(r.last_probed_at)
                        .or(r.last_inspected_at)
                })
                .or(last_checked_at),
        };

        prepared.push(PreparedRepoRow {
            row,
            bucket,
            snapshot,
        });
    }

    let host_check = cx.entity().clone();
    let host_af = cx.entity().clone();
    let host_check_sel = cx.entity().clone();
    let host_update = cx.entity().clone();
    let host_pull_all = cx.entity().clone();
    let host_clone = cx.entity().clone();
    let host_retry = cx.entity().clone();
    let host_rm_inc = cx.entity().clone();
    let host_clone_all = cx.entity().clone();
    let host_select = cx.entity().clone();
    let host_open = cx.entity().clone();
    let host_commits = cx.entity().clone();
    let host_langs = cx.entity().clone();
    let host_ed_menu = cx.entity().clone();
    let host_ed_sel = cx.entity().clone();
    let host_open_ed = cx.entity().clone();
    let host_action = cx.entity().clone();

    let callbacks = RepoViewCallbacks {
        on_check: Rc::new(move |window, cx| {
            host_check.update(cx, |this, cx| on_check(this, window, cx));
        }),
        on_toggle_auto_fetch: Rc::new(move |pid, _, cx| {
            host_af.update(cx, |this, cx| on_toggle_auto_fetch(pid, this, cx));
        }),
        on_check_selected: Rc::new(move |key, window, cx| {
            host_check_sel.update(cx, |this, cx| on_check_selected(key, this, window, cx));
        }),
        on_update: Rc::new(move |key, window, cx| {
            host_update.update(cx, |this, cx| on_update(key, this, window, cx));
        }),
        on_pull_all: Rc::new(move |window, cx| {
            host_pull_all.update(cx, |this, cx| on_pull_all(this, window, cx));
        }),
        on_clone: Rc::new(move |key, window, cx| {
            host_clone.update(cx, |this, cx| on_clone(key, this, window, cx));
        }),
        on_retry_clone: Rc::new(move |key, window, cx| {
            host_retry.update(cx, |this, cx| on_retry_clone(key, this, window, cx));
        }),
        on_remove_incomplete: Rc::new(move |key, window, cx| {
            host_rm_inc.update(cx, |this, cx| on_remove_incomplete(key, this, window, cx));
        }),
        on_clone_all: Rc::new(move |window, cx| {
            host_clone_all.update(cx, |this, cx| on_clone_all(this, window, cx));
        }),
        on_select: Rc::new(move |key, _, cx| {
            host_select.update(cx, |this, cx| on_select(key, this, cx));
        }),
        on_open: Rc::new(move |url, _, cx| {
            host_open.update(cx, |this, cx| on_open(url, this, cx));
        }),
        on_toggle_commits: Rc::new(move |_, cx| {
            host_commits.update(cx, |this, cx| on_toggle_commits(this, cx));
        }),
        on_toggle_languages: Rc::new(move |key, window, cx| {
            host_langs.update(cx, |this, cx| on_toggle_languages(key, this, window, cx));
        }),
        on_toggle_editor_menu: Rc::new(move |_, cx| {
            host_ed_menu.update(cx, |this, cx| on_toggle_editor_menu(this, cx));
        }),
        on_select_editor: Rc::new(move |id, _, cx| {
            host_ed_sel.update(cx, |this, cx| on_select_editor(id, this, cx));
        }),
        on_open_in_editor: Rc::new(move |path, id, _, cx| {
            host_open_ed.update(cx, |this, cx| on_open_in_editor(path, id, this, cx));
        }),
        on_repository_action: Rc::new(move |key, action, window, cx| {
            host_action.update(cx, |this, cx| {
                on_repository_action(key, action, this, window, cx)
            });
        }),
    };

    RepositorySplitView {
        project_id: project.id,
        prepared,
        counts,
        selected_key: selected.cloned(),
        has_search_query,
        search_input: search_input.clone(),
        inspect_busy,
        clone_busy,
        check_completed,
        check_total,
        visible_keys_sink: Arc::clone(visible_keys_sink),
        list_scroll: list_scroll.clone(),
        detail_scroll: detail_scroll.clone(),
        last_checked_at,
        auto_fetch_enabled,
        commits_collapsed,
        selected_editor_id: selected_editor_id.to_string(),
        editors: editors.to_vec(),
        editor_menu_open,
        callbacks,
    }
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::types::{
        BadgeTone, RepoHealthBucket, build_language_bar_segments, can_review_clone,
        classify_health_bucket, derive_rail_badge, format_ahead_behind, is_stale_lock,
        row_activity,
    };
    use super::*;
    use release_desk_git::{CloneState, CloneStatus, DestinationKind};
    use release_desk_store::source_fetcher::LanguageUsage;

    #[test]
    fn pull_activity_is_scoped_to_pending_repositories() {
        let key_a = RepoKey::new("github", "github.com", "owner", "alpha");
        let key_b = RepoKey::new("github", "github.com", "owner", "beta");
        let pending = HashSet::from([key_a.clone()]);
        assert_eq!(
            row_activity(Some(GitActivity::Pulling), &pending, &key_a),
            Some(GitActivity::Pulling)
        );
        assert_eq!(
            row_activity(Some(GitActivity::Pulling), &pending, &key_b),
            None
        );
        assert_eq!(row_activity(None, &pending, &key_a), None);
    }

    fn status(state: CloneStatus, fetched: bool) -> crate::repository_git::RepositoryStatus {
        crate::repository_git::RepositoryStatus {
            key: RepoKey::new("github", "github.com", "owner", "repo"),
            destination: if state == CloneStatus::NotCloned {
                DestinationKind::Missing
            } else {
                DestinationKind::GitRepo
            },
            state: Ok(CloneState {
                status: state,
                branch: None,
                local_revision: Some("local".into()),
                remote_revision: Some("remote".into()),
                message: None,
            }),
            fetched,
        }
    }

    #[test]
    fn update_action_requires_fresh_check_and_behind_state() {
        assert!(!status_text(None).2);
        assert!(!status_text(Some(&status(CloneStatus::Behind, false))).2);
        assert!(status_text(Some(&status(CloneStatus::Behind, true))).2);
        assert!(!status_text(Some(&status(CloneStatus::Dirty, true))).2);
        assert!(!status_text(Some(&status(CloneStatus::Current, true))).2);
    }

    #[test]
    fn clone_review_requires_observed_missing_clone() {
        assert!(!can_review_clone(None));
        assert!(can_review_clone(Some(&status(
            CloneStatus::NotCloned,
            false
        ))));
        assert!(!can_review_clone(Some(&status(CloneStatus::Current, true))));
        assert!(!can_review_clone(Some(&status(CloneStatus::Error, false))));
    }

    #[test]
    fn local_and_fetched_states_have_distinct_labels() {
        assert_eq!(
            status_text(Some(&status(CloneStatus::Current, false))).0,
            "Check for updates"
        );
        assert_eq!(
            status_text(Some(&status(CloneStatus::Current, true))).0,
            "Up to date"
        );
        assert_eq!(
            status_text(Some(&status(CloneStatus::Behind, false))).0,
            "Update shown at last check"
        );
        let mut empty = status(CloneStatus::Current, true);
        empty.state.as_mut().unwrap().local_revision = None;
        assert_eq!(status_text(Some(&empty)).0, "No commits published");
        empty.fetched = false;
        assert_eq!(status_text(Some(&empty)).0, "No local commits");
    }

    #[test]
    fn external_editor_detection_and_fallback() {
        assert!(is_app_installed("Finder"));
        assert!(is_app_installed("Terminal"));
        assert!(!is_app_installed("DefinitelyNonExistentApp12345XYZ"));

        let editors = available_editors();
        assert!(!editors.is_empty());
        assert!(editors.iter().any(|e| e.id == "finder"));
        assert!(editors.iter().any(|e| e.id == "terminal"));
    }

    #[test]
    fn editor_short_name_keeps_header_compact() {
        let vscode = ExternalEditor {
            id: "vscode",
            name: "Visual Studio Code",
            app_name: "Visual Studio Code",
            icon_kind: EditorIconKind::VsCode,
        };
        let zed = ExternalEditor {
            id: "zed",
            name: "Zed",
            app_name: "Zed",
            icon_kind: EditorIconKind::Zed,
        };
        assert_eq!(vscode.short_name(), "VS Code");
        assert_eq!(zed.short_name(), "Zed");
    }

    #[test]
    fn ahead_behind_formatting_handles_all_combinations() {
        assert_eq!(format_ahead_behind(None, None), None);
        assert_eq!(format_ahead_behind(Some(0), Some(0)), None);
        assert_eq!(format_ahead_behind(Some(3), Some(0)), Some("↑3".into()));
        assert_eq!(format_ahead_behind(Some(0), Some(4)), Some("↓4".into()));
        assert_eq!(format_ahead_behind(Some(2), Some(5)), Some("↑2 ↓5".into()));
    }

    #[test]
    fn rail_badge_and_filter_bucket_surface_locks_and_counts() {
        let behind = status(CloneStatus::Behind, true);
        let locks = vec![".git/index.lock".to_string()];

        assert!(is_stale_lock(Some(&behind), &locks));
        assert_eq!(
            classify_health_bucket(Some(&behind), None, &locks),
            RepoHealthBucket::Issue
        );
        assert_eq!(
            derive_rail_badge(None, None, Some(&behind), Some(0), Some(4), &locks),
            ("Lock".to_string(), BadgeTone::Danger)
        );
        assert_eq!(
            derive_rail_badge(None, None, Some(&behind), Some(0), Some(4), &[]),
            ("↓4".to_string(), BadgeTone::Warning)
        );
        assert_eq!(
            classify_health_bucket(Some(&behind), None, &[]),
            RepoHealthBucket::Behind
        );
        assert!(RepoRailFilter::Behind.matches(RepoHealthBucket::Behind));
        assert!(!RepoRailFilter::Clean.matches(RepoHealthBucket::Behind));
        assert!(RepoRailFilter::Issues.matches(RepoHealthBucket::Issue));
    }

    #[test]
    fn language_bar_segments_normalize_without_overflow() {
        let usages = vec![
            LanguageUsage {
                name: "Rust".into(),
                percentage: 90.0,
            },
            LanguageUsage {
                name: "TOML".into(),
                percentage: 5.0,
            },
            LanguageUsage {
                name: "Shell".into(),
                percentage: 5.0,
            },
        ];
        let segments = build_language_bar_segments(&usages, 2);
        let sum: f32 = segments.iter().map(|(_, r)| *r).sum();
        assert_eq!(segments.len(), 2);
        assert!(
            (sum - 1.0).abs() < 1e-4,
            "expected normalized sum 1.0, got {sum}"
        );
    }
}
