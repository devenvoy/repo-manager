//! Fixed-column expandable Releases table matching `docs/redesign-app.html`.

use super::ReleaseDownloadRequest;
use crate::components::avatar::repo_icon_with_provider;
use crate::components::badge::{PillVariant, status_pill, tabular_nums};
use crate::components::icons::{chevron_down_icon, chevron_right_icon, download_icon};
use crate::components::motion_button::Button;
use crate::styles::motion::animate_expand_enter;
use crate::styles::theme::is_dark_theme;
use crate::workspace_releases::{ReleasePresentation, ReleaseViewState, RepositoryReleases};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, black, div, px, white,
};
use release_desk_core::app_catalog::find_known_app;
use release_desk_store::workspace_releases::LocalAssetState;
use std::collections::HashSet;

// Fixed data column widths matching docs/DESIGN.md & docs/redesign-app.html.
// The App column flexes with a readable floor so right columns never clip on narrower panes.
pub(super) const COL_CHEVRON_W: f32 = 14.;
pub(super) const COL_APP_MIN_W: f32 = 164.;
pub(super) const COL_LOCAL_W: f32 = 156.;
pub(super) const COL_LATEST_W: f32 = 156.;
pub(super) const COL_RELEASED_W: f32 = 70.;
pub(super) const COL_STATUS_W: f32 = 88.;
pub(super) const COL_ACTION_W: f32 = 118.;
const ICON_SIZE: f32 = 26.;
const ICON_RADIUS: f32 = 6.;

/// Priority group for scanning 10–30 apps at a glance.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum ReleaseRowGroup {
    Updates,
    Available,
    Latest,
    Prerelease,
}

impl ReleaseRowGroup {
    fn label(self) -> &'static str {
        match self {
            Self::Updates => "UPDATES",
            Self::Available => "AVAILABLE",
            Self::Latest => "UP TO DATE",
            Self::Prerelease => "NIGHTLY / PRERELEASE",
        }
    }
}

/// Summary statistics emitted while building the Releases table.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct ReleasesSummary {
    pub matched: usize,
    pub updates: usize,
    pub mismatches: usize,
    pub available: usize,
    pub latest: usize,
    pub prereleases: usize,
    pub failed: Vec<(String, String)>,
}

impl ReleasesSummary {
    /// Compact status subtitle omitting zero counts (returns `None` when nothing matched).
    pub(super) fn subtitle(&self) -> Option<String> {
        if self.matched == 0 {
            return None;
        }
        let mut parts = Vec::with_capacity(5);
        if self.updates > 0 {
            parts.push(if self.updates == 1 {
                "1 update".to_string()
            } else {
                format!("{} updates", self.updates)
            });
        }
        if self.mismatches > 0 {
            parts.push(if self.mismatches == 1 {
                "1 mismatch".to_string()
            } else {
                format!("{} mismatches", self.mismatches)
            });
        }
        if self.available > 0 {
            parts.push(format!("{} available", self.available));
        }
        if self.latest > 0 {
            parts.push(format!("{} up to date", self.latest));
        }
        if self.prereleases > 0 {
            parts.push(format!("{} prerelease", self.prereleases));
        }
        Some(parts.join(" · "))
    }
}

pub(super) fn format_bytes(bytes: Option<u64>) -> String {
    match bytes {
        Some(b) if b >= 1_000_000_000 => format!("{:.1} GB", b as f64 / 1_000_000_000.0),
        Some(b) if b >= 1_000_000 => format!("{} MB", b / 1_000_000),
        Some(b) if b >= 1_000 => format!("{} KB", b / 1_000),
        Some(b) => format!("{b} B"),
        None => "—".to_string(),
    }
}

pub(super) fn format_short_date(raw: Option<&str>) -> String {
    match raw {
        Some(d) if d.len() >= 10 => {
            let parts: Vec<&str> = d[..10].split('-').collect();
            if parts.len() == 3 {
                let month = match parts[1] {
                    "01" => "Jan",
                    "02" => "Feb",
                    "03" => "Mar",
                    "04" => "Apr",
                    "05" => "May",
                    "06" => "Jun",
                    "07" => "Jul",
                    "08" => "Aug",
                    "09" => "Sep",
                    "10" => "Oct",
                    "11" => "Nov",
                    "12" => "Dec",
                    _ => return d[..10].to_string(),
                };
                format!("{month} {}", parts[2].trim_start_matches('0'))
            } else {
                d.to_string()
            }
        }
        Some(d) => d.to_string(),
        None => "—".to_string(),
    }
}

