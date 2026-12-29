//! Interactive import review and confirmation dialog (`680px` max modal sheet).
//!
//! Allows users to inspect how repositories were discovered (metadata snapshot vs
//! raw Git checkout scan), confirm the destination source handle and provider, and
//! selectively choose which repositories to import.

use crate::components::avatar::{repo_icon_with_provider, source_avatar};
use crate::components::badge::{
    PillVariant, branch_chip, checkbox, language_chip, status_pill, tabular_nums, version_pill,
    visibility_chip,
};
use crate::components::icons::{close_icon, folder_icon};
use crate::components::motion_button::Button;
use crate::components::provider_icon::provider_plate_chip;
use crate::modules::icon_agent::resolve_icon_for;
use crate::modules::importer::{DiscoveredRepoItem, DiscoveredWorkspace};
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use crate::workspace::ProviderChoice;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{
    AnyElement, AppContext as _, Context, ElementId, Entity, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    Window, black, div, px, white,
};
use std::path::{Path, PathBuf};

const DIALOG_W: f32 = 680.;
const DIALOG_MAX_H: f32 = 600.;
const DIALOG_CHROME_H: f32 = 256.;
const LIST_MIN_H: f32 = 120.;
const LIST_MAX_H: f32 = 344.;
const LIST_EMPTY_H: f32 = 156.;
const ROW_ESTIMATED_H: f32 = 52.;
const ROW_ICON_SIZE: f32 = 22.;
const SOURCE_AVATAR_SIZE: f32 = 38.;

/// State for the active import confirmation dialog.
pub struct ImportDialogState {
    pub project_id: u128,
    pub project_dir: PathBuf,
    pub discovered: DiscoveredWorkspace,
    pub handle_input: Entity<InputState>,
    pub selected_indices: Vec<bool>,
    pub avatar_path: Option<PathBuf>,
    repo_icon_paths: Vec<Option<PathBuf>>,
}

impl ImportDialogState {
    pub fn new<T: 'static>(
        project_id: u128,
        project_dir: PathBuf,
        discovered: DiscoveredWorkspace,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Self {
        let repo_count = discovered.repositories.len();
        let placeholder = if is_local_provider(&discovered.provider) {
            "Local source label (e.g. local)"
        } else {
            "Organization or user handle"
        };
        let handle_input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        handle_input.update(cx, |input, cx| {
            input.set_value(discovered.source_handle.clone(), window, cx);
        });

        let avatar_path = discovered
            .avatar_url
            .is_some()
            .then(|| resolve_avatar_cache_path(&discovered.provider, &discovered.source_handle))
            .flatten();

        let repo_icon_paths = discovered
            .repositories
            .iter()
            .map(|repo| resolve_repo_icon(&project_dir, &discovered, repo))
            .collect();

        Self {
            project_id,
            project_dir,
            discovered,
            handle_input,
            selected_indices: vec![true; repo_count],
            avatar_path,
            repo_icon_paths,
        }
    }

    pub fn selected_count(&self) -> usize {
        let total = self.discovered.repositories.len();
        self.selected_indices
            .iter()
            .take(total)
            .filter(|&&s| s)
            .count()
    }

    pub fn toggle_repo(&mut self, index: usize) {
        if let Some(val) = self.selected_indices.get_mut(index) {
            *val = !*val;
        }
    }

    pub fn set_all_selected(&mut self, selected: bool) {
        self.selected_indices.fill(selected);
    }

    fn all_selected(&self) -> bool {
        let total = self.discovered.repositories.len();
        total > 0 && self.selected_indices.iter().take(total).all(|&s| s)
    }

    fn repo_icon_path(&self, index: usize) -> Option<&Path> {
        self.repo_icon_paths.get(index).and_then(Option::as_deref)
    }
}

