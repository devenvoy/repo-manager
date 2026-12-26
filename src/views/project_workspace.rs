//! Selected project workspace: delegates navigation to the sidebar tree (no triple chrome).

use crate::components::card::property_row;
use crate::components::motion_button::Button;
use crate::styles::theme::metrics;
use crate::workspace::{ProjectSection, WorkspaceProject};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, IntoElement, ParentElement as _, Styled as _, Window, div, px,
};

#[allow(clippy::too_many_arguments)]
pub fn render_project_workspace<
    T: 'static,
    FSection: Fn(ProjectSection, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FOpenProperties: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FEdit: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FDelete: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FImport: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FClearCache: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FRecreateIcons: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FToggleStaleRefresh: Fn(&mut T, &mut Context<T>) + Copy + 'static,
>(
    project: &WorkspaceProject,
    section: ProjectSection,
    _delete_confirm: bool,
    auto_refresh_stale_index: bool,
    cache_status: Option<&crate::controllers::git_controller::ProjectCacheStatus>,
    section_content: Option<AnyElement>,
    cx: &Context<T>,
    on_section: FSection,
    on_open_properties: FOpenProperties,
    on_edit: FEdit,
    on_delete: FDelete,
    on_import: FImport,
    on_clear_cache: FClearCache,
    on_recreate_icons: FRecreateIcons,
    on_toggle_stale_refresh: FToggleStaleRefresh,
) -> impl IntoElement {
    let theme = cx.theme();
    let cache_status = cache_status.filter(|status| status.project_id == project.id);
    let cache_running = cache_status.is_some_and(|status| status.running);

    match section {
        ProjectSection::Overview => {
            let discovered: usize = project.sources.iter().map(|s| s.repositories.len()).sum();
            let selected: usize = project
                .sources
                .iter()
                .flat_map(|s| &s.repositories)
                .filter(|r| r.selected)
                .count();

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .size_full()
                .px_6()
                .py_5()
                .pb_8()
                .overflow_y_scrollbar()
                .child(
                    div()
                        .w_full()
                        .max_w(px(metrics::MAX_SUMMARY_W))
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_0p5()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(18.))
                                                .font_semibold()
                                                .child(project.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(theme.muted_foreground)
                                                .child(format!(
                                                    "{} sources · {selected} of {discovered} repos tracked · {}",
                                                    project.sources.len(),
                                                    project.directory.display()
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .flex_shrink_0()
                                        .child(
                                            Button::new("overview-properties")
                                                .label("Properties…")
                                                .outline()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    on_open_properties(this, cx)
                                                })),
                                        )
                                        .child(
                                            Button::new("overview-import")
                                                .label("Scan folder…")
                                                .outline()
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    on_import(this, window, cx)
                                                })),
                                        )
                                        .child(
                                            Button::new("overview-repos")
                                                .label("Open repositories")
                                                .primary()
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    on_section(ProjectSection::Repositories, this, window, cx)
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .rounded(px(metrics::RADIUS_CARD))
                                .border_1()
                                .border_color(theme.border)
                                .bg(theme.secondary)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .px_3p5()
                                        .py_2()
                                        .border_b_1()
                                        .border_color(theme.border.opacity(0.7))
                                        .bg(theme.muted.opacity(0.5))
                                        .text_size(px(11.5))
                                        .font_semibold()
                                        .text_color(theme.muted_foreground)
                                        .child("Project Snapshot"),
                                )
                                .child(
                                    div()
                                        .px_3p5()
                                        .py_2p5()
                                        .border_b_1()
                                        .border_color(theme.border.opacity(0.65))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_4()
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_0p5()
                                                .child(div().text_size(px(12.5)).font_medium().child("Connected sources"))
                                                .child(
                                                    div()
                                                        .text_size(px(11.5))
                                                        .text_color(theme.muted_foreground)
                                                        .child(format!(
                                                            "{} profiles · {selected} of {discovered} discovered repos selected",
                                                            project.sources.len()
                                                        )),
                                                ),
                                        )
                                        .child(
                                            Button::new("overview-sources")
                                                .label(if project.sources.is_empty() {
                                                    "Add source…"
                                                } else {
                                                    "Manage"
                                                })
                                                .outline()
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    on_section(ProjectSection::Sources, this, window, cx)
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .px_3p5()
                                        .py_2p5()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_4()
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap_0p5()
                                                .child(div().text_size(px(12.5)).font_medium().child("Releases & installers"))
                                                .child(
                                                    div()
                                                        .text_size(px(11.5))
                                                        .text_color(theme.muted_foreground)
                                                        .child("Inspect published assets and download updates."),
                                                ),
                                        )
                                        .child(
                                            Button::new("overview-releases")
                                                .label("Open")
                                                .outline()
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    on_section(ProjectSection::Releases, this, window, cx)
                                                })),
                                        ),
                                ),
                        ),
                )
                .into_any_element()
        }
        ProjectSection::Sources | ProjectSection::Repositories | ProjectSection::Releases => {
            section_content
                .unwrap_or_else(|| {
                    empty_section(
                        "No content yet",
                        "Add sources and repositories to see details here.",
                        cx,
                    )
                    .into_any_element()
                })
                .into_any_element()
        }
        ProjectSection::Settings => div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .size_full()
            .px_6()
            .py_5()
            .pb_8()
            .overflow_y_scrollbar()
            .child(
                div()
                    .w_full()
                    .max_w(px(metrics::MAX_SETTINGS_W))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(div().text_size(px(18.)).font_semibold().child("Project Settings"))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.muted_foreground)
                                    .child(format!("{} · {}", project.name, project.provider.label())),
                            ),
                    )
                    .child(
                        div()
                            .rounded(px(metrics::RADIUS_CARD))
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.secondary)
                            .overflow_hidden()
                            .child(
                                div()
                                    .px_3p5()
                                    .py_2()
                                    .border_b_1()
                                    .border_color(theme.border.opacity(0.7))
                                    .bg(theme.muted.opacity(0.5))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_semibold()
                                            .text_color(theme.muted_foreground)
                                            .child("Identity & Storage"),
                                    )
                                    .child(
                                        Button::new("edit-project")
                                            .label("Edit setup…")
                                            .outline()
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                on_edit(this, window, cx)
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .px_3p5()
                                    .py_1()
                                    .child(property_row("Folder", &project.directory.display().to_string(), theme))
                                    .child(property_row("Provider", project.provider.label(), theme))
                                    .child(property_row("Account", &project.account, theme)),
                            ),
                    )
                    .child(
                        div()
                            .rounded(px(metrics::RADIUS_CARD))
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.secondary)
                            .overflow_hidden()
                            .child(
                                div()
                                    .px_3p5()
                                    .py_2()
                                    .border_b_1()
                                    .border_color(theme.border.opacity(0.7))
                                    .bg(theme.muted.opacity(0.5))
                                    .text_size(px(11.5))
                                    .font_semibold()
                                    .text_color(theme.muted_foreground)
                                    .child("Maintenance"),
                            )
                            .child(
                                div()
                                    .p_3p5()
                                    .border_b_1()
                                    .border_color(theme.border.opacity(0.65))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_4()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap_0p5()
                                            .child(div().text_size(px(12.5)).font_medium().child("Import existing repos"))
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(theme.muted_foreground)
                                                    .child("Scan project folder to import local Git checkouts."),
                                            ),
                                    )
                                    .child(
                                        Button::new("settings-import-local-repos")
                                            .label("Scan…")
                                            .outline()
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                on_import(this, window, cx)
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .p_3p5()
                                    .border_b_1()
                                    .border_color(theme.border.opacity(0.65))
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_4()
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap_0p5()
                                                    .child(div().text_size(px(12.5)).font_medium().child("Cache & icons"))
                                                    .child(
                                                        div()
                                                            .text_size(px(11.5))
                                                            .text_color(theme.muted_foreground)
                                                            .child("Clear cached artwork or regenerate repo icons."),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        Button::new("clear-project-cache")
                                                            .label(if cache_running && cache_status.is_some_and(|s| !s.recreate) {
                                                                "Clearing…"
                                                            } else {
                                                                "Clear"
                                                            })
                                                            .outline()
                                                            .disabled(cache_running)
                                                            .on_click(cx.listener(move |this, _, _, cx| on_clear_cache(this, cx))),
                                                    )
                                                    .child(
                                                        Button::new("recreate-project-icons")
                                                            .label(if cache_running && cache_status.is_some_and(|s| s.recreate) {
                                                                "Recreating…"
                                                            } else {
                                                                "Recreate"
                                                            })
                                                            .outline()
                                                            .disabled(cache_running)
                                                            .on_click(cx.listener(move |this, _, _, cx| on_recreate_icons(this, cx))),
                                                    ),
                                            ),
                                    )
                                    .when_some(cache_status, |panel, status| {
                                        let color = if status.running {
                                            theme.warning
                                        } else if status.failed {
                                            theme.danger
                                        } else {
                                            theme.success
                                        };
                                        panel.child(
                                            div()
                                                .p_2p5()
                                                .rounded(px(metrics::RADIUS_CONTROL))
                                                .border_1()
                                                .border_color(color.opacity(0.32))
                                                .bg(color.opacity(0.08))
                                                .text_size(px(11.5))
                                                .text_color(color)
                                                .child(status.detail.clone()),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .p_3p5()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_4()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap_0p5()
                                            .child(div().text_size(px(12.5)).font_medium().child("Auto-refresh stale indexes"))
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(theme.muted_foreground)
                                                    .child("Low-priority 'git update-index --refresh' every 6h."),
                                            ),
                                    )
                                    .child(
                                        Button::new("toggle-auto-refresh-stale-index")
                                            .label(if auto_refresh_stale_index { "On" } else { "Off" })
                                            .outline()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                on_toggle_stale_refresh(this, cx)
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .rounded(px(metrics::RADIUS_CARD))
                            .border_1()
                            .border_color(theme.danger.opacity(0.32))
                            .bg(theme.secondary)
                            .overflow_hidden()
                            .child(
                                div()
                                    .px_3p5()
                                    .py_2()
                                    .border_b_1()
                                    .border_color(theme.danger.opacity(0.22))
                                    .bg(theme.danger.opacity(0.06))
                                    .text_size(px(11.5))
                                    .font_semibold()
                                    .text_color(theme.danger)
                                    .child("Danger Zone"),
                            )
                            .child(
                                div()
                                    .p_3p5()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_4()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap_0p5()
                                            .child(div().text_size(px(12.5)).font_medium().child("Delete project"))
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(theme.muted_foreground)
                                                    .child("Removes from Release Desk. Files on disk stay untouched."),
                                            ),
                                    )
                                    .child(
                                        Button::new("delete-project")
                                            .label("Delete project…")
                                            .danger()
                                            .on_click(cx.listener(move |this, _, window, cx| on_delete(this, window, cx))),
                                    ),
                            ),
                    ),
            )
            .into_any_element(),
    }
}

fn empty_section<T: 'static>(title: &str, message: &str, cx: &Context<T>) -> impl IntoElement {
    div()
        .p_6()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_size(px(15.))
                .font_semibold()
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child(message.to_string()),
        )
}