fn looks_like_version(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_digit() => true,
        Some('v' | 'V') => chars.next().is_some_and(|c| c.is_ascii_digit()),
        _ => false,
    }
}

fn strip_ci_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    if text.len() <= prefix.len() {
        return None;
    }
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}

fn strip_release_prefix(text: &str) -> Option<&str> {
    for prefix in ["releases/", "release/", "release-", "release_"] {
        if let Some(rest) = strip_ci_prefix(text, prefix)
            && looks_like_version(rest)
        {
            return Some(rest);
        }
    }
    None
}

/// Shorten redundant repo-prefixed release tags (e.g. `craft-anything-v0.7.0` -> `v0.7.0`)
/// while leaving non-version tags untouched. Exact raw tags remain visible in expanded rows.
pub(super) fn display_version_tag(tag: &str, repo: &str) -> String {
    let trimmed = tag.trim();
    if trimmed.is_empty() || trimmed == "—" {
        return "—".to_string();
    }

    if !repo.is_empty()
        && let Some(rest) = strip_ci_prefix(trimmed, repo)
        && let Some(after_sep) = rest.strip_prefix(['-', '_', '/', '@'])
    {
        if looks_like_version(after_sep) {
            return after_sep.to_string();
        }
        if let Some(after_release) = strip_release_prefix(after_sep) {
            return after_release.to_string();
        }
    }

    if let Some(after_release) = strip_release_prefix(trimmed) {
        return after_release.to_string();
    }

    trimmed.to_string()
}

pub(super) fn classify_row_group(presentation: &ReleasePresentation) -> ReleaseRowGroup {
    if presentation.is_prerelease {
        ReleaseRowGroup::Prerelease
    } else if matches!(
        presentation.local_state,
        LocalAssetState::SizeMatches | LocalAssetState::PresentSizeUnknown
    ) {
        ReleaseRowGroup::Latest
    } else if presentation.update_available
        || matches!(presentation.local_state, LocalAssetState::SizeDiffers)
    {
        ReleaseRowGroup::Updates
    } else {
        ReleaseRowGroup::Available
    }
}

/// Format failed repository summaries compactly (up to 3 names + `+N more`).
pub(super) fn format_failure_summary(failed: &[(String, String)]) -> String {
    if failed.is_empty() {
        return String::new();
    }
    if failed.len() == 1 {
        let (repo, err) = &failed[0];
        let trimmed = err.trim();
        return if trimmed.is_empty() {
            format!("Couldn’t check {repo}.")
        } else {
            format!("Couldn’t check {repo}: {trimmed}")
        };
    }
    let shown: Vec<&str> = failed
        .iter()
        .take(3)
        .map(|(repo, _)| repo.as_str())
        .collect();
    let remaining = failed.len().saturating_sub(shown.len());
    if remaining > 0 {
        format!(
            "Couldn’t check {} repositories: {}, +{remaining} more.",
            failed.len(),
            shown.join(", ")
        )
    } else {
        format!(
            "Couldn’t check {} repositories: {}.",
            failed.len(),
            shown.join(", ")
        )
    }
}

/// Shared column header bar reused by both the live table and loading skeletons.
pub(super) fn render_table_header(
    selected_label: &str,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    div()
        .w_full()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.muted)
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(10.5))
        .font_semibold()
        .text_color(theme.muted_foreground)
        .child(div().w(px(COL_CHEVRON_W)).flex_shrink_0())
        .child(div().flex_1().min_w(px(COL_APP_MIN_W)).child("APP"))
        .child(div().w(px(COL_LOCAL_W)).flex_shrink_0().child("LOCAL"))
        .child(
            div()
                .w(px(COL_LATEST_W))
                .flex_shrink_0()
                .child(format!("LATEST ({})", selected_label.to_uppercase())),
        )
        .child(
            div()
                .w(px(COL_RELEASED_W))
                .flex_shrink_0()
                .child("RELEASED"),
        )
        .child(div().w(px(COL_STATUS_W)).flex_shrink_0().child("STATUS"))
        .child(
            div()
                .w(px(COL_ACTION_W))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .child("ACTION"),
        )
}