fn resolve_avatar_cache_path(provider: &str, handle: &str) -> Option<PathBuf> {
    let dir = crate::settings::settings_path()
        .ok()?
        .parent()?
        .join("avatars");
    let safe = |part: &str| {
        part.chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                    ch
                } else {
                    '_'
                }
            })
            .collect::<String>()
    };
    Some(dir.join(format!("{}-{}.png", safe(provider), safe(handle))))
}

fn resolve_repo_icon(
    project_dir: &Path,
    discovered: &DiscoveredWorkspace,
    repo: &DiscoveredRepoItem,
) -> Option<PathBuf> {
    let owner = repo_lookup_owner(repo, &discovered.source_handle);
    resolve_icon_for(Some(project_dir), &discovered.provider, owner, &repo.name).or_else(|| {
        if owner != discovered.source_handle {
            resolve_icon_for(
                Some(project_dir),
                &discovered.provider,
                &discovered.source_handle,
                &repo.name,
            )
        } else {
            None
        }
    })
}

fn repo_lookup_owner<'a>(repo: &'a DiscoveredRepoItem, fallback: &'a str) -> &'a str {
    repo.full_name
        .split_once('/')
        .map(|(owner, _)| owner.trim())
        .filter(|owner| !owner.is_empty())
        .unwrap_or(fallback)
}

fn is_local_provider(provider: &str) -> bool {
    provider.eq_ignore_ascii_case("local")
}

fn provider_display_label(provider: &str) -> &'static str {
    if is_local_provider(provider) {
        "Local"
    } else if provider.eq_ignore_ascii_case("custom") {
        "Custom"
    } else {
        ProviderChoice::from_source_provider(provider).label()
    }
}

fn subtle_divider(theme: &Theme) -> Hsla {
    if is_dark_theme(theme) {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    }
}

fn row_hover_bg(theme: &Theme) -> Hsla {
    if is_dark_theme(theme) {
        white().opacity(0.04)
    } else {
        black().opacity(0.03)
    }
}

fn row_selected_bg(theme: &Theme) -> Hsla {
    if is_dark_theme(theme) {
        white().opacity(0.035)
    } else {
        black().opacity(0.035)
    }
}

fn snapshot_badge_label(discovered: &DiscoveredWorkspace) -> String {
    if !discovered.detected_from_data_json {
        return "Git Checkout Scan".to_string();
    }
    if let Some(ref path) = discovered.snapshot_path {
        if path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|name| name == ".release-desk")
        {
            return "Snapshot: .release-desk/data.json".to_string();
        }
        if let Some(name) = path.file_name() {
            return format!("Snapshot: {}", name.to_string_lossy());
        }
    }
    "Snapshot: data.json".to_string()
}

fn plural_repositories(count: usize) -> String {
    if count == 1 {
        "1 repository".to_string()
    } else {
        format!("{count} repositories")
    }
}

fn discovery_headline(discovered: &DiscoveredWorkspace) -> String {
    let count = discovered.repositories.len();
    if discovered.detected_from_data_json {
        format!("{} found in snapshot", plural_repositories(count))
    } else if count == 1 {
        "1 Git checkout discovered".to_string()
    } else {
        format!("{count} Git checkouts discovered")
    }
}

fn effective_handle(raw_input: &str, fallback: &str) -> String {
    let trimmed = raw_input.trim().trim_start_matches('@');
    if !trimmed.is_empty() {
        trimmed.to_string()
    } else {
        let fb = fallback.trim().trim_start_matches('@');
        if fb.is_empty() {
            "local".to_string()
        } else {
            fb.to_string()
        }
    }
}

fn import_button_label(selected_count: usize) -> String {
    if selected_count == 0 {
        "Import".to_string()
    } else {
        format!("Import ({selected_count})")
    }
}

fn import_footer_summary(selected_count: usize, total_count: usize, handle: &str) -> String {
    if total_count == 0 {
        return "No repositories discovered".to_string();
    }
    if selected_count == 0 {
        return "Select at least one repository".to_string();
    }
    format!("{selected_count} of {total_count} selected → @{handle}")
}

