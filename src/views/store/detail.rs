//! Two-column App Store detail view matching `docs/redesign-app.html`.

use super::cards::{action_label, activity_indicator};
use crate::components::avatar::repo_icon_with_provider;
use crate::components::badge::{PillVariant, status_pill, tabular_nums, version_pill};
use crate::components::icons::{arrow_left_icon, chevron_left_icon, chevron_right_icon};
use crate::components::motion_button::Button;
use crate::components::{segment_item, segmented_track};
use crate::controllers::store_controller::StoreActivity;
use crate::store_catalog::StoreApp;
use crate::styles::theme::{is_dark_theme, metrics};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, Hsla, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, black, div, img, px, white,
};
use release_desk_core::app_catalog::AppActionState;
use std::path::Path;

const MAX_RELEASE_SEGMENTS: usize = 4;
const MAX_PREVIEW_THUMBS: usize = 6;
const MAX_NOTE_LINES: usize = 12;

#[derive(Debug, Eq, PartialEq)]
struct DetailCta {
    label: String,
    disabled: bool,
    primary: bool,
    loading: bool,
    unavailable_hint: bool,
}

fn detail_cta_spec(
    item: &StoreApp,
    install_tag: &str,
    state: Option<&AppActionState>,
    activity: Option<StoreActivity>,
) -> DetailCta {
    if let Some(act) = activity {
        return DetailCta {
            label: act.label(),
            disabled: true,
            primary: true,
            loading: true,
            unavailable_hint: false,
        };
    }

    let tag_suffix = (install_tag != "—").then_some(install_tag);
    match action_label(item, state) {
        "Install" => DetailCta {
            label: tag_suffix.map_or_else(|| "Install".into(), |tag| format!("Install {tag}")),
            disabled: false,
            primary: true,
            loading: false,
            unavailable_hint: false,
        },
        "Update" => DetailCta {
            label: tag_suffix.map_or_else(|| "Update".into(), |tag| format!("Update to {tag}")),
            disabled: false,
            primary: true,
            loading: false,
            unavailable_hint: false,
        },
        "Download" => DetailCta {
            label: tag_suffix.map_or_else(|| "Download".into(), |tag| format!("Download {tag}")),
            disabled: false,
            primary: true,
            loading: false,
            unavailable_hint: false,
        },
        "Unavailable" => DetailCta {
            label: "Unavailable".into(),
            disabled: true,
            primary: false,
            loading: false,
            unavailable_hint: true,
        },
        "Checking…" => DetailCta {
            label: "Checking…".into(),
            disabled: true,
            primary: false,
            loading: true,
            unavailable_hint: false,
        },
        other => DetailCta {
            label: other.to_string(),
            disabled: false,
            primary: true,
            loading: false,
            unavailable_hint: false,
        },
    }
}

fn detail_status_pill(
    item: &StoreApp,
    state: Option<&AppActionState>,
    activity: Option<StoreActivity>,
) -> Option<(&'static str, PillVariant, bool)> {
    match activity {
        Some(StoreActivity::Downloading(_)) => Some(("Downloading", PillVariant::Primary, false)),
        Some(StoreActivity::Installing) => Some(("Installing", PillVariant::Primary, false)),
        None => match state? {
            AppActionState::UpToDate { .. } => Some(("Up to date", PillVariant::Success, true)),
            AppActionState::UpdateAvailable { .. } => {
                if item.platform_asset().is_none() {
                    Some(("Unavailable", PillVariant::Neutral, false))
                } else {
                    Some(("Update available", PillVariant::Warning, false))
                }
            }
            AppActionState::Installable => {
                if item.platform_asset().is_none() {
                    Some(("Unavailable", PillVariant::Neutral, false))
                } else {
                    Some(("Available", PillVariant::Neutral, false))
                }
            }
        },
    }
}

/// Computes a bounded `(start, end)` window over `total` releases containing `active_idx`.
pub(super) fn release_window(
    total: usize,
    active_idx: usize,
    max_visible: usize,
) -> (usize, usize) {
    if total == 0 || max_visible == 0 {
        return (0, 0);
    }
    if total <= max_visible {
        return (0, total);
    }
    let clamped = active_idx.min(total - 1);
    let half = max_visible / 2;
    let start = clamped.saturating_sub(half).min(total - max_visible);
    (start, start + max_visible)
}