fn render_version_size_cell(
    version: String,
    size: Option<u64>,
    version_color: gpui_kit::Hsla,
    muted_color: gpui_kit::Hsla,
    emphasize: bool,
) -> impl IntoElement {
    let mut cell = div()
        .flex()
        .items_center()
        .gap_1()
        .min_w_0()
        .font_features(tabular_nums())
        .text_size(px(11.5))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(version_color)
                .when(emphasize, |el| el.font_medium())
                .child(version),
        );
    if let Some(bytes) = size {
        cell = cell.child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_size(px(11.))
                .text_color(muted_color)
                .child(format!("· {}", format_bytes(Some(bytes)))),
        );
    }
    cell
}

fn render_group_divider(
    group: ReleaseRowGroup,
    count: usize,
    is_dark: bool,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let tint = match group {
        ReleaseRowGroup::Updates => theme.warning.opacity(if is_dark { 0.06 } else { 0.07 }),
        ReleaseRowGroup::Available | ReleaseRowGroup::Latest | ReleaseRowGroup::Prerelease => {
            if is_dark {
                white().opacity(0.025)
            } else {
                black().opacity(0.028)
            }
        }
    };
    let label_color = match group {
        ReleaseRowGroup::Updates => theme.warning,
        ReleaseRowGroup::Available | ReleaseRowGroup::Latest | ReleaseRowGroup::Prerelease => {
            theme.muted_foreground
        }
    };

    div()
        .w_full()
        .h(px(24.))
        .px_3()
        .border_b_1()
        .border_color(divider)
        .bg(tint)
        .flex()
        .items_center()
        .gap_1p5()
        .text_size(px(10.))
        .font_semibold()
        .font_features(tabular_nums())
        .text_color(label_color)
        .child(group.label())
        .child(
            div()
                .text_color(theme.muted_foreground)
                .child(format!("· {count}")),
        )
}

fn render_detail_line(
    label: &'static str,
    value: String,
    theme: &gpui_kit::component::Theme,
    value_color: Option<gpui_kit::Hsla>,
) -> impl IntoElement {
    div()
        .flex()
        .items_baseline()
        .gap_2()
        .min_w_0()
        .child(
            div()
                .w(px(68.))
                .flex_shrink_0()
                .text_size(px(10.5))
                .font_medium()
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(11.))
                .font_features(tabular_nums())
                .text_color(value_color.unwrap_or_else(|| theme.foreground.opacity(0.86)))
                .truncate()
                .child(value),
        )
}