fn dialog_height_for_repos(repo_count: usize) -> f32 {
    let list_h = if repo_count == 0 {
        LIST_EMPTY_H
    } else {
        (repo_count as f32 * ROW_ESTIMATED_H).clamp(LIST_MIN_H, LIST_MAX_H)
    };
    (DIALOG_CHROME_H + list_h).min(DIALOG_MAX_H)
}

fn provider_plate_badge(provider: &str, plate_size: f32, theme: &Theme) -> AnyElement {
    let icon_size = (plate_size * 0.62).round().max(8.);
    provider_plate_chip(provider, plate_size, icon_size, theme)
}

fn render_source_avatar_with_provider(state: &ImportDialogState, theme: &Theme) -> AnyElement {
    let fallback_name = state
        .discovered
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&state.discovered.source_handle);

    div()
        .relative()
        .flex_shrink_0()
        .w(px(SOURCE_AVATAR_SIZE))
        .h(px(SOURCE_AVATAR_SIZE))
        .child(source_avatar(
            fallback_name,
            state.avatar_path.as_deref(),
            SOURCE_AVATAR_SIZE,
            theme,
        ))
        .child(
            div()
                .absolute()
                .bottom(px(-2.))
                .right(px(-2.))
                .child(provider_plate_badge(&state.discovered.provider, 16., theme)),
        )
        .into_any_element()
}

fn render_provider_chip(provider: &str, theme: &Theme) -> impl IntoElement {
    let icon_wrap = provider_plate_chip(provider, 15., 10., theme);

    div()
        .px_1p5()
        .py_0p5()
        .rounded(px(metrics::RADIUS_CHIP))
        .bg(theme.secondary)
        .border_1()
        .border_color(theme.border)
        .text_size(px(10.5))
        .font_medium()
        .text_color(theme.foreground)
        .flex()
        .items_center()
        .flex_shrink_0()
        .whitespace_nowrap()
        .gap_1()
        .child(icon_wrap)
        .child(provider_display_label(provider))
}

fn render_titlebar<T: 'static>(
    cx: &Context<T>,
    on_cancel: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .h(px(38.))
        .px_3p5()
        .flex_shrink_0()
        .border_b_1()
        .border_color(subtle_divider(theme))
        .bg(theme.muted)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.5))
                .font_semibold()
                .text_color(theme.foreground)
                .truncate()
                .child("Import Local Repositories"),
        )
        .child(
            Button::new("import-close-btn")
                .icon(close_icon().w(px(14.)).h(px(14.)))
                .compact()
                .ghost()
                .tooltip("Close (Esc)")
                .on_click(cx.listener(move |this, _, window, cx| on_cancel(this, window, cx))),
        )
}

fn render_source_summary_card(state: &ImportDialogState, theme: &Theme) -> impl IntoElement {
    let is_snapshot = state.discovered.detected_from_data_json;
    let badge_text = snapshot_badge_label(&state.discovered);
    let badge_variant = if is_snapshot {
        PillVariant::Success
    } else {
        PillVariant::Primary
    };
    let handle_eyebrow = if is_local_provider(&state.discovered.provider) {
        "SOURCE LABEL"
    } else {
        "SOURCE USER / ORG"
    };

    div()
        .mx_4()
        .mt_3()
        .p_3()
        .flex_shrink_0()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .flex()
        .flex_col()
        .gap_2p5()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(render_source_avatar_with_provider(state, theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_features(tabular_nums())
                                        .text_size(px(13.))
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child(discovery_headline(&state.discovered)),
                                )
                                .child(status_pill(&badge_text, badge_variant, is_snapshot, theme)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_family(theme.mono_font_family.clone())
                                .text_size(px(11.))
                                .text_color(theme.muted_foreground)
                                .child(state.project_dir.display().to_string()),
                        ),
                ),
        )
        .child(
            div()
                .pt_2()
                .border_t_1()
                .border_color(subtle_divider(theme))
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .flex_shrink_0()
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_semibold()
                                .text_color(theme.muted_foreground)
                                .whitespace_nowrap()
                                .child(handle_eyebrow),
                        )
                        .child(render_provider_chip(&state.discovered.provider, theme)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&state.handle_input)),
                ),
        )
}