fn format_provider(provider: &str) -> &str {
    match provider.trim().to_ascii_lowercase().as_str() {
        "github" => "GitHub",
        "gitlab" => "GitLab",
        "gitea" => "Gitea",
        "bitbucket" => "Bitbucket",
        "azure_devops" => "Azure DevOps",
        "codeberg" => "Codeberg",
        "custom" => "Custom",
        _ => provider,
    }
}

fn installed_version(state: Option<&AppActionState>) -> Option<&str> {
    match state {
        Some(AppActionState::UpToDate { version }) => {
            let trimmed = version.trim();
            (!trimmed.is_empty()).then_some(trimmed)
        }
        Some(AppActionState::UpdateAvailable {
            installed_version, ..
        }) => {
            let trimmed = installed_version.trim();
            (!trimmed.is_empty()).then_some(trimmed)
        }
        Some(AppActionState::Installable) | None => None,
    }
}

/// Converts a screenshot filename into a readable label, returning `None` for hashes/empty stems.
pub(super) fn preview_label(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?.trim();
    if stem.is_empty() {
        return None;
    }
    if stem.len() >= 16 && stem.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }

    let raw_words: Vec<&str> = stem
        .split(['-', '_', ' '])
        .filter(|part| !part.is_empty())
        .collect();
    if raw_words.is_empty() {
        return None;
    }

    let mut start = 0;
    while start + 1 < raw_words.len() && raw_words[start].bytes().all(|b| b.is_ascii_digit()) {
        start += 1;
    }

    let formatted: Vec<String> = raw_words[start..]
        .iter()
        .map(|word| {
            let upper = word.to_ascii_uppercase();
            match upper.as_str() {
                "UI" | "UX" | "RAW" | "CAD" | "GPU" | "CPU" | "HDR" | "CLI" | "API" | "SVG"
                | "PDF" | "DMG" | "OS" | "DB" | "AI" | "3D" | "2D" => upper,
                _ => {
                    let mut chars = word.chars();
                    match chars.next() {
                        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                        None => String::new(),
                    }
                }
            }
        })
        .collect();

    (!formatted.is_empty()).then(|| formatted.join(" "))
}