fn find_archived_meta<'a>(
    repository: &'a RepositoryReleases,
    archived_name: &str,
) -> (Option<&'a str>, Option<&'a str>) {
    repository
        .result
        .as_ref()
        .ok()
        .and_then(|releases| {
            releases.iter().find_map(|release| {
                release
                    .assets
                    .iter()
                    .any(|asset| asset.name == archived_name)
                    .then_some((
                        Some(release.tag_name.as_str()),
                        release.published_at.as_deref(),
                    ))
            })
        })
        .unwrap_or((None, None))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_releases_table<T: 'static>(
    state: &ReleaseViewState,
    selected_label: &str,
    extension: &str,
    project_id: u128,
    busy: bool,
    downloading: &HashSet<String>,
    expanded: &HashSet<String>,
    cx: &Context<T>,
    on_download: impl Fn(
        String,
        String,
        String,
        String,
        String,
        String,
        Option<u64>,
        &mut T,
        &mut Window,
        &mut Context<T>,
    ) + Copy
    + 'static,
    on_toggle_expand: impl Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
) -> (impl IntoElement, ReleasesSummary) {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let hover_bg = if is_dark {
        white().opacity(0.04)
    } else {
        black().opacity(0.03)
    };
    let update_row_bg = cx
        .theme()
        .warning
        .opacity(if is_dark { 0.03 } else { 0.04 });
    let update_hover_bg = cx
        .theme()
        .warning
        .opacity(if is_dark { 0.065 } else { 0.08 });
    let expand_bg = if is_dark {
        black().opacity(0.24)
    } else {
        cx.theme().muted.opacity(0.55)
    };
    let icon_well_bg = cx
        .theme()
        .background
        .opacity(if is_dark { 0.5 } else { 0.65 });

    let ReleaseViewState::Loaded {
        repositories,
        presentations,
        ..
    } = state
    else {
        return (div().into_any_element(), ReleasesSummary::default());
    };

    let mut summary = ReleasesSummary::default();
    let mut entries = Vec::with_capacity(repositories.len());
    let mut group_counts = [0usize; 4];

    for (repo_index, (repository, presentation)) in
        repositories.iter().zip(presentations).enumerate()
    {
        let Some(asset) = presentation.asset.as_ref() else {
            if let Err(err) = &repository.result {
                summary
                    .failed
                    .push((repository.repository.clone(), err.clone()));
            }
            continue;
        };
        let group = classify_row_group(presentation);
        summary.matched += 1;
        match group {
            ReleaseRowGroup::Updates => {
                group_counts[0] += 1;
                if presentation.update_available {
                    summary.updates += 1;
                } else {
                    summary.mismatches += 1;
                }
            }
            ReleaseRowGroup::Available => {
                group_counts[1] += 1;
                summary.available += 1;
            }
            ReleaseRowGroup::Latest => {
                group_counts[2] += 1;
                summary.latest += 1;
            }
            ReleaseRowGroup::Prerelease => {
                group_counts[3] += 1;
                summary.prereleases += 1;
            }
        }
        entries.push((group, repo_index, repository, presentation, asset));
    }

    // Group Updates -> Available -> Latest while keeping stable relative order inside each group.
    entries.sort_by_key(|(group, repo_index, ..)| (*group, *repo_index));
    let distinct_groups = group_counts.iter().filter(|&&c| c > 0).count();
    let show_group_headers = distinct_groups > 1;

    let mut table = div()
        .w_full()
        .rounded(px(9.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(render_table_header(selected_label, cx.theme()));

    let total_entries = entries.len();
    let mut current_group: Option<ReleaseRowGroup> = None;

    for (position, (group, repo_index, repository, presentation, asset)) in
        entries.into_iter().enumerate()
    {
        if show_group_headers && current_group != Some(group) {
            current_group = Some(group);
            let count = match group {
                ReleaseRowGroup::Updates => group_counts[0],
                ReleaseRowGroup::Available => group_counts[1],
                ReleaseRowGroup::Latest => group_counts[2],
                ReleaseRowGroup::Prerelease => group_counts[3],
            };
            table = table.child(render_group_divider(group, count, is_dark, cx.theme()));
        }

        let known = find_known_app(&repository.repository);
        let title = known
            .as_ref()
            .map(|app| app.name.clone())
            .unwrap_or_else(|| repository.repository.clone());
        let latest_tag_raw = presentation.latest_tag.as_deref().unwrap_or("—");
        let latest_tag_display = display_version_tag(latest_tag_raw, &repository.repository);
        let current = presentation.downloaded.as_ref();
        let up_to_date = matches!(
            presentation.local_state,
            LocalAssetState::SizeMatches | LocalAssetState::PresentSizeUnknown
        );
        let size_differs = matches!(presentation.local_state, LocalAssetState::SizeDiffers);
        let is_update = presentation.update_available || size_differs;

        let (status_text, badge_variant, show_check) = if up_to_date {
            ("Latest", PillVariant::Success, true)
        } else if presentation.update_available {
            ("Update", PillVariant::Warning, false)
        } else if size_differs {
            ("Mismatch", PillVariant::Warning, false)
        } else {
            ("Available", PillVariant::Neutral, false)
        };

        let provider = repository.provider.clone();
        let owner = repository.owner.clone();
        let repo = repository.repository.clone();
        let tag = latest_tag_raw.to_string();
        let name = asset.name.clone();
        let url = asset.download_url.clone();
        let size = asset.size;
        let download_key = format!("{project_id}/{owner}/{repo}/{tag}/{name}");
        let row_key = format!("{owner}/{repo}");
        let toggle_key = row_key.clone();
        let is_downloading = downloading.contains(&download_key);
        let is_expanded = expanded.contains(&row_key);
        let is_last_entry = position + 1 == total_entries;

        let released_summary = format_short_date(presentation.published_at.as_deref());

        let button_label = if is_downloading {
            if presentation.update_available {
                "Updating…"
            } else {
                "Downloading…"
            }
        } else if up_to_date || size_differs {
            "Redownload"
        } else {
            "Download"
        };

        let mut action_btn = Button::new(format!("shelf-dl-{repo_index}"))
            .icon(download_icon())
            .label(button_label)
            .compact()
            .disabled(is_downloading || busy)
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                on_download(
                    provider.clone(),
                    owner.clone(),
                    repo.clone(),
                    tag.clone(),
                    name.clone(),
                    url.clone(),
                    size,
                    this,
                    window,
                    cx,
                );
            }));
        action_btn = if !up_to_date {
            action_btn.primary()
        } else {
            action_btn.outline()
        };

        let local_cell = if let Some(installed) = current {
            let local_tag_display = display_version_tag(&installed.tag, &repository.repository);
            render_version_size_cell(
                local_tag_display,
                installed.size,
                cx.theme().muted_foreground,
                cx.theme().muted_foreground.opacity(0.85),
                false,
            )
            .into_any_element()
        } else if size_differs {
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().warning)
                .truncate()
                .child("Size differs")
                .into_any_element()
        } else {
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().muted_foreground.opacity(0.72))
                .child("—")
                .into_any_element()
        };

        let latest_color = if up_to_date {
            cx.theme().muted_foreground
        } else {
            cx.theme().foreground
        };
        let latest_cell = render_version_size_cell(
            latest_tag_display,
            asset.size,
            latest_color,
            cx.theme().muted_foreground,
            is_update,
        );

        let chevron = if is_expanded {
            chevron_down_icon()
                .w(px(12.))
                .h(px(12.))
                .text_color(cx.theme().foreground.opacity(0.78))
        } else {
            chevron_right_icon()
                .w(px(12.))
                .h(px(12.))
                .text_color(cx.theme().muted_foreground.opacity(0.72))
        };

        let row_bg = if is_update {
            update_row_bg
        } else {
            cx.theme().secondary
        };
        let row_hover = if is_update { update_hover_bg } else { hover_bg };
        let show_row_bottom_border = is_expanded || !is_last_entry;

        let mut main_row = div()
            .id(format!("rel-row-{repo_index}-{extension}"))
            .relative()
            .cursor_pointer()
            .w_full()
            .px_3()
            .py(px(8.))
            .bg(row_bg)
            .flex()
            .items_center()
            .gap_2()
            .hover(move |s| s.bg(row_hover))
            .on_click(
                cx.listener(move |this, _, _, cx| on_toggle_expand(toggle_key.clone(), this, cx)),
            );

        if show_row_bottom_border {
            main_row = main_row.border_b_1().border_color(divider);
        }

        if is_update {
            main_row = main_row.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(2.5))
                    .bg(cx.theme().warning),
            );
        }

        main_row = main_row
            .child(
                div()
                    .w(px(COL_CHEVRON_W))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(chevron),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(COL_APP_MIN_W))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(
                        div()
                            .w(px(ICON_SIZE))
                            .h(px(ICON_SIZE))
                            .flex_shrink_0()
                            .rounded(px(ICON_RADIUS))
                            .bg(icon_well_bg)
                            .child(repo_icon_with_provider(
                                &repository.repository,
                                ICON_SIZE,
                                presentation.icon_path.as_deref(),
                                Some(&repository.provider),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_semibold()
                                    .text_color(if up_to_date {
                                        cx.theme().foreground.opacity(0.88)
                                    } else {
                                        cx.theme().foreground
                                    })
                                    .truncate()
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(repository.owner.clone()),
                            ),
                    ),
            )
            .child(div().w(px(COL_LOCAL_W)).flex_shrink_0().child(local_cell))
            .child(div().w(px(COL_LATEST_W)).flex_shrink_0().child(latest_cell))
            .child(
                div()
                    .w(px(COL_RELEASED_W))
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .font_features(tabular_nums())
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(released_summary),
            )
            .child(
                div()
                    .w(px(COL_STATUS_W))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .child(status_pill(
                        if is_downloading {
                            "Active"
                        } else {
                            status_text
                        },
                        if is_downloading {
                            PillVariant::Neutral
                        } else {
                            badge_variant
                        },
                        !is_downloading && show_check,
                        cx.theme(),
                    )),
            )
            .child(
                div()
                    .w(px(COL_ACTION_W))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .child(action_btn),
            );

        table = table.child(main_row);

        if is_expanded {
            // Align expanded details cleanly beneath the app name column.
            let detail_left_pad = 12. + COL_CHEVRON_W + 8. + ICON_SIZE + 9.;
            let mut detail_lines = div()
                .relative()
                .w_full()
                .pl(px(detail_left_pad))
                .pr_4()
                .py_2p5()
                .bg(expand_bg)
                .flex()
                .flex_col()
                .gap_1p5();

            if !is_last_entry {
                detail_lines = detail_lines.border_b_1().border_color(divider);
            }
            if is_update {
                detail_lines = detail_lines.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(2.5))
                        .bg(cx.theme().warning.opacity(0.65)),
                );
            }

            detail_lines = detail_lines
                .child(render_detail_line(
                    "Latest tag",
                    format!(
                        "{latest_tag_raw} · {} · {}",
                        format_short_date(presentation.published_at.as_deref()),
                        format_bytes(asset.size)
                    ),
                    cx.theme(),
                    None,
                ))
                .child(render_detail_line(
                    "Installer",
                    asset.name.clone(),
                    cx.theme(),
                    None,
                ));

            if size_differs {
                detail_lines = detail_lines.child(render_detail_line(
                    "Notice",
                    "Local file size differs from the published asset — redownload recommended."
                        .to_string(),
                    cx.theme(),
                    Some(cx.theme().warning),
                ));
            }

            if let Some(current) = current {
                detail_lines = detail_lines.child(render_detail_line(
                    "Installed",
                    format!(
                        "{} · {} · {} · {}",
                        current.tag,
                        format_short_date(current.published_at.as_deref()),
                        format_bytes(current.size),
                        current.name
                    ),
                    cx.theme(),
                    Some(cx.theme().muted_foreground),
                ));
            }

            if let Some((archived_name, archived_size)) = presentation.archived_file.as_ref() {
                let (archived_tag, archived_date) = find_archived_meta(repository, archived_name);
                let archived_summary = format!(
                    "{} · {} · {} · {archived_name}",
                    archived_tag.unwrap_or("Prev"),
                    format_short_date(archived_date),
                    format_bytes(Some(*archived_size))
                );
                detail_lines = detail_lines.child(render_detail_line(
                    "Previous",
                    archived_summary,
                    cx.theme(),
                    Some(cx.theme().muted_foreground),
                ));
            }

            table = table.child(animate_expand_enter(
                format!("rel-exp-{row_key}"),
                detail_lines,
            ));
        }
    }

    (table.into_any_element(), summary)
}

