//! Selected project workspace: delegates navigation to the sidebar tree (no triple chrome).

pub mod overview;
pub mod settings;

use crate::workspace::{ProjectSection, WorkspaceProject};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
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
    _on_section: FSection,
    on_open_properties: FOpenProperties,
    on_edit: FEdit,
    on_delete: FDelete,
    on_import: FImport,
    on_clear_cache: FClearCache,
    on_recreate_icons: FRecreateIcons,
    on_toggle_stale_refresh: FToggleStaleRefresh,
) -> impl IntoElement {
    match section {
        ProjectSection::Overview => section_content
            .unwrap_or_else(|| overview::render_fallback_overview(project, cx).into_any_element())
            .into_any_element(),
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
        ProjectSection::Settings => settings::render_project_settings(
            project,
            auto_refresh_stale_index,
            cache_status,
            settings::ProjectSettingsActions {
                on_open_properties,
                on_edit,
                on_delete,
                on_import,
                on_clear_cache,
                on_recreate_icons,
                on_toggle_stale_refresh,
            },
            cx,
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