pub(super) fn preview_well_bg(is_dark: bool, theme: &gpui_kit::component::Theme) -> Hsla {
    if is_dark {
        black().opacity(0.32)
    } else {
        theme.muted
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_detail<
    T: 'static,
    FAction: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FRelease: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FBack: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FPreview: Fn(usize, &mut T, &mut Context<T>) + Copy + 'static,
>(
    item: &StoreApp,
    selected_release: Option<&str>,
    state: Option<&AppActionState>,
    activity: Option<StoreActivity>,
    cx: &Context<T>,
    on_action: FAction,
    on_release: FRelease,
    on_back: FBack,
    on_preview: FPreview,
) -> impl IntoElement {
    let key = item.key.clone();
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider_color = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let well_bg = preview_well_bg(is_dark, theme);

    // Keep install CTA and metadata strictly anchored to the compatible platform release.
    let install_release = item.platform_release();
    let install_tag = install_release.map_or("—", |r| r.tag.as_str());
    let install_date = install_release
        .and_then(|r| r.published_at.as_deref())
        .map(format_date);
    let size_label = item
        .platform_asset()
        .and_then(|a| a.size)
        .map(format_size)
        .unwrap_or_else(|| "—".to_string());

    // Browsed release for the notes panel (defaults to the platform release, then latest).
    let active_idx = selected_release
        .and_then(|tag| item.releases.iter().position(|r| r.tag == tag))
        .or_else(|| {
            install_release
                .and_then(|target| item.releases.iter().position(|r| r.tag == target.tag))
        })
        .unwrap_or(0);
    let release = item.releases.get(active_idx);

    let cta = detail_cta_spec(item, install_tag, state, activity);
    let mut cta_button = Button::new("store-detail-action")
        .label(cta.label)
        .loading(cta.loading)
        .disabled(cta.disabled)
        .on_click(cx.listener(move |this, _, _, cx| on_action(key.clone(), this, cx)));
    cta_button = if cta.primary {
        cta_button.primary()
    } else {
        cta_button.outline()
    };

    let mut action_block = div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(div().flex().items_start().child(cta_button));
    if cta.unavailable_hint {
        action_block = action_block.child(
            div()
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(theme.muted_foreground)
                .child("No compatible installer for this platform."),
        );
    }

    let installed = installed_version(state);
    let mut meta_rows = Vec::new();
    meta_rows.push(("Project", item.project_name.clone(), false));
    if let Some(ver) = installed {
        meta_rows.push(("Installed", ver.to_string(), true));
    }
    let version_label = if matches!(state, Some(AppActionState::UpdateAvailable { .. })) {
        "Latest"
    } else {
        "Version"
    };
    meta_rows.push((version_label, install_tag.to_string(), true));
    if let Some(date) = install_date {
        meta_rows.push(("Released", date, true));
    }
    meta_rows.push(("Size", size_label, true));
    meta_rows.push((
        "Provider",
        format_provider(&item.provider).to_string(),
        false,
    ));

    let mut meta_card = div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .overflow_hidden()
        .flex()
        .flex_col();
    let row_count = meta_rows.len();
    for (idx, (label, value, tabular)) in meta_rows.into_iter().enumerate() {
        let border = (idx + 1 < row_count).then_some(divider_color);
        meta_card = meta_card.child(kv_row(label, &value, border, tabular, cx));
    }

    let mut identity_meta = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(
            div()
                .text_size(px(16.))
                .font_semibold()
                .text_color(theme.foreground)
                .truncate()
                .child(item.display_name()),
        )
        .child(
            div()
                .text_size(px(11.5))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(item.display_category()),
        );
    if let Some((pill_text, variant, show_check)) = detail_status_pill(item, state, activity) {
        identity_meta = identity_meta.child(
            div()
                .pt_1()
                .flex()
                .items_center()
                .child(status_pill(pill_text, variant, show_check, theme)),
        );
    }

    // Left 260px metadata & action rail
    let mut left_rail = div()
        .w(px(260.))
        .flex_shrink_0()
        .h_full()
        .border_r_1()
        .border_color(divider_color)
        .bg(theme.secondary)
        .p(px(18.))
        .flex()
        .flex_col()
        .gap_3p5()
        .overflow_y_scrollbar()
        .child(
            div().flex().items_start().child(
                Button::new("back-to-store")
                    .icon(arrow_left_icon().w(px(12.)).h(px(12.)))
                    .label("App Store")
                    .ghost()
                    .compact()
                    .on_click(cx.listener(move |this, _, _, cx| on_back(this, cx))),
            ),
        )
        .child(
            div()
                .flex()
                .items_start()
                .gap_3()
                .child(repo_icon_with_provider(
                    &item.display_name(),
                    56.,
                    item.icon_path.as_deref(),
                    Some(&item.provider),
                ))
                .child(identity_meta),
        );

    let description = item.description.trim();
    if !description.is_empty() {
        left_rail = left_rail.child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(theme.foreground.opacity(0.80))
                .child(description.to_string()),
        );
    }

    left_rail = left_rail.child(action_block);
    if activity.is_some() {
        left_rail = left_rail.child(activity_indicator(activity, cx));
    }
    left_rail = left_rail.child(meta_card);

    // Bounded version switcher (stays compact and lets users reach every release)
    let version_controls = render_version_switcher(&item.releases, active_idx, cx, on_release);

    // Preview gallery strip (16:10 framed shots inside inset wells)
    let preview_section = if item.images.is_empty() {
        div().into_any_element()
    } else {
        let total_images = item.images.len();
        let mut grid = div().flex().flex_wrap().gap(px(10.));
        for (index, path) in item.images.iter().take(MAX_PREVIEW_THUMBS).enumerate() {
            let caption = preview_label(path);
            let mut tile = div()
                .flex()
                .flex_col()
                .gap_1p5()
                .w(px(228.))
                .max_w_full()
                .child(
                    div()
                        .id(format!("store-preview-{index}"))
                        .cursor_pointer()
                        .w_full()
                        .h(px(142.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(theme.border)
                        .bg(well_bg)
                        .overflow_hidden()
                        .hover(|s| s.border_color(theme.foreground.opacity(0.28)))
                        .active(|s| s.opacity(0.92))
                        .on_click(cx.listener(move |this, _, _, cx| on_preview(index, this, cx)))
                        .child(img(path.clone()).size_full().object_fit(ObjectFit::Contain)),
                );
            if let Some(label) = caption {
                tile = tile.child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(label),
                );
            }
            grid = grid.child(tile);
        }

        let mut header = div().flex().items_center().justify_between().gap_2().child(
            div()
                .text_size(px(12.))
                .font_semibold()
                .text_color(theme.muted_foreground)
                .child("Previews"),
        );
        if total_images > MAX_PREVIEW_THUMBS {
            header = header.child(
                div()
                    .text_size(px(11.))
                    .font_features(tabular_nums())
                    .text_color(theme.muted_foreground)
                    .child(format!("Showing {MAX_PREVIEW_THUMBS} of {total_images}")),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(header)
            .child(grid)
            .into_any_element()
    };

    // Release notes panel
    let mut notes_card = div()
        .w_full()
        .p_4()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .flex()
        .flex_col()
        .gap_2p5();

    if let Some(rel) = release {
        let mut title_group = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_2()
            .min_w_0()
            .child(
                div()
                    .text_size(px(13.))
                    .font_semibold()
                    .font_features(tabular_nums())
                    .text_color(theme.foreground)
                    .child(format!("What's new in {}", rel.tag)),
            );

        if installed.is_some_and(|ver| ver == rel.tag) {
            title_group =
                title_group.child(status_pill("Installed", PillVariant::Success, true, theme));
        } else if install_release.is_some_and(|target| target.tag == rel.tag)
            && matches!(state, Some(AppActionState::UpdateAvailable { .. }))
        {
            title_group = title_group.child(status_pill(
                "Update target",
                PillVariant::Warning,
                false,
                theme,
            ));
        } else if install_release.is_some_and(|target| target.tag != rel.tag) {
            title_group = title_group.child(status_pill(
                "Older notes",
                PillVariant::Neutral,
                false,
                theme,
            ));
        }

        let mut notes_header = div()
            .flex()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap_2()
            .child(title_group);
        if let Some(date) = rel.published_at.as_deref().map(format_date) {
            notes_header = notes_header.child(
                div()
                    .text_size(px(11.))
                    .font_features(tabular_nums())
                    .text_color(theme.muted_foreground)
                    .flex_shrink_0()
                    .child(date),
            );
        }
        notes_card = notes_card.child(notes_header);

        let (lines, total_lines) = clean_note_lines(&rel.notes);
        if lines.is_empty() {
            notes_card = notes_card.child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.muted_foreground)
                    .child("No release notes provided."),
            );
        } else {
            let mut list = div().flex().flex_col().gap_1p5();
            for line in lines {
                list = list.child(
                    div()
                        .flex()
                        .items_start()
                        .gap_2()
                        .text_size(px(12.5))
                        .line_height(px(18.))
                        .text_color(theme.foreground.opacity(0.84))
                        .child(
                            div()
                                .mt(px(7.))
                                .w(px(4.))
                                .h(px(4.))
                                .rounded_full()
                                .flex_shrink_0()
                                .bg(theme.muted_foreground),
                        )
                        .child(div().flex_1().min_w_0().child(line)),
                );
            }
            notes_card = notes_card.child(list);
            if total_lines > MAX_NOTE_LINES {
                notes_card = notes_card.child(
                    div()
                        .pt_1()
                        .text_size(px(11.))
                        .font_features(tabular_nums())
                        .text_color(theme.muted_foreground)
                        .child(format!(
                            "Showing {MAX_NOTE_LINES} of {total_lines} highlights."
                        )),
                );
            }
        }
    } else {
        notes_card = notes_card.child(
            div()
                .text_size(px(12.5))
                .text_color(theme.muted_foreground)
                .child("No releases available."),
        );
    }

    let mut notes_section_header = div()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_2()
        .child(
            div()
                .text_size(px(13.5))
                .font_semibold()
                .text_color(theme.foreground)
                .child("Release Notes"),
        );
    if let Some(controls) = version_controls {
        notes_section_header = notes_section_header.child(controls);
    }

    let right_pane = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scrollbar()
        .px(px(22.))
        .py(px(18.))
        .pb_10()
        .child(
            div()
                .w_full()
                .max_w(px(720.))
                .flex()
                .flex_col()
                .gap_4()
                .child(preview_section)
                .child(notes_section_header)
                .child(notes_card),
        );

    div()
        .flex()
        .size_full()
        .min_h_0()
        .overflow_hidden()
        .child(left_rail)
        .child(right_pane)
}

fn render_version_switcher<
    T: 'static,
    FRelease: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
>(
    releases: &[crate::store_catalog::StoreRelease],
    active_idx: usize,
    cx: &Context<T>,
    on_release: FRelease,
) -> Option<gpui_kit::AnyElement> {
    let total = releases.len();
    if total == 0 {
        return None;
    }
    if total == 1 {
        return Some(version_pill(&releases[0].tag, cx.theme()).into_any_element());
    }

    let (start, end) = release_window(total, active_idx, MAX_RELEASE_SEGMENTS);
    let mut track = segmented_track(cx).font_features(tabular_nums());
    for (idx, entry) in releases[start..end].iter().enumerate() {
        let tag = entry.tag.clone();
        let active = start + idx == active_idx;
        track = track.child(segment_item(
            format!("release-{tag}"),
            tag.clone(),
            active,
            cx,
            cx.listener(move |this, _, _, cx| on_release(tag.clone(), this, cx)),
        ));
    }

    if total <= MAX_RELEASE_SEGMENTS {
        return Some(track.into_any_element());
    }

    let newer_tag = (active_idx > 0).then(|| releases[active_idx - 1].tag.clone());
    let older_tag = (active_idx + 1 < total).then(|| releases[active_idx + 1].tag.clone());
    let can_newer = newer_tag.is_some();
    let can_older = older_tag.is_some();

    let newer_btn = Button::new("release-newer")
        .icon(chevron_left_icon().w(px(12.)).h(px(12.)))
        .outline()
        .compact()
        .disabled(!can_newer)
        .tooltip("Newer release")
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(tag) = newer_tag.clone() {
                on_release(tag, this, cx);
            }
        }));
    let older_btn = Button::new("release-older")
        .icon(chevron_right_icon().w(px(12.)).h(px(12.)))
        .outline()
        .compact()
        .disabled(!can_older)
        .tooltip("Older release")
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(tag) = older_tag.clone() {
                on_release(tag, this, cx);
            }
        }));

    Some(
        div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_1p5()
            .max_w_full()
            .child(
                div()
                    .text_size(px(11.))
                    .font_features(tabular_nums())
                    .text_color(cx.theme().muted_foreground)
                    .mr_0p5()
                    .child(format!("{}/{total}", active_idx + 1)),
            )
            .child(newer_btn)
            .child(track)
            .child(older_btn)
            .into_any_element(),
    )
}