pub(super) fn bulk_download_requests(state: &ReleaseViewState) -> Vec<ReleaseDownloadRequest> {
    match state {
        ReleaseViewState::Loaded {
            repositories,
            presentations,
            ..
        } => repositories
            .iter()
            .zip(presentations)
            .filter_map(|(repository, presentation)| {
                // Keep nightly/prerelease builds out of bulk stable downloads.
                if presentation.is_prerelease
                    || matches!(
                        presentation.local_state,
                        LocalAssetState::SizeMatches | LocalAssetState::PresentSizeUnknown
                    )
                {
                    return None;
                }
                let asset = presentation.asset.as_ref()?;
                let tag = presentation.latest_tag.as_ref()?;
                Some((
                    repository.provider.clone(),
                    repository.owner.clone(),
                    repository.repository.clone(),
                    tag.clone(),
                    asset.name.clone(),
                    asset.download_url.clone(),
                    asset.size,
                ))
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_version_tag_strips_redundant_repo_and_release_prefixes() {
        assert_eq!(display_version_tag("v0.22.0", "wordcraft"), "v0.22.0");
        assert_eq!(
            display_version_tag("craft-anything-v0.7.0", "craft-anything"),
            "v0.7.0"
        );
        assert_eq!(display_version_tag("WordCraft_1.4.2", "wordcraft"), "1.4.2");
        assert_eq!(
            display_version_tag("lightcraft/v0.15.0-beta.1", "lightcraft"),
            "v0.15.0-beta.1"
        );
        assert_eq!(display_version_tag("app@2.3.1", "app"), "2.3.1");
        assert_eq!(
            display_version_tag("release-v3.0.0", "other-repo"),
            "v3.0.0"
        );
        assert_eq!(display_version_tag("app-release-v1.2.3", "app"), "v1.2.3");
        // Non-version tags stay untouched.
        assert_eq!(
            display_version_tag("nightly-2026-12-01", "wordcraft"),
            "nightly-2026-12-01"
        );
        assert_eq!(
            display_version_tag("wordcraft-nightly", "wordcraft"),
            "wordcraft-nightly"
        );
        assert_eq!(display_version_tag("wordcraft", "wordcraft"), "wordcraft");
        assert_eq!(display_version_tag("", "wordcraft"), "—");
    }

    #[test]
    fn format_bytes_and_short_date_cover_common_cases() {
        assert_eq!(format_bytes(None), "—");
        assert_eq!(format_bytes(Some(512)), "512 B");
        assert_eq!(format_bytes(Some(42_000)), "42 KB");
        assert_eq!(format_bytes(Some(177_000_000)), "177 MB");
        assert_eq!(format_bytes(Some(1_500_000_000)), "1.5 GB");

        assert_eq!(format_short_date(Some("2026-12-03T10:00:00Z")), "Dec 3");
        assert_eq!(format_short_date(Some("2026-01-23")), "Jan 23");
        assert_eq!(format_short_date(None), "—");
    }

    #[test]
    fn classify_row_group_orders_updates_before_available_and_latest() {
        let latest = ReleasePresentation {
            local_state: LocalAssetState::SizeMatches,
            ..Default::default()
        };
        let update = ReleasePresentation {
            local_state: LocalAssetState::Missing,
            update_available: true,
            ..Default::default()
        };
        let mismatch = ReleasePresentation {
            local_state: LocalAssetState::SizeDiffers,
            ..Default::default()
        };
        let available = ReleasePresentation {
            local_state: LocalAssetState::Missing,
            ..Default::default()
        };

        assert_eq!(classify_row_group(&update), ReleaseRowGroup::Updates);
        assert_eq!(classify_row_group(&mismatch), ReleaseRowGroup::Updates);
        assert_eq!(classify_row_group(&available), ReleaseRowGroup::Available);
        assert_eq!(classify_row_group(&latest), ReleaseRowGroup::Latest);
        assert!(ReleaseRowGroup::Updates < ReleaseRowGroup::Available);
        assert!(ReleaseRowGroup::Available < ReleaseRowGroup::Latest);
    }

    #[test]
    fn releases_summary_subtitle_omits_zero_counts() {
        assert_eq!(ReleasesSummary::default().subtitle(), None);
        let s = ReleasesSummary {
            matched: 5,
            updates: 1,
            mismatches: 0,
            available: 2,
            latest: 2,
            prereleases: 0,
            failed: Vec::new(),
        };
        assert_eq!(
            s.subtitle().as_deref(),
            Some("1 update · 2 available · 2 up to date")
        );
    }

    #[test]
    fn format_failure_summary_handles_single_and_many() {
        assert_eq!(format_failure_summary(&[]), "");
        assert_eq!(
            format_failure_summary(&[("alpha".into(), "403 rate limited".into())]),
            "Couldn’t check alpha: 403 rate limited"
        );
        assert_eq!(
            format_failure_summary(&[
                ("a".into(), "err".into()),
                ("b".into(), "err".into()),
                ("c".into(), "err".into()),
                ("d".into(), "err".into()),
            ]),
            "Couldn’t check 4 repositories: a, b, c, +1 more."
        );
    }
}