fn render_empty_discovery_state(project_dir: &Path, theme: &Theme) -> impl IntoElement {
    div()
        .w_full()
        .py_8()
        .px_5()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            div()
                .w(px(34.))
                .h(px(34.))
                .rounded_full()
                .bg(theme.muted)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    folder_icon()
                        .w(px(16.))
                        .h(px(16.))
                        .text_color(theme.muted_foreground),
                ),
        )
        .child(
            div()
                .text_size(px(13.))
                .font_semibold()
                .text_color(theme.foreground)
                .child("No repositories found"),
        )
        .child(
            div()
                .max_w(px(380.))
                .text_size(px(11.5))
                .text_color(theme.muted_foreground)
                .text_center()
                .child(format!(
                    "No .release-desk/data.json snapshot or Git checkouts were discovered in {}.",
                    project_dir.display()
                )),
        )
}

struct RepoRowProps<'a> {
    idx: usize,
    repo: &'a DiscoveredRepoItem,
    provider: &'a str,
    icon_path: Option<&'a Path>,
    is_selected: bool,
    is_last: bool,
}

fn render_repo_row<T: 'static>(
    props: RepoRowProps<'_>,
    cx: &Context<T>,
    on_toggle: impl Fn(usize, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let RepoRowProps {
        idx,
        repo,
        provider,
        icon_path,
        is_selected,
        is_last,
    } = props;
    let theme = cx.theme();
    let divider = subtle_divider(theme);
    let hover_bg = row_hover_bg(theme);

    let mut title_row = div().flex().items_center().min_w_0().gap_1p5().child(
        div()
            .text_size(px(12.5))
            .font_semibold()
            .text_color(theme.foreground)
            .truncate()
            .child(repo.name.clone()),
    );
    if repo.is_private {
        title_row = title_row.child(visibility_chip(true, theme));
    }

    let mut meta_row = div().flex().items_center().flex_shrink_0().gap_1p5();
    if let Some(ref version) = repo.latest_version {
        meta_row = meta_row.child(version_pill(version, theme));
    }
    meta_row = meta_row.child(branch_chip(&repo.default_branch, theme));
    if let Some(ref lang) = repo.primary_language {
        meta_row = meta_row.child(language_chip(lang, theme));
    }

    let description = repo
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .unwrap_or("Imported local repository");

    let mut row = div()
        .id(ElementId::Name(format!("pick-row-{idx}").into()))
        .w_full()
        .px_3()
        .py_2p5()
        .bg(if is_selected {
            row_selected_bg(theme)
        } else {
            theme.background
        })
        .hover(move |s| s.bg(hover_bg))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_2p5()
        .on_click(cx.listener(move |this, _, window, cx| on_toggle(idx, this, window, cx)))
        .child(checkbox(is_selected, theme))
        .child(repo_icon_with_provider(
            &repo.name,
            ROW_ICON_SIZE,
            icon_path,
            Some(provider),
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(title_row)
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(description.to_string()),
                ),
        )
        .child(meta_row);

    if !is_last {
        row = row.border_b_1().border_color(divider);
    }

    row
}