fn kv_row<T: 'static>(
    label: &str,
    value: &str,
    border: Option<Hsla>,
    tabular: bool,
    cx: &Context<T>,
) -> impl IntoElement {
    let mut row = div()
        .px_3()
        .py_2()
        .flex()
        .items_center()
        .justify_between()
        .gap_3();
    if let Some(color) = border {
        row = row.border_b_1().border_color(color);
    }

    let mut val = div()
        .min_w_0()
        .text_size(px(11.5))
        .text_color(cx.theme().foreground)
        .truncate();
    if tabular {
        val = val.font_features(tabular_nums());
    }

    row.child(
        div()
            .flex_shrink_0()
            .text_size(px(11.))
            .text_color(cx.theme().muted_foreground)
            .child(label.to_string()),
    )
    .child(val.child(value.to_string()))
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1_000_000_000.0)
    } else if bytes >= 1_000_000 {
        format!("{} MB", bytes / 1_000_000)
    } else if bytes >= 1_000 {
        format!("{} KB", bytes / 1_000)
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn format_date(value: &str) -> String {
    let mut parts = value.get(..10).unwrap_or(value).split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return value.to_string();
    };
    if year.len() != 4
        || !year.bytes().all(|b| b.is_ascii_digit())
        || day.len() != 2
        || !day.bytes().all(|b| b.is_ascii_digit())
        || day == "00"
    {
        return value.to_string();
    }
    let month = match month {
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
        _ => return value.to_string(),
    };
    format!("{month} {}, {year}", day.trim_start_matches('0'))
}

