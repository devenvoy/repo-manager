//! Compact Fork/Tower inspector header with smart contextual primary CTA & editor picker.

use super::types::{
    ActionCb, ExternalEditor, InspectorSnapshot, OpenInEditorCb, RepoActionCb, RepoKeyCb,
    RepositoryAction, StringCb, editor_icon, format_ahead_behind, is_stale_lock,
};
use crate::components::avatar::repo_icon_with_provider;
use crate::components::icons::{
    branch_icon, check_icon, chevron_down_icon, download_icon, external_link_icon, refresh_icon,
};
use crate::components::motion_button::Button;
use crate::controllers::git_controller::GitActivity;
use crate::controllers::job_registry::RepoClonePhase;
use crate::styles::theme::is_dark_theme;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, black, deferred, div, px, transparent_black, white,
};
use release_desk_git::CloneStatus;

pub(super) struct InspectorHeaderProps<'a> {
    pub repo: &'a InspectorSnapshot,
    pub busy: bool,
    pub selected_editor_id: &'a str,
    pub editors: &'a [ExternalEditor],
    pub editor_menu_open: bool,
    pub on_check_selected: RepoKeyCb,
    pub on_update: RepoKeyCb,
    pub on_clone: RepoKeyCb,
    pub on_retry_clone: RepoKeyCb,
    pub on_open: StringCb,
    pub on_toggle_editor_menu: ActionCb,
    pub on_select_editor: StringCb,
    pub on_open_in_editor: OpenInEditorCb,
    pub on_repository_action: RepoActionCb,
}

