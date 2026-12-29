//! `Clone Destination Review` modal sheet showing exact disk paths before cloning.

use super::super::SourceDialog;
use super::super::avatar::profile_image_sized;
use super::chrome::{
    ROW_ICON_SIZE, SHEET_W, dialog_footer_bar, dialog_sheet_shell, dialog_titlebar, modal_scrim,
    safety_banner, subtle_divider,
};
use super::model::{
    IconMap, PickerBadge, REVIEW_ROW_H, disk_layout_label, icon_cache_key, review_badge_for_ready,
    review_badge_for_skipped, review_headline, review_safety_text, review_sheet_height,
};
use crate::components::avatar::repo_icon_with_provider;
use crate::components::badge::{status_pill, tabular_nums};
use crate::components::motion_button::Button;
use crate::styles::theme::{is_dark_theme, metrics};
use crate::workspace_sources::{RepoKey, WorkspaceSource};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{AnyElement, Context, ParentElement as _, Styled as _, Window, div, px};
use release_desk_core::project::DiskLayout;
use release_desk_git::DestinationKind;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub(super) struct CloneReviewContext<'a> {
    pub(super) source_index: usize,
    pub(super) source: &'a WorkspaceSource,
    pub(super) project_directory: &'a Path,
    pub(super) disk_layout: DiskLayout,
    pub(super) destinations: &'a HashMap<RepoKey, DestinationKind>,
    pub(super) icons: &'a IconMap,
}

struct ReviewEntry<'a> {
    repo_name: &'a str,
    target_path: PathBuf,
    icon_path: Option<&'a Path>,
    badge: PickerBadge,
}

fn partition_review_entries<'a>(
    ctx: &CloneReviewContext<'a>,
) -> (Vec<ReviewEntry<'a>>, Vec<ReviewEntry<'a>>, usize) {
    let mut ready = Vec::new();
    let mut skipped = Vec::new();
    let mut empty_dir_count = 0usize;

    for repo in &ctx.source.repositories {
        if !repo.selected {
            continue;
        }
        let key = RepoKey::from_source_repo(ctx.source, repo);
        let dest_kind = ctx
            .destinations
            .get(&key)
            .unwrap_or(&DestinationKind::Missing);
        let owner = crate::repository_git::repository_owner(ctx.source, repo);
        let target_path = crate::repository_git::resolve_target_path(
            ctx.project_directory,
            ctx.disk_layout,
            owner,
            &repo.name,
        );
        let icon_path = ctx
            .icons
            .get(&icon_cache_key(&ctx.source.provider, owner, &repo.name))
            .map(PathBuf::as_path);

        if dest_kind.is_clonable() {
            let is_empty_dir = *dest_kind == DestinationKind::EmptyDir;
            if is_empty_dir {
                empty_dir_count += 1;
            }
            ready.push(ReviewEntry {
                repo_name: &repo.name,
                target_path,
                icon_path,
                badge: review_badge_for_ready(is_empty_dir),
            });
        } else {
            skipped.push(ReviewEntry {
                repo_name: &repo.name,
                target_path,
                icon_path,
                badge: review_badge_for_skipped(dest_kind),
            });
        }
    }

    (ready, skipped, empty_dir_count)
}

fn render_review_row(
    entry: &ReviewEntry<'_>,
    provider: &str,
    is_last: bool,
    theme: &Theme,
) -> impl gpui_kit::IntoElement {
    let mut path_col = div().flex().flex_col().flex_1().min_w_0().gap_0p5().child(
        div()
            .font_family(theme.mono_font_family.clone())
            .text_size(px(11.))
            .text_color(theme.muted_foreground)
            .truncate()
            .child(entry.target_path.display().to_string()),
    );
    if let Some(detail_text) = entry.badge.detail {
        path_col = path_col.child(
            div()
                .text_size(px(10.5))
                .text_color(theme.muted_foreground.opacity(0.85))
                .truncate()
                .child(detail_text),
        );
    }

    let mut row = div()
        .w_full()
        .min_h(px(REVIEW_ROW_H))
        .px_3()
        .py_2()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .max_w(px(190.))
                .min_w_0()
                .flex_shrink_0()
                .child(repo_icon_with_provider(
                    entry.repo_name,
                    ROW_ICON_SIZE,
                    entry.icon_path,
                    Some(provider),
                ))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .truncate()
                        .child(entry.repo_name.to_string()),
                ),
        )
        .child(path_col)
        .child(status_pill(
            entry.badge.label,
            entry.badge.variant,
            entry.badge.show_check,
            theme,
        ));

    if !is_last {
        row = row.border_b_1().border_color(subtle_divider(theme));
    }
    row
}