fn strip_markdown_links(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find(']') else {
            out.push('[');
            rest = after_open;
            continue;
        };
        let label = &after_open[..close];
        let after_close = &after_open[close + 1..];
        if let Some(url_rest) = after_close.strip_prefix('(')
            && let Some(paren_end) = url_rest.find(')')
            && (url_rest[..paren_end].starts_with("http://")
                || url_rest[..paren_end].starts_with("https://"))
        {
            if !(label.starts_with('#') && label[1..].bytes().all(|b| b.is_ascii_digit())) {
                out.push_str(label);
            }
            rest = &url_rest[paren_end + 1..];
            continue;
        }
        out.push('[');
        out.push_str(label);
        out.push(']');
        rest = after_close;
    }
    out.push_str(rest);
    out
}

fn strip_checkbox_prefix(input: &str) -> &str {
    input
        .strip_prefix("[x] ")
        .or_else(|| input.strip_prefix("[X] "))
        .or_else(|| input.strip_prefix("[ ] "))
        .unwrap_or(input)
}

fn is_ci_or_markdown_noise(cleaned: &str, lower: &str) -> bool {
    cleaned.is_empty()
        || cleaned.starts_with("https://")
        || cleaned.starts_with("http://")
        || cleaned.starts_with("<!--")
        || cleaned.starts_with('|')
        || cleaned
            .bytes()
            .all(|b| matches!(b, b'-' | b'*' | b'_' | b'='))
        || lower.starts_with("full changelog")
        || lower == "what's changed"
        || lower == "new contributors"
        || lower == "changelog"
        || lower == "checksums"
        || lower == "assets"
        || lower.starts_with("sha256")
        || lower.starts_with("community batch")
        || lower.contains("made their first contribution")
        || lower.contains(" test")
        || lower.contains("runtime limit")
        || [
            "ci:",
            "ci(",
            "chore:",
            "chore(",
            "build:",
            "build(",
            "test:",
            "test(",
            "docs:",
            "docs(",
            "refactor:",
            "refactor(",
            "style:",
            "style(",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn clean_note_lines(raw: &str) -> (Vec<String>, usize) {
    let all: Vec<String> = raw
        .lines()
        .filter_map(|line| {
            let trimmed = line
                .trim()
                .trim_start_matches(['#', '>'])
                .trim()
                .trim_start_matches(['*', '-', '•'])
                .trim();
            let trimmed = strip_checkbox_prefix(trimmed).trim();
            let cleaned = strip_markdown_links(trimmed)
                .replace("**", "")
                .replace("__", "")
                .replace('`', "");
            let cleaned = cleaned
                .split(" in https://")
                .next()
                .unwrap_or(&cleaned)
                .trim();
            let lower = cleaned.to_ascii_lowercase();
            if is_ci_or_markdown_noise(cleaned, &lower) {
                None
            } else {
                let cleaned = cleaned.split(" by @").next().unwrap_or(cleaned).trim();
                let cleaned = cleaned
                    .trim_end_matches(|ch: char| ch.is_whitespace() || ch == '.')
                    .trim();
                let cleaned = cleaned.rsplit_once(" (#").map_or(cleaned, |(text, _)| text);
                let cleaned = cleaned
                    .trim_end_matches(" ()")
                    .trim_end_matches(|ch: char| ch.is_whitespace() || ch == '.')
                    .trim();
                let cleaned = cleaned
                    .split_once(": ")
                    .filter(|(prefix, _)| {
                        let prefix = prefix.to_ascii_lowercase();
                        prefix.starts_with("fix")
                            || prefix.starts_with("feat")
                            || prefix.starts_with("perf")
                            || prefix.starts_with("m7")
                    })
                    .map_or(cleaned, |(_, text)| text);
                if cleaned.is_empty() {
                    None
                } else {
                    let mut chars = cleaned.chars();
                    let first = chars.next()?;
                    Some(format!("{}{}", first.to_uppercase(), chars.as_str()))
                }
            }
        })
        .collect();
    let total = all.len();
    (all.into_iter().take(MAX_NOTE_LINES).collect(), total)
}

#[cfg(test)]
pub(super) fn note_lines(raw: &str) -> Vec<String> {
    clean_note_lines(raw).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store_catalog::{StoreAsset, StoreRelease};
    use std::path::PathBuf;

    fn app_with_asset(has_asset: bool) -> StoreApp {
        let ext = match std::env::consts::OS {
            "macos" => "dmg",
            "windows" => "exe",
            _ => "AppImage",
        };
        let assets = if has_asset {
            vec![StoreAsset {
                name: format!("sample.{ext}"),
                download_url: format!(
                    "https://github.com/owner/sample/releases/download/v2.0.0/sample.{ext}"
                ),
                size: Some(12_000_000),
                platform: std::env::consts::OS.into(),
                architecture: None,
                local_path: None,
            }]
        } else {
            Vec::new()
        };
        StoreApp {
            key: "1:github:owner/sample".into(),
            project_id: 1,
            project_name: "Project".into(),
            project_directory: PathBuf::from("/tmp"),
            provider: "github".into(),
            owner: "owner".into(),
            repository: "sample".into(),
            name: "Sample".into(),
            description: "Desc".into(),
            category: "Design".into(),
            icon_path: None,
            images: Vec::new(),
            bundle_name: "sample.app".into(),
            releases: vec![StoreRelease {
                tag: "v2.0.0".into(),
                notes: String::new(),
                published_at: None,
                assets,
            }],
            show_in_store: None,
        }
    }

    #[test]
    fn detail_cta_and_status_pill_reflect_action_states_accurately() {
        let available = app_with_asset(true);
        let unavailable = app_with_asset(false);
        let update = AppActionState::UpdateAvailable {
            installed_version: "v1.0.0".into(),
            latest_version: "v2.0.0".into(),
        };
        let up_to_date = AppActionState::UpToDate {
            version: "v2.0.0".into(),
        };

        assert_eq!(
            detail_cta_spec(&available, "v2.0.0", None, None),
            DetailCta {
                label: "Checking…".into(),
                disabled: true,
                primary: false,
                loading: true,
                unavailable_hint: false,
            }
        );
        assert_eq!(
            detail_cta_spec(
                &available,
                "v2.0.0",
                Some(&AppActionState::Installable),
                None
            )
            .label,
            if cfg!(target_os = "macos") {
                "Install v2.0.0"
            } else {
                "Download v2.0.0"
            }
        );
        assert_eq!(
            detail_cta_spec(&available, "v2.0.0", Some(&update), None).label,
            if cfg!(target_os = "macos") {
                "Update to v2.0.0"
            } else {
                "Download v2.0.0"
            }
        );
        assert_eq!(
            detail_cta_spec(&available, "v2.0.0", Some(&up_to_date), None),
            DetailCta {
                label: "Open".into(),
                disabled: false,
                primary: true,
                loading: false,
                unavailable_hint: false,
            }
        );
        assert_eq!(
            detail_cta_spec(
                &available,
                "v2.0.0",
                Some(&AppActionState::Installable),
                Some(StoreActivity::Downloading(Some(42)))
            ),
            DetailCta {
                label: "Downloading 42%".into(),
                disabled: true,
                primary: true,
                loading: true,
                unavailable_hint: false,
            }
        );
        assert_eq!(
            detail_cta_spec(&unavailable, "—", Some(&AppActionState::Installable), None),
            DetailCta {
                label: "Unavailable".into(),
                disabled: true,
                primary: false,
                loading: false,
                unavailable_hint: true,
            }
        );

        assert_eq!(
            detail_status_pill(&available, Some(&update), None),
            Some(("Update available", PillVariant::Warning, false))
        );
        assert_eq!(
            detail_status_pill(&available, Some(&up_to_date), None),
            Some(("Up to date", PillVariant::Success, true))
        );
        assert_eq!(
            detail_status_pill(&unavailable, Some(&AppActionState::Installable), None),
            Some(("Unavailable", PillVariant::Neutral, false))
        );
    }

    #[test]
    fn provider_and_installed_version_format_cleanly() {
        assert_eq!(format_provider("github"), "GitHub");
        assert_eq!(format_provider("azure_devops"), "Azure DevOps");
        assert_eq!(format_provider("selfhosted"), "selfhosted");
        assert_eq!(
            installed_version(Some(&AppActionState::UpToDate {
                version: "v1.2.3".into()
            })),
            Some("v1.2.3")
        );
        assert_eq!(installed_version(Some(&AppActionState::Installable)), None);
    }
}