/// Render the interactive import modal overlay.
pub fn render_import_dialog<T: 'static>(
    state: &ImportDialogState,
    cx: &Context<T>,
    on_toggle: impl Fn(usize, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    on_select_all: impl Fn(bool, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    on_confirm: impl Fn(String, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    on_cancel: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let all_selected = state.all_selected();
    let selected_count = state.selected_count();
    let total_count = state.discovered.repositories.len();
    let raw_handle = state.handle_input.read(cx).value();
    let target_handle = effective_handle(raw_handle.as_ref(), &state.discovered.source_handle);
    let sheet_height = dialog_height_for_repos(total_count);

    let list_content = if total_count == 0 {
        render_empty_discovery_state(&state.project_dir, theme).into_any_element()
    } else {
        let last_idx = total_count.saturating_sub(1);
        let mut list = div().w_full().flex().flex_col();
        for (idx, repo) in state.discovered.repositories.iter().enumerate() {
            let is_selected = state.selected_indices.get(idx).copied().unwrap_or(false);
            list = list.child(render_repo_row(
                RepoRowProps {
                    idx,
                    repo,
                    provider: &state.discovered.provider,
                    icon_path: state.repo_icon_path(idx),
                    is_selected,
                    is_last: idx == last_idx,
                },
                cx,
                on_toggle,
            ));
        }
        list.into_any_element()
    };

    let sheet = div()
        .occlude()
        .relative()
        .w(px(DIALOG_W))
        .max_w_full()
        .h(px(sheet_height))
        .max_h_full()
        .rounded(px(metrics::RADIUS_MODAL))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(render_titlebar(cx, on_cancel))
        .child(render_source_summary_card(state, theme))
        .child(
            div()
                .px_4()
                .pt_3()
                .pb_2()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .font_features(tabular_nums())
                        .text_size(px(11.5))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child(format!(
                            "Discovered Repositories ({selected_count} of {total_count})"
                        )),
                )
                .child(
                    Button::new("toggle-all-repos")
                        .label(if all_selected {
                            "Deselect All"
                        } else {
                            "Select All"
                        })
                        .compact()
                        .ghost()
                        .disabled(total_count == 0)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_select_all(!all_selected, this, window, cx);
                        })),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .mx_4()
                .mb_3()
                .rounded(px(metrics::RADIUS_CARD))
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scrollbar()
                        .child(list_content),
                ),
        )
        .child(
            div()
                .px_4()
                .py_2p5()
                .flex_shrink_0()
                .border_t_1()
                .border_color(subtle_divider(theme))
                .bg(theme.muted)
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_features(tabular_nums())
                        .text_size(px(11.5))
                        .text_color(theme.muted_foreground)
                        .child(import_footer_summary(
                            selected_count,
                            total_count,
                            &target_handle,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .gap_2()
                        .child(
                            Button::new("cancel-import-dialog")
                                .label("Cancel")
                                .compact()
                                .outline()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_cancel(this, window, cx);
                                })),
                        )
                        .child(
                            Button::new("confirm-import-dialog")
                                .label(import_button_label(selected_count))
                                .compact()
                                .primary()
                                .disabled(selected_count == 0)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    on_confirm(String::new(), this, window, cx);
                                })),
                        ),
                ),
        );

    div()
        .occlude()
        .absolute()
        .inset_0()
        .bg(modal_scrim_color(is_dark))
        .flex()
        .items_center()
        .justify_center()
        .p_5()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(animate_sheet_enter("import-dialog-sheet", sheet))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_repo(name: &str, full_name: &str) -> DiscoveredRepoItem {
        DiscoveredRepoItem {
            name: name.to_string(),
            full_name: full_name.to_string(),
            description: None,
            primary_language: None,
            default_branch: "main".to_string(),
            clone_url: String::new(),
            is_private: false,
            selected: true,
            latest_version: None,
            release_notes: None,
            cached_releases: Vec::new(),
        }
    }

    fn sample_workspace(
        provider: &str,
        handle: &str,
        from_snapshot: bool,
        snapshot_path: Option<&str>,
        repos: Vec<DiscoveredRepoItem>,
    ) -> DiscoveredWorkspace {
        DiscoveredWorkspace {
            source_handle: handle.to_string(),
            display_name: Some(handle.to_string()),
            avatar_url: None,
            provider: provider.to_string(),
            bio: None,
            detected_from_data_json: from_snapshot,
            snapshot_path: snapshot_path.map(PathBuf::from),
            repositories: repos,
        }
    }

    #[test]
    fn provider_labels_cover_local_and_known_hosts() {
        assert_eq!(provider_display_label("local"), "Local");
        assert_eq!(provider_display_label("github"), "GitHub");
        assert_eq!(provider_display_label("gitlab"), "GitLab");
        assert_eq!(provider_display_label("custom"), "Custom");
        assert!(is_local_provider("Local"));
        assert!(!is_local_provider("github"));
    }

    #[test]
    fn snapshot_badge_distinguishes_nested_root_and_git_scan() {
        let nested = sample_workspace(
            "github",
            "storytold",
            true,
            Some("/work/app/.release-desk/data.json"),
            vec![],
        );
        assert_eq!(
            snapshot_badge_label(&nested),
            "Snapshot: .release-desk/data.json"
        );

        let root = sample_workspace("github", "storytold", true, Some("/work/data.json"), vec![]);
        assert_eq!(snapshot_badge_label(&root), "Snapshot: data.json");

        let git_scan = sample_workspace("local", "local", false, None, vec![]);
        assert_eq!(snapshot_badge_label(&git_scan), "Git Checkout Scan");
    }

    #[test]
    fn discovery_headline_and_footer_copy_handle_singular_plural_and_empty() {
        let empty = sample_workspace("local", "local", false, None, vec![]);
        assert_eq!(discovery_headline(&empty), "0 Git checkouts discovered");
        assert_eq!(
            import_footer_summary(0, 0, "local"),
            "No repositories discovered"
        );
        assert_eq!(import_button_label(0), "Import");

        let one_git = sample_workspace(
            "github",
            "storytold",
            false,
            None,
            vec![sample_repo("figcraft", "storytold/figcraft")],
        );
        assert_eq!(discovery_headline(&one_git), "1 Git checkout discovered");
        assert_eq!(
            import_footer_summary(1, 1, "storytold"),
            "1 of 1 selected → @storytold"
        );
        assert_eq!(import_button_label(1), "Import (1)");

        let two_snapshot = sample_workspace(
            "github",
            "storytold",
            true,
            Some("/w/data.json"),
            vec![
                sample_repo("figcraft", "storytold/figcraft"),
                sample_repo("wordcraft", "storytold/wordcraft"),
            ],
        );
        assert_eq!(
            discovery_headline(&two_snapshot),
            "2 repositories found in snapshot"
        );
        assert_eq!(
            import_footer_summary(0, 2, "storytold"),
            "Select at least one repository"
        );
        assert_eq!(
            import_footer_summary(2, 2, "storytold"),
            "2 of 2 selected → @storytold"
        );
        assert_eq!(import_button_label(2), "Import (2)");
    }

    #[test]
    fn effective_handle_trims_whitespace_and_at_prefix() {
        assert_eq!(effective_handle("  @storytold  ", "fallback"), "storytold");
        assert_eq!(effective_handle("   ", "@org"), "org");
        assert_eq!(effective_handle("", ""), "local");
    }

    #[test]
    fn repo_lookup_owner_prefers_full_name_prefix() {
        let repo = sample_repo("figcraft", "tangency-labs/figcraft");
        assert_eq!(repo_lookup_owner(&repo, "storytold"), "tangency-labs");
        let bare = sample_repo("figcraft", "figcraft");
        assert_eq!(repo_lookup_owner(&bare, "storytold"), "storytold");
    }

    #[test]
    fn dialog_height_stays_compact_and_bounded() {
        let h_empty = dialog_height_for_repos(0);
        let h_three = dialog_height_for_repos(3);
        let h_many = dialog_height_for_repos(50);
        assert!((360.0..=DIALOG_MAX_H).contains(&h_empty));
        assert!(h_three < DIALOG_MAX_H);
        assert_eq!(h_many, DIALOG_MAX_H);
    }
}
