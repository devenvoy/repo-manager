//! Fixed-column compact Releases table matching `docs/redesign-app.html`.

use super::ReleaseDownloadRequest;
use crate::components::avatar::repo_icon_with_provider;
use crate::components::badge::{PillVariant, status_pill};
use crate::components::icons::download_icon;
use crate::components::motion_button::Button;
use crate::styles::motion::animate_expand_enter;
use crate::styles::theme::is_dark_theme;
use crate::workspace_releases::ReleaseViewState;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, black, div, px, white,
};
use release_desk_core::app_catalog::find_known_app;
use release_desk_store::workspace_releases::LocalAssetState;
use std::collections::HashSet;

// Fixed column widths matching docs/DESIGN.md & docs/redesign-app.html
const COL_APP_W: f32 = 196.;
const COL_LOCAL_W: f32 = 158.;
const COL_LATEST_W: f32 = 158.;
const COL_RELEASED_W: f32 = 82.;
const COL_STATUS_W: f32 = 88.;
const COL_ACTION_W: f32 = 122.;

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

fn compact_version_size(version: &str, size: Option<u64>) -> String {
    match size {
        Some(b) => format!("{version} · {}", format_bytes(Some(b))),
        None => version.to_string(),
    }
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
) -> (impl IntoElement, usize, usize) {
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

    let ReleaseViewState::Loaded {
        repositories,
        presentations,
        ..
    } = state
    else {
        return (div().into_any_element(), 0, 0);
    };

    let header = div()
        .w_full()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().muted)
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(10.5))
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(div().w(px(COL_APP_W)).flex_shrink_0().child("APP"))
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
        );

    let mut table = div()
        .w_full()
        .rounded(px(9.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(header);

    let mut matched_any = 0usize;
    let mut fetch_errors = 0usize;

    for ((repo_index, repository), presentation) in
        repositories.iter().enumerate().zip(presentations)
    {
        let Some(asset) = presentation.asset.as_ref() else {
            if repository.result.is_err() {
                fetch_errors += 1;
            }
            continue;
        };
        matched_any += 1;

        let known = find_known_app(&repository.repository);
        let title = known
            .as_ref()
            .map(|app| app.name.clone())
            .unwrap_or_else(|| repository.repository.clone());
        let latest_tag = presentation.latest_tag.as_deref().unwrap_or("—");
        let current = presentation.downloaded.as_ref();
        let up_to_date = matches!(
            presentation.local_state,
            LocalAssetState::SizeMatches | LocalAssetState::PresentSizeUnknown
        );
        let (status_text, badge_variant) = if up_to_date {
            ("Latest", PillVariant::Success)
        } else if presentation.update_available {
            ("Update", PillVariant::Warning)
        } else {
            ("Available", PillVariant::Neutral)
        };

        let provider = repository.provider.clone();
        let owner = repository.owner.clone();
        let repo = repository.repository.clone();
        let tag = latest_tag.to_string();
        let name = asset.name.clone();
        let url = asset.download_url.clone();
        let size = asset.size;
        let download_key = format!("{project_id}/{owner}/{repo}/{tag}/{name}");
        let row_key = format!("{owner}/{repo}");
        let toggle_key = row_key.clone();
        let is_downloading = downloading.contains(&download_key);
        let is_expanded = expanded.contains(&row_key)
            || (expanded.is_empty() && presentation.update_available && matched_any == 1);

        let local_summary = current
            .map(|c| compact_version_size(&c.tag, c.size))
            .unwrap_or_else(|| "—".to_string());
        let latest_summary = compact_version_size(latest_tag, asset.size);
        let released_summary = format_short_date(presentation.published_at.as_deref());

        let button_label = if is_downloading {
            if presentation.update_available {
                "Updating…"
            } else {
                "Downloading…"
            }
        } else if up_to_date {
            "Redownload"
        } else {
            "Download"
        };

        let mut action_btn = Button::new(format!("shelf-dl-{repo_index}"))
            .icon(download_icon())
            .label(button_label)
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

        let main_row = div()
            .id(format!("rel-row-{repo_index}-{extension}"))
            .cursor_pointer()
            .w_full()
            .px_3()
            .py(px(9.))
            .border_b_1()
            .border_color(divider)
            .flex()
            .items_center()
            .gap_2()
            .hover(move |s| s.bg(hover_bg))
            .on_click(
                cx.listener(move |this, _, _, cx| on_toggle_expand(toggle_key.clone(), this, cx)),
            )
            .child(
                div()
                    .w(px(COL_APP_W))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .min_w_0()
                    .child(repo_icon_with_provider(
                        &repository.repository,
                        26.,
                        presentation.icon_path.as_deref(),
                        Some(&repository.provider),
                    ))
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
                                    .text_color(cx.theme().foreground)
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
            .child(
                div()
                    .w(px(COL_LOCAL_W))
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(local_summary),
            )
            .child(
                div()
                    .w(px(COL_LATEST_W))
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .text_color(cx.theme().foreground)
                    .truncate()
                    .child(latest_summary),
            )
            .child(
                div()
                    .w(px(COL_RELEASED_W))
                    .flex_shrink_0()
                    .text_size(px(11.5))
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
                        false,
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
            let mut detail_lines = div()
                .relative()
                .w_full()
                .pl(px(47.))
                .pr_4()
                .py_2p5()
                .border_b_1()
                .border_color(divider)
                .bg(if is_dark {
                    black().opacity(0.26)
                } else {
                    cx.theme().muted
                })
                .flex()
                .flex_col()
                .gap_1()
                .text_size(px(11.))
                .text_color(cx.theme().muted_foreground)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .font_semibold()
                                .text_color(cx.theme().foreground.opacity(0.82))
                                .child("Latest:"),
                        )
                        .child(div().truncate().child(asset.name.clone())),
                );

            if let Some(current) = current {
                detail_lines = detail_lines.child(div().truncate().child(format!(
                    "Installed file: {} · {} · {}",
                    current.tag,
                    format_short_date(current.published_at.as_deref()),
                    current.name
                )));
            }
            if let Some((archived_name, archived_size)) = presentation.archived_file.as_ref() {
                let archived_tag = repository
                    .result
                    .as_ref()
                    .ok()
                    .and_then(|releases| {
                        releases
                            .iter()
                            .find(|r| r.assets.iter().any(|a| &a.name == archived_name))
                            .map(|r| r.tag_name.as_str())
                    })
                    .unwrap_or("Prev");
                detail_lines = detail_lines.child(div().truncate().child(format!(
                    "Previous: {archived_tag} · {} · {archived_name}",
                    format_bytes(Some(*archived_size))
                )));
            }

            table = table.child(animate_expand_enter(
                format!("rel-exp-{row_key}"),
                detail_lines,
            ));
        }
    }

    let _ = (
        // Keeps single helper call convenient
    );

    (table.into_any_element(), matched_any, fetch_errors)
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
                if matches!(
                    presentation.local_state,
                    LocalAssetState::SizeMatches | LocalAssetState::PresentSizeUnknown
                ) {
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