pub(super) fn render_inspector_header(
    props: InspectorHeaderProps<'_>,
    cx: &App,
) -> impl IntoElement {
    let repo = props.repo;
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let hover_bg = if is_dark {
        white().opacity(0.06)
    } else {
        black().opacity(0.05)
    };

    let is_locked = is_stale_lock(repo.status.as_ref(), &repo.stale_locks);
    let is_missing = repo
        .status
        .as_ref()
        .and_then(|s| s.state.as_ref().ok())
        .is_some_and(|st| st.status == CloneStatus::NotCloned);
    let is_failed_clone = matches!(repo.clone_phase, Some(RepoClonePhase::Failed(_)));

    let selected_editor = props
        .editors
        .iter()
        .find(|e| e.id == props.selected_editor_id)
        .or_else(|| props.editors.first());
    let editor_short = selected_editor.map_or("Editor", ExternalEditor::short_name);
    let editor_id = selected_editor.map_or("finder", |e| e.id).to_string();

    let primary_is_open = repo.activity.is_none()
        && !is_failed_clone
        && !is_locked
        && !repo.can_pull_clean
        && !is_missing
        && repo.present;

    // Smart contextual primary CTA right beside title
    let primary_cta = if repo.activity.is_some() {
        Button::new("repo-smart-cta-busy")
            .label(match repo.activity {
                Some(GitActivity::Inspecting) => "Inspecting…",
                Some(GitActivity::Pulling) => "Pulling…",
                Some(GitActivity::Checking) => "Checking…",
                None => "Working…",
            })
            .compact()
            .primary()
            .disabled(true)
            .into_any_element()
    } else if is_failed_clone {
        let key = repo.key.clone();
        let on_retry = props.on_retry_clone.clone();
        Button::new("repo-smart-cta-retry")
            .icon(refresh_icon())
            .label("Retry clone")
            .compact()
            .primary()
            .disabled(props.busy)
            .on_click(move |_, window, cx| on_retry(key.clone(), window, cx))
            .into_any_element()
    } else if is_locked {
        let key = repo.key.clone();
        let on_action = props.on_repository_action.clone();
        Button::new("repo-smart-cta-unlock")
            .label("Remove lock…")
            .compact()
            .danger()
            .disabled(props.busy)
            .on_click(move |_, window, cx| {
                on_action(key.clone(), RepositoryAction::RemoveStaleLocks, window, cx)
            })
            .into_any_element()
    } else if repo.can_pull_clean {
        let key = repo.key.clone();
        let on_update = props.on_update.clone();
        let pull_label = repo
            .behind_count
            .filter(|&n| n > 0)
            .map_or_else(|| "Pull updates".to_string(), |n| format!("Pull (↓{n})"));
        Button::new("repo-smart-cta-pull")
            .icon(download_icon())
            .label(pull_label)
            .compact()
            .primary()
            .disabled(props.busy)
            .on_click(move |_, window, cx| on_update(key.clone(), window, cx))
            .into_any_element()
    } else if is_missing || !repo.present {
        let key = repo.key.clone();
        let on_clone = props.on_clone.clone();
        Button::new("repo-smart-cta-clone")
            .icon(download_icon())
            .label("Clone")
            .compact()
            .primary()
            .disabled(props.busy)
            .on_click(move |_, window, cx| on_clone(key.clone(), window, cx))
            .into_any_element()
    } else {
        let open_path = repo.local_path.clone();
        let open_editor_id = editor_id.clone();
        let on_open_ed = props.on_open_in_editor.clone();
        Button::new("repo-smart-cta-open")
            .label(format!("Open in {editor_short}"))
            .compact()
            .primary()
            .on_click(move |_, window, cx| {
                on_open_ed(open_path.clone(), open_editor_id.clone(), window, cx)
            })
            .into_any_element()
    };

    // Compact editor picker: chevron-only when primary CTA already says "Open in <editor>"
    // to eliminate duplicated label text; shows short editor name when primary CTA is Pull/Lock/etc.
    let mut editor_menu = div().relative().flex().items_center().flex_shrink_0();
    if repo.present {
        let on_toggle = props.on_toggle_editor_menu.clone();
        let mut trigger = div()
            .id("repo-editor-trigger")
            .h(px(26.))
            .rounded(px(6.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .hover(move |s| s.bg(hover_bg))
            .cursor_pointer()
            .flex()
            .items_center()
            .gap_1()
            .text_size(px(11.5))
            .font_medium()
            .whitespace_nowrap();

        trigger = if primary_is_open {
            trigger.px(px(6.))
        } else {
            trigger.px_2().child(editor_short)
        };

        editor_menu = editor_menu.child(
            trigger
                .child(
                    chevron_down_icon()
                        .w(px(11.))
                        .h(px(11.))
                        .text_color(cx.theme().muted_foreground),
                )
                .on_click(move |_, window, cx| on_toggle(window, cx)),
        );

        if props.editor_menu_open {
            let mut menu_items = div().flex().flex_col().gap_0p5();
            for ed in props.editors {
                let is_sel = ed.id == editor_id;
                let pick_id = ed.id.to_string();
                let on_pick = props.on_select_editor.clone();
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
                        transparent_black()
                    })
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(move |_, window, cx| on_pick(pick_id.clone(), window, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .min_w_0()
                            .gap_2()
                            .text_size(px(12.))
                            .whitespace_nowrap()
                            .child(
                                editor_icon(ed.icon_kind)
                                    .w(px(13.))
                                    .h(px(13.))
                                    .flex_shrink_0(),
                            )
                            .child(ed.name),
                    );
                if is_sel {
                    row = row.child(
                        check_icon()
                            .w(px(12.))
                            .h(px(12.))
                            .flex_shrink_0()
                            .text_color(cx.theme().primary),
                    );
                }
                menu_items = menu_items.child(row);
            }
            let on_dismiss = props.on_toggle_editor_menu.clone();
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
                                .on_click(move |_, window, cx| on_dismiss(window, cx)),
                        )
                        .child(
                            div()
                                .occlude()
                                .absolute()
                                .top_full()
                                .right_0()
                                .mt_1p5()
                                .w(px(210.))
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

    let delta = format_ahead_behind(repo.ahead_count, repo.behind_count);
    let mut meta = div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap_1p5()
        .text_size(px(11.))
        .text_color(cx.theme().muted_foreground)
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .child(branch_icon().w(px(11.)).h(px(11.)))
                .child(repo.branch.clone()),
        );

    if let Some(d) = delta {
        let delta_color = if repo.ahead_count.unwrap_or(0) > 0 && repo.behind_count.unwrap_or(0) > 0
        {
            cx.theme().danger
        } else {
            cx.theme().warning
        };
        meta = meta.child("·").child(
            div()
                .font_medium()
                .text_color(delta_color)
                .flex_shrink_0()
                .child(d),
        );
    }
    if let Some(ref ver) = repo.version_tag {
        meta = meta.child("·").child(ver.clone());
    }
    if let Some(ref lang) = repo.language {
        meta = meta.child("·").child(lang.clone());
    }
    meta = meta
        .child("·")
        .child(if repo.is_private { "Private" } else { "Public" });

    let check_key = repo.key.clone();
    let on_check = props.on_check_selected.clone();
    let mut actions = div()
        .flex()
        .items_center()
        .flex_wrap()
        .flex_shrink_0()
        .gap_1p5()
        .child(primary_cta)
        .child(editor_menu)
        .child(
            Button::new("repo-check-selected")
                .icon(refresh_icon())
                .compact()
                .outline()
                .tooltip("Check status")
                .disabled(props.busy)
                .on_click(move |_, window, cx| on_check(check_key.clone(), window, cx)),
        );

    if let Some(ref url) = repo.browser_url {
        let open_url = url.clone();
        let on_open = props.on_open.clone();
        actions = actions.child(
            Button::new("repo-open-browser")
                .icon(external_link_icon())
                .compact()
                .ghost()
                .tooltip("Open on provider")
                .on_click(move |_, window, cx| on_open(open_url.clone(), window, cx)),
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
                .min_w(px(200.))
                .gap(px(11.))
                .child(repo_icon_with_provider(
                    &repo.name,
                    38.,
                    repo.icon_path.as_deref(),
                    Some(&repo.provider),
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
                                        .child(repo.name.clone()),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(11.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(repo.owner.clone()),
                                ),
                        )
                        .child(meta),
                ),
        )
        .child(actions)
}
