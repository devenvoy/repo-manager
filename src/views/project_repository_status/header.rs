//! Compact Fork/Tower inspector header with smart contextual primary CTA & editor picker.

use super::types::{ExternalEditor, RepositoryAction, editor_icon};
use crate::components::avatar::repo_icon_with_provider;
use crate::components::icons::{
    check_icon, chevron_down_icon, download_icon, external_link_icon, refresh_icon,
};
use crate::components::motion_button::Button;
use crate::controllers::git_controller::GitActivity;
use crate::controllers::job_registry::RepoClonePhase;
use crate::repository_git::RepositoryStatus;
use crate::styles::theme::is_dark_theme;
use crate::workspace_sources::RepoKey;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, black, deferred, div, px, white,
};
use release_desk_git::CloneStatus;
use std::path::PathBuf;

pub(super) struct InspectorHeaderProps<'a> {
    pub key: RepoKey,
    pub name: String,
    pub owner: String,
    pub provider: String,
    pub branch: String,
    pub version_tag: Option<String>,
    pub language: Option<String>,
    pub is_private: bool,
    pub icon_path: Option<&'a std::path::Path>,
    pub browser_url: Option<String>,
    pub local_path: PathBuf,
    pub present: bool,
    pub status: Option<&'a RepositoryStatus>,
    pub clone_phase: Option<&'a RepoClonePhase>,
    pub activity: Option<GitActivity>,
    pub busy: bool,
    pub selected_editor_id: &'a str,
    pub editors: &'a [ExternalEditor],
    pub editor_menu_open: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_inspector_header<
    T: 'static,
    FCheckSelected: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FUpdate: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FClone: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FRetryClone: Fn(RepoKey, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FOpen: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FToggleEditorMenu: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FSelectEditor: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
    FOpenInEditor: Fn(PathBuf, String, &mut T, &mut Context<T>) + Copy + 'static,
    FRepositoryAction: Fn(RepoKey, RepositoryAction, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
>(
    props: InspectorHeaderProps<'_>,
    cx: &Context<T>,
    on_check_selected: FCheckSelected,
    on_update: FUpdate,
    on_clone: FClone,
    on_retry_clone: FRetryClone,
    on_open: FOpen,
    on_toggle_editor_menu: FToggleEditorMenu,
    on_select_editor: FSelectEditor,
    on_open_in_editor: FOpenInEditor,
    on_repository_action: FRepositoryAction,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };

    let can_pull = props.status.is_some_and(crate::repository_git::can_pull);
    let is_missing = props
        .status
        .and_then(|s| s.state.as_ref().ok())
        .is_some_and(|st| st.status == CloneStatus::NotCloned);
    let is_failed_clone = matches!(props.clone_phase, Some(RepoClonePhase::Failed(_)));

    let selected_editor = props
        .editors
        .iter()
        .find(|e| e.id == props.selected_editor_id)
        .or_else(|| props.editors.first());
    let editor_name = selected_editor.map_or("Editor", |e| e.name);
    let editor_id = selected_editor.map_or("finder", |e| e.id).to_string();

    // Smart contextual primary CTA right beside title
    let primary_cta = if props.activity.is_some() {
        Button::new("repo-smart-cta-busy")
            .label(match props.activity {
                Some(GitActivity::Inspecting) => "Inspecting…",
                Some(GitActivity::Pulling) => "Pulling…",
                Some(GitActivity::Checking) => "Checking…",
                None => "Working…",
            })
            .primary()
            .disabled(true)
            .into_any_element()
    } else if is_failed_clone {
        let key = props.key.clone();
        Button::new("repo-smart-cta-retry")
            .icon(refresh_icon())
            .label("Retry clone")
            .primary()
            .disabled(props.busy)
            .on_click(
                cx.listener(move |this, _, window, cx| {
                    on_retry_clone(key.clone(), this, window, cx)
                }),
            )
            .into_any_element()
    } else if can_pull {
        let key = props.key.clone();
        Button::new("repo-smart-cta-pull")
            .icon(download_icon())
            .label("Pull updates")
            .primary()
            .disabled(props.busy)
            .on_click(
                cx.listener(move |this, _, window, cx| on_update(key.clone(), this, window, cx)),
            )
            .into_any_element()
    } else if is_missing || !props.present {
        let key = props.key.clone();
        Button::new("repo-smart-cta-clone")
            .icon(download_icon())
            .label("Clone")
            .primary()
            .disabled(props.busy)
            .on_click(
                cx.listener(move |this, _, window, cx| on_clone(key.clone(), this, window, cx)),
            )
            .into_any_element()
    } else {
        let open_path = props.local_path.clone();
        let open_editor_id = editor_id.clone();
        Button::new("repo-smart-cta-open")
            .label(format!("Open in {editor_name}"))
            .primary()
            .on_click(cx.listener(move |this, _, _, cx| {
                on_open_in_editor(open_path.clone(), open_editor_id.clone(), this, cx)
            }))
            .into_any_element()
    };

    // Editor dropdown selector
    let mut editor_menu = div().relative().flex().items_center().flex_shrink_0();
    if props.present {
        editor_menu = editor_menu.child(
            div()
                .id("repo-editor-trigger")
                .h(px(28.))
                .px_2p5()
                .rounded(px(6.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .hover(|s| s.bg(cx.theme().muted))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_1p5()
                .text_size(px(11.5))
                .font_medium()
                .child(editor_name)
                .child(
                    chevron_down_icon()
                        .w(px(11.))
                        .h(px(11.))
                        .text_color(cx.theme().muted_foreground),
                )
                .on_click(cx.listener(move |this, _, _, cx| on_toggle_editor_menu(this, cx))),
        );
        if props.editor_menu_open {
            let mut menu_items = div().flex().flex_col().gap_0p5();
            for ed in props.editors {
                let is_sel = ed.id == editor_id;
                let pick_id = ed.id.to_string();
                let mut row = div()
                    .id(format!("repo-ed-{}", ed.id))
                    .cursor_pointer()
                    .px_2p5()
                    .py_1p5()
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .bg(if is_sel {
                        cx.theme().muted
                    } else {
                        cx.theme().secondary
                    })
                    .hover(|s| s.bg(cx.theme().muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_select_editor(pick_id.clone(), this, cx)
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(12.))
                            .child(editor_icon(ed.icon_kind).w(px(13.)).h(px(13.)))
                            .child(ed.name),
                    );
                if is_sel {
                    row = row.child(
                        check_icon()
                            .w(px(12.))
                            .h(px(12.))
                            .text_color(cx.theme().primary),
                    );
                }
                menu_items = menu_items.child(row);
            }
            editor_menu = editor_menu.child(
                deferred(
                    div()
                        .child(
                            div()
                                .id("repo-editor-backdrop")
                                .occlude()
                                .absolute()
                                .top(px(-1000.))
                                .left(px(-2000.))
                                .w(px(5000.))
                                .h(px(5000.))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_toggle_editor_menu(this, cx)
                                })),
                        )
                        .child(
                            div()
                                .occlude()
                                .absolute()
                                .top_full()
                                .right_0()
                                .mt_1p5()
                                .w(px(196.))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(cx.theme().border)
                                .bg(cx.theme().secondary)
                                .shadow_lg()
                                .p_1()
                                .child(menu_items),
                        ),
                )
                .priority(15),
            );
        }
    }

    let mut meta_parts = vec![props.branch];
    if let Some(ver) = props.version_tag {
        meta_parts.push(ver);
    }
    if let Some(lang) = props.language {
        meta_parts.push(lang);
    }
    meta_parts.push(
        if props.is_private {
            "Private"
        } else {
            "Public"
        }
        .to_string(),
    );

    let check_key = props.key.clone();
    let refresh_key = props.key.clone();
    let mut secondary_actions = div().flex().items_center().flex_shrink_0().gap_1p5();
    secondary_actions = secondary_actions
        .child(primary_cta)
        .child(editor_menu)
        .child(
            Button::new("repo-check-selected")
                .icon(refresh_icon())
                .outline()
                .tooltip("Check status")
                .disabled(props.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    on_check_selected(check_key.clone(), this, window, cx)
                })),
        );
    if props.present {
        secondary_actions = secondary_actions.child(
            Button::new("repo-refresh-idx-hdr")
                .label("Index")
                .ghost()
                .tooltip("Refresh Git index")
                .disabled(props.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    on_repository_action(
                        refresh_key.clone(),
                        RepositoryAction::RefreshIndex,
                        this,
                        window,
                        cx,
                    )
                })),
        );
    }
    if let Some(url) = props.browser_url {
        secondary_actions = secondary_actions.child(
            Button::new("repo-open-browser")
                .icon(external_link_icon())
                .ghost()
                .tooltip("Open on provider")
                .on_click(cx.listener(move |this, _, _, cx| on_open(url.clone(), this, cx))),
        );
    }

    div()
        .w_full()
        .px_5()
        .py(px(13.))
        .border_b_1()
        .border_color(divider)
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_3()
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .items_center()
                .flex_1()
                .min_w_0()
                .gap(px(11.))
                .child(repo_icon_with_provider(
                    &props.name,
                    38.,
                    props.icon_path,
                    Some(&props.provider),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .font_semibold()
                                        .text_color(cx.theme().foreground)
                                        .truncate()
                                        .child(props.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .truncate()
                                        .child(format!("{}/{}", props.owner, props.name)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                .child(meta_parts.join(" · ")),
                        ),
                ),
        )
        .child(secondary_actions)
}