fn render_review_section(
    entries: &[ReviewEntry<'_>],
    provider: &str,
    empty_message: Option<&'static str>,
    theme: &Theme,
) -> impl gpui_kit::IntoElement {
    let mut card = div()
        .w_full()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .overflow_hidden()
        .flex()
        .flex_col();

    if entries.is_empty() {
        if let Some(msg) = empty_message {
            card = card.child(
                div()
                    .p_5()
                    .text_size(px(12.))
                    .text_color(theme.muted_foreground)
                    .child(msg),
            );
        }
        return card;
    }

    let last = entries.len().saturating_sub(1);
    for (idx, entry) in entries.iter().enumerate() {
        card = card.child(render_review_row(entry, provider, idx == last, theme));
    }
    card
}

pub(super) fn render_clone_review_dialog<T: 'static>(
    ctx: CloneReviewContext<'_>,
    cx: &Context<T>,
    on_review: impl Fn(usize, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    on_dialog: impl Fn(SourceDialog, &mut T, &mut Context<T>) + Copy + 'static,
) -> AnyElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let host_close = cx.entity().clone();
    let source_index = ctx.source_index;
    let source = ctx.source;

    let (ready_entries, skipped_entries, empty_dir_count) = partition_review_entries(&ctx);
    let ready_count = ready_entries.len();
    let skipped_count = skipped_entries.len();
    let sheet_h = review_sheet_height(ready_count, skipped_count);

    let mut scroll_body = div().flex().flex_col().gap_3().child(render_review_section(
        &ready_entries,
        &source.provider,
        Some("No new repositories are ready to clone from this selection."),
        theme,
    ));

    if skipped_count > 0 {
        scroll_body = scroll_body.child(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .font_features(tabular_nums())
                        .text_size(px(11.))
                        .font_semibold()
                        .text_color(theme.muted_foreground)
                        .child(format!("Skipped · {skipped_count} (will not be modified)")),
                )
                .child(render_review_section(
                    &skipped_entries,
                    &source.provider,
                    None,
                    theme,
                )),
        );
    }

    let sheet = dialog_sheet_shell(SHEET_W, theme.border, theme)
        .h(px(sheet_h))
        .max_h_full()
        .child(dialog_titlebar(
            "Clone Destination Review",
            theme,
            "close-clone-review",
            move |_, cx| {
                host_close.update(cx, |this, cx| on_dialog(SourceDialog::Closed, this, cx));
            },
        ))
        .child(
            div()
                .px_4()
                .pt_3()
                .pb_2p5()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap_2p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(profile_image_sized(source, 26., cx))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .font_features(tabular_nums())
                                        .text_size(px(12.5))
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .truncate()
                                        .child(review_headline(&source.handle, ready_count)),
                                )
                                .child(
                                    div()
                                        .font_family(theme.mono_font_family.clone())
                                        .text_size(px(11.))
                                        .text_color(theme.muted_foreground)
                                        .truncate()
                                        .child(format!(
                                            "{} · {}",
                                            disk_layout_label(ctx.disk_layout),
                                            ctx.project_directory.display()
                                        )),
                                ),
                        ),
                )
                .child(safety_banner(review_safety_text(empty_dir_count), theme)),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .px_4()
                .pb_3()
                .overflow_y_scrollbar()
                .child(scroll_body),
        )
        .child(
            dialog_footer_bar(theme)
                .child(
                    Button::new("back-to-repositories")
                        .label("← Back")
                        .compact()
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_dialog(SourceDialog::Select(source_index), this, cx)
                        })),
                )
                .child(
                    Button::new("clone-from-source-dialog")
                        .label(format!("Clone Selected ({ready_count})"))
                        .compact()
                        .primary()
                        .disabled(ready_count == 0)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            on_review(source_index, this, window, cx)
                        })),
                ),
        );

    modal_scrim(is_dark, "source-dialog-review", sheet)
}
