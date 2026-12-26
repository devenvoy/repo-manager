//! Project Settings / Properties workspace view (bounded `660px` macOS grouped form).
//!
//! Pure state/feedback helpers (`cache_button_state`, `build_cache_feedback`,
//! `format_account_chip`) are kept independent from GPUI so every maintenance and
//! display edge case is unit-tested directly. Shared row, chip, feedback, and switch
//! primitives are `pub(crate)` so `project_properties_dialog` reuses one source of truth.

use crate::components::badge::tabular_nums;
use crate::components::icons::{alert_circle_icon, check_icon};
use crate::components::motion_button::{Button, focus_ring_shadow};
use crate::components::provider_icon::provider_icon;
use crate::controllers::git_controller::ProjectCacheStatus;
use crate::styles::motion::{HOVER_MS, ease_out_quint, lerp};
use crate::styles::theme::{is_dark_theme, metrics};
use crate::workspace::WorkspaceProject;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, App, ClickEvent, Context, ElementId, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, RenderOnce,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, black, div, px, white,
};
use release_desk_core::project::DiskLayout;
use std::rc::Rc;
use std::time::Duration;

const MAX_PATH_VALUE_W: f32 = 360.;
const SWITCH_W: f32 = 32.;
const SWITCH_H: f32 = 18.;
const SWITCH_THUMB_SIZE: f32 = 12.;
const SWITCH_THUMB_OFF_LEFT: f32 = 2.;
const SWITCH_THUMB_ON_LEFT: f32 = 16.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheFeedbackTone {
    Running,
    Success,
    Failure,
    BusyElsewhere,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CacheFeedbackModel {
    pub tone: CacheFeedbackTone,
    pub title: &'static str,
    pub detail: String,
    pub progress: Option<(usize, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CacheButtonState {
    pub disabled: bool,
    pub clear_loading: bool,
    pub recreate_loading: bool,
    pub clear_label: &'static str,
    pub recreate_label: &'static str,
    pub disabled_tooltip: Option<&'static str>,
}

pub(crate) fn disk_layout_label(layout: DiskLayout) -> &'static str {
    match layout {
        DiskLayout::Flat => "Flat",
        DiskLayout::Grouped => "Grouped",
    }
}

pub(crate) fn format_account_chip(provider_label: &str, account: &str) -> String {
    let trimmed = account.trim();
    if trimmed.is_empty() {
        return provider_label.to_string();
    }
    let handle = trimmed.strip_prefix('@').unwrap_or(trimmed);
    if handle.is_empty() {
        provider_label.to_string()
    } else {
        format!("{provider_label} · @{handle}")
    }
}

pub(crate) fn cache_button_state(
    project_id: u128,
    status: Option<&ProjectCacheStatus>,
) -> CacheButtonState {
    match status {
        Some(s) if s.running && s.project_id == project_id => CacheButtonState {
            disabled: true,
            clear_loading: !s.recreate,
            recreate_loading: s.recreate,
            clear_label: if s.recreate { "Clear" } else { "Clearing…" },
            recreate_label: if s.recreate {
                "Recreating…"
            } else {
                "Recreate"
            },
            disabled_tooltip: Some("Wait for the current cache operation to finish."),
        },
        Some(s) if s.running => CacheButtonState {
            disabled: true,
            clear_loading: false,
            recreate_loading: false,
            clear_label: "Clear",
            recreate_label: "Recreate",
            disabled_tooltip: Some("Another project's cache operation is currently running."),
        },
        _ => CacheButtonState {
            disabled: false,
            clear_loading: false,
            recreate_loading: false,
            clear_label: "Clear",
            recreate_label: "Recreate",
            disabled_tooltip: None,
        },
    }
}

pub(crate) fn build_cache_feedback(
    project_id: u128,
    status: Option<&ProjectCacheStatus>,
) -> Option<CacheFeedbackModel> {
    let status = status?;
    if status.project_id != project_id {
        return status.running.then(|| CacheFeedbackModel {
            tone: CacheFeedbackTone::BusyElsewhere,
            title: "Cache worker busy",
            detail: "Another project's icon or cache operation is currently running.".to_string(),
            progress: None,
        });
    }

    if status.running {
        let progress =
            (status.total > 0).then_some((status.completed.min(status.total), status.total));
        return Some(CacheFeedbackModel {
            tone: CacheFeedbackTone::Running,
            title: if status.recreate {
                "Recreating icons"
            } else {
                "Clearing cache"
            },
            detail: status.detail.clone(),
            progress,
        });
    }

    if status.failed {
        return Some(CacheFeedbackModel {
            tone: CacheFeedbackTone::Failure,
            title: "Cache action failed",
            detail: status.detail.clone(),
            progress: None,
        });
    }

    Some(CacheFeedbackModel {
        tone: CacheFeedbackTone::Success,
        title: if status.recreate {
            "Icons updated"
        } else {
            "Cache cleared"
        },
        detail: status.detail.clone(),
        progress: None,
    })
}

pub(super) struct ProjectSettingsActions<
    FOpenProperties,
    FEdit,
    FDelete,
    FImport,
    FClearCache,
    FRecreateIcons,
    FToggleStaleRefresh,
> {
    pub on_open_properties: FOpenProperties,
    pub on_edit: FEdit,
    pub on_delete: FDelete,
    pub on_import: FImport,
    pub on_clear_cache: FClearCache,
    pub on_recreate_icons: FRecreateIcons,
    pub on_toggle_stale_refresh: FToggleStaleRefresh,
}

pub(super) fn render_project_settings<
    T: 'static,
    FOpenProperties: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FEdit: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FDelete: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FImport: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FClearCache: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FRecreateIcons: Fn(&mut T, &mut Context<T>) + Copy + 'static,
    FToggleStaleRefresh: Fn(&mut T, &mut Context<T>) + Copy + 'static,
>(
    project: &WorkspaceProject,
    auto_refresh_stale_index: bool,
    cache_status: Option<&ProjectCacheStatus>,
    actions: ProjectSettingsActions<
        FOpenProperties,
        FEdit,
        FDelete,
        FImport,
        FClearCache,
        FRecreateIcons,
        FToggleStaleRefresh,
    >,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let divider = row_divider_color(is_dark);
    let header_bg = group_header_bg(is_dark, theme.muted);
    let on_open_properties = actions.on_open_properties;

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
                .max_w(px(metrics::MAX_SETTINGS_W))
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
                                .min_w_0()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_size(px(18.))
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .child("Project Properties"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(theme.muted_foreground)
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(format!(
                                            "{} · {}",
                                            project.name,
                                            project.provider.label()
                                        )),
                                ),
                        )
                        .child(
                            Button::new("settings-open-properties-dialog")
                                .label("Open dialog…")
                                .compact()
                                .tooltip("Open Project Properties in a focused modal dialog")
                                .on_click(
                                    cx.listener(move |this, _, _, cx| on_open_properties(this, cx)),
                                ),
                        ),
                )
                .child(render_identity_card(
                    project,
                    divider,
                    header_bg,
                    actions.on_edit,
                    cx,
                ))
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
                                .border_color(divider)
                                .bg(header_bg)
                                .text_size(px(11.))
                                .font_semibold()
                                .text_color(theme.muted_foreground)
                                .child("Maintenance"),
                        )
                        .child(render_maintenance_rows(
                            project.id,
                            auto_refresh_stale_index,
                            cache_status,
                            divider,
                            "settings-import-local-repos",
                            "clear-project-cache",
                            "recreate-project-icons",
                            "toggle-auto-refresh-stale-index",
                            actions.on_import,
                            actions.on_clear_cache,
                            actions.on_recreate_icons,
                            actions.on_toggle_stale_refresh,
                            cx,
                        )),
                )
                .child(render_danger_zone_card(actions.on_delete, cx)),
        )
}

fn render_identity_card<T: 'static>(
    project: &WorkspaceProject,
    divider: Hsla,
    header_bg: Hsla,
    on_edit: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);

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
                .border_color(divider)
                .bg(header_bg)
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .text_size(px(11.))
                        .font_semibold()
                        .text_color(theme.muted_foreground)
                        .child("General"),
                )
                .child(
                    Button::new("edit-project")
                        .label("Edit Provider & Folder…")
                        .compact()
                        .on_click(
                            cx.listener(move |this, _, window, cx| on_edit(this, window, cx)),
                        ),
                ),
        )
        .child(render_general_rows(
            project,
            "settings-project-folder",
            is_dark,
            divider,
            cx,
        ))
}

pub(crate) fn render_general_rows<T: 'static>(
    project: &WorkspaceProject,
    folder_id: &'static str,
    is_dark: bool,
    divider: Hsla,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let folder = project.directory.display().to_string();
    let folder_tooltip = folder.clone();
    let provider_chip_label = format_account_chip(project.provider.label(), &project.account);
    let layout = disk_layout_label(project.disk_layout);

    div()
        .flex()
        .flex_col()
        .child(identity_row(
            "Folder",
            divider,
            false,
            div()
                .id(folder_id)
                .min_w_0()
                .max_w(px(MAX_PATH_VALUE_W))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_family(theme.mono_font_family.clone())
                .text_size(px(11.))
                .text_color(theme.muted_foreground)
                .tooltip(move |window, cx| Tooltip::new(folder_tooltip.clone()).build(window, cx))
                .child(folder),
            cx,
        ))
        .child(identity_row(
            "Provider",
            divider,
            false,
            info_chip(
                is_dark,
                Some(
                    provider_icon(project.provider)
                        .w(px(12.))
                        .h(px(12.))
                        .flex_shrink_0()
                        .into_any_element(),
                ),
                provider_chip_label,
                cx,
            ),
            cx,
        ))
        .child(identity_row(
            "Disk Layout",
            divider,
            true,
            info_chip(is_dark, None, layout.to_string(), cx),
            cx,
        ))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_maintenance_rows<T: 'static>(
    project_id: u128,
    auto_refresh_stale_index: bool,
    cache_status: Option<&ProjectCacheStatus>,
    divider: Hsla,
    import_btn_id: &'static str,
    clear_btn_id: &'static str,
    recreate_btn_id: &'static str,
    switch_id: &'static str,
    on_import: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    on_clear_cache: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_recreate_icons: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    on_toggle_stale_refresh: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
    cx: &Context<T>,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let btn_state = cache_button_state(project_id, cache_status);
    let feedback = build_cache_feedback(project_id, cache_status);

    let clear_btn = Button::new(clear_btn_id)
        .label(btn_state.clear_label)
        .compact()
        .loading(btn_state.clear_loading)
        .disabled(btn_state.disabled)
        .tooltip(btn_state.disabled_tooltip.unwrap_or(
            "Clear cached artwork (.release-desk icon cache). Repositories stay untouched.",
        ))
        .on_click(cx.listener(move |this, _, _, cx| on_clear_cache(this, cx)));
    let recreate_btn = Button::new(recreate_btn_id)
        .label(btn_state.recreate_label)
        .compact()
        .loading(btn_state.recreate_loading)
        .disabled(btn_state.disabled)
        .tooltip(
            btn_state
                .disabled_tooltip
                .unwrap_or("Regenerate repository icons from local and cached metadata."),
        )
        .on_click(cx.listener(move |this, _, _, cx| on_recreate_icons(this, cx)));

    div()
        .flex()
        .flex_col()
        .child(settings_row(
            "Import existing repos",
            "Scan folder for local Git checkouts.",
            divider,
            false,
            Button::new(import_btn_id)
                .label("Scan…")
                .compact()
                .on_click(cx.listener(move |this, _, window, cx| on_import(this, window, cx))),
            cx,
        ))
        .child(
            div()
                .px_3p5()
                .py_3()
                .border_b_1()
                .border_color(divider)
                .flex()
                .flex_col()
                .gap_2p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(row_text(
                            "Cache & icons",
                            "Clear cached artwork or regenerate repo icons.",
                            cx,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_shrink_0()
                                .child(clear_btn)
                                .child(recreate_btn),
                        ),
                )
                .when_some(feedback, |panel, model| {
                    panel.child(render_cache_feedback(model, is_dark, cx))
                }),
        )
        .child(settings_row(
            "Auto-refresh stale indexes",
            "Every 6h (low priority) via git update-index --refresh.",
            divider,
            true,
            toggle_switch(
                switch_id,
                auto_refresh_stale_index,
                if auto_refresh_stale_index {
                    "Disable auto-refresh of stale Git indexes"
                } else {
                    "Enable auto-refresh of stale Git indexes"
                },
                cx.listener(move |this, _, _, cx| on_toggle_stale_refresh(this, cx)),
            ),
            cx,
        ))
}

fn render_danger_zone_card<T: 'static>(
    on_delete: impl Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);
    let border = theme.danger.opacity(if is_dark { 0.34 } else { 0.30 });
    let header_border = theme.danger.opacity(if is_dark { 0.24 } else { 0.20 });
    let header_bg = theme.danger.opacity(if is_dark { 0.08 } else { 0.06 });

    div()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(border)
        .bg(theme.secondary)
        .overflow_hidden()
        .child(
            div()
                .px_3p5()
                .py_2()
                .border_b_1()
                .border_color(header_border)
                .bg(header_bg)
                .flex()
                .items_center()
                .gap_1p5()
                .text_size(px(11.))
                .font_semibold()
                .text_color(theme.danger)
                .child(alert_circle_icon().w(px(13.)).h(px(13.)))
                .child("Danger Zone"),
        )
        .child(settings_row(
            "Delete project",
            "Removes from Release Desk. Files stay on disk.",
            header_border,
            true,
            Button::new("delete-project")
                .label("Delete…")
                .danger()
                .outline()
                .compact()
                .tooltip("Opens confirmation dialog before removing this project")
                .on_click(cx.listener(move |this, _, window, cx| on_delete(this, window, cx))),
            cx,
        ))
}

pub(crate) fn render_cache_feedback<T: 'static>(
    model: CacheFeedbackModel,
    is_dark: bool,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    let (accent, show_check, show_alert) = match model.tone {
        CacheFeedbackTone::Running => (theme.warning, false, false),
        CacheFeedbackTone::Success => (theme.success, true, false),
        CacheFeedbackTone::Failure => (theme.danger, false, true),
        CacheFeedbackTone::BusyElsewhere => (theme.muted_foreground, false, false),
    };
    let bg = match model.tone {
        CacheFeedbackTone::BusyElsewhere => inset_surface_bg(is_dark),
        _ => accent.opacity(if is_dark { 0.10 } else { 0.08 }),
    };
    let border = match model.tone {
        CacheFeedbackTone::BusyElsewhere => theme.border,
        _ => accent.opacity(if is_dark { 0.30 } else { 0.28 }),
    };
    let title_color = match model.tone {
        CacheFeedbackTone::BusyElsewhere => theme.foreground,
        _ => accent,
    };

    let mut header = div().flex().items_center().justify_between().gap_3().child(
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .text_size(px(11.5))
            .font_semibold()
            .text_color(title_color)
            .when(show_check, |el| {
                el.child(check_icon().w(px(12.)).h(px(12.)).text_color(accent))
            })
            .when(show_alert, |el| {
                el.child(alert_circle_icon().w(px(12.)).h(px(12.)).text_color(accent))
            })
            .child(model.title),
    );

    if let Some((completed, total)) = model.progress {
        header = header.child(
            div()
                .text_size(px(11.))
                .font_features(tabular_nums())
                .text_color(theme.muted_foreground)
                .child(format!("{completed} / {total}")),
        );
    }

    let mut box_el = div()
        .p_2p5()
        .rounded(px(metrics::RADIUS_CONTROL))
        .border_1()
        .border_color(border)
        .bg(bg)
        .flex()
        .flex_col()
        .gap_1p5()
        .child(header)
        .child(
            div()
                .text_size(px(11.5))
                .line_height(px(16.))
                .text_color(theme.muted_foreground)
                .child(model.detail),
        );

    if let Some((completed, total)) = model.progress {
        let ratio = (completed as f32 / total as f32).clamp(0.0, 1.0);
        box_el = box_el.child(
            div()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(inset_surface_bg(is_dark))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(accent)
                        .w(gpui_kit::relative(ratio)),
                ),
        );
    }

    box_el
}

pub(crate) fn identity_row<T: 'static>(
    label: &'static str,
    divider: Hsla,
    is_last: bool,
    value: impl IntoElement,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .px_3p5()
        .py_2p5()
        .when(!is_last, |el| el.border_b_1().border_color(divider))
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .text_size(px(12.5))
                .font_medium()
                .text_color(theme.foreground)
                .flex_shrink_0()
                .child(label),
        )
        .child(value)
}

pub(crate) fn settings_row<T: 'static>(
    title: &'static str,
    subtitle: &'static str,
    divider: Hsla,
    is_last: bool,
    control: impl IntoElement,
    cx: &Context<T>,
) -> impl IntoElement {
    div()
        .px_3p5()
        .py_3()
        .when(!is_last, |el| el.border_b_1().border_color(divider))
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(row_text(title, subtitle, cx))
        .child(div().flex_shrink_0().child(control))
}

pub(crate) fn row_text<T: 'static>(
    title: &'static str,
    subtitle: &'static str,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_0p5()
        .child(
            div()
                .text_size(px(12.5))
                .font_medium()
                .text_color(theme.foreground)
                .child(title),
        )
        .child(
            div()
                .text_size(px(11.5))
                .line_height(px(16.))
                .text_color(theme.muted_foreground)
                .child(subtitle),
        )
}

pub(crate) fn info_chip<T: 'static>(
    is_dark: bool,
    icon: Option<gpui_kit::AnyElement>,
    label: String,
    cx: &Context<T>,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .h(px(22.))
        .px_2()
        .rounded(px(metrics::RADIUS_CHIP))
        .border_1()
        .border_color(row_divider_color(is_dark))
        .bg(inset_surface_bg(is_dark))
        .flex()
        .items_center()
        .gap_1p5()
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_size(px(11.))
        .font_medium()
        .text_color(theme.foreground.opacity(0.88))
        .when_some(icon, |el, ic| el.child(ic))
        .child(label)
}

#[derive(Default)]
struct SwitchAnimState {
    toggle_seq: u64,
}

type SwitchClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub(crate) struct ToggleSwitch {
    id: &'static str,
    enabled: bool,
    tooltip: &'static str,
    on_toggle: SwitchClickHandler,
}

impl RenderOnce for ToggleSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id;
        let enabled = self.enabled;
        let tooltip_text = self.tooltip;
        let on_toggle = self.on_toggle;

        let anim_state = window.use_keyed_state(format!("switch-anim-{id}"), cx, |_, _| {
            SwitchAnimState::default()
        });
        let focus_handle = window
            .use_keyed_state(format!("switch-focus-{id}"), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let toggle_seq = anim_state.read(cx).toggle_seq;

        let theme = cx.theme();
        let is_dark = is_dark_theme(theme);
        let focus_ring = focus_ring_shadow(theme);
        let track_bg = if enabled {
            theme.primary
        } else {
            inset_surface_bg(is_dark)
        };
        let track_border = if enabled {
            theme.primary
        } else {
            theme.foreground.opacity(if is_dark { 0.24 } else { 0.22 })
        };
        let thumb_bg = if enabled {
            theme.primary_foreground
        } else {
            theme.foreground.opacity(if is_dark { 0.72 } else { 0.58 })
        };

        let to_left = if enabled {
            SWITCH_THUMB_ON_LEFT
        } else {
            SWITCH_THUMB_OFF_LEFT
        };
        let from_left = if enabled {
            SWITCH_THUMB_OFF_LEFT
        } else {
            SWITCH_THUMB_ON_LEFT
        };

        let thumb = div()
            .absolute()
            .top(px(2.))
            .left(px(to_left))
            .w(px(SWITCH_THUMB_SIZE))
            .h(px(SWITCH_THUMB_SIZE))
            .rounded_full()
            .bg(thumb_bg);
        let thumb_el = if toggle_seq > 0 {
            let anim_id: SharedString = format!("{id}-thumb-{toggle_seq}").into();
            thumb
                .with_animation(
                    ElementId::Name(anim_id),
                    Animation::new(Duration::from_millis(HOVER_MS)).with_easing(ease_out_quint),
                    move |el, t| el.left(px(lerp(from_left, to_left, t))),
                )
                .into_any_element()
        } else {
            thumb.into_any_element()
        };

        div()
            .id(id)
            .relative()
            .track_focus(&focus_handle)
            .tab_stop(true)
            .focus_visible(move |s| s.shadow(vec![focus_ring]))
            .w(px(SWITCH_W))
            .h(px(SWITCH_H))
            .rounded_full()
            .border_1()
            .border_color(track_border)
            .bg(track_bg)
            .flex_shrink_0()
            .cursor_pointer()
            .hover(|s| s.opacity(0.90))
            .tooltip(move |window, cx| Tooltip::new(tooltip_text).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                // Keep focus ring reserved for keyboard navigation (`:focus-visible`).
                window.prevent_default();
            })
            .on_click(move |event, window, cx| {
                anim_state.update(cx, |state, _| {
                    state.toggle_seq = state.toggle_seq.wrapping_add(1);
                });
                on_toggle(event, window, cx);
            })
            .child(thumb_el)
    }
}

pub(crate) fn toggle_switch(
    id: &'static str,
    enabled: bool,
    tooltip: &'static str,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> ToggleSwitch {
    ToggleSwitch {
        id,
        enabled,
        tooltip,
        on_toggle: Rc::new(on_toggle),
    }
}

pub(crate) fn row_divider_color(is_dark: bool) -> Hsla {
    if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.075)
    }
}

fn group_header_bg(is_dark: bool, muted: Hsla) -> Hsla {
    if is_dark { muted } else { muted.opacity(0.65) }
}

pub(crate) fn inset_surface_bg(is_dark: bool) -> Hsla {
    if is_dark {
        black().opacity(0.30)
    } else {
        black().opacity(0.06)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(
        project_id: u128,
        running: bool,
        recreate: bool,
        completed: usize,
        total: usize,
        failed: bool,
        detail: &str,
    ) -> ProjectCacheStatus {
        ProjectCacheStatus {
            project_id,
            running,
            recreate,
            completed,
            total,
            detail: detail.to_string(),
            failed,
        }
    }

    #[test]
    fn disk_layout_labels_match_redesign_copy() {
        assert_eq!(disk_layout_label(DiskLayout::Flat), "Flat");
        assert_eq!(disk_layout_label(DiskLayout::Grouped), "Grouped");
    }

    #[test]
    fn format_account_chip_avoids_empty_or_double_at() {
        assert_eq!(
            format_account_chip("GitHub", "devenvoy"),
            "GitHub · @devenvoy"
        );
        assert_eq!(
            format_account_chip("GitHub", "@devenvoy"),
            "GitHub · @devenvoy"
        );
        assert_eq!(format_account_chip("GitHub", "   "), "GitHub");
        assert_eq!(format_account_chip("GitHub", "@"), "GitHub");
    }

    #[test]
    fn cache_button_state_handles_idle_running_and_other_project_busy() {
        let idle = cache_button_state(1, None);
        assert!(!idle.disabled);
        assert!(!idle.clear_loading);
        assert!(!idle.recreate_loading);
        assert_eq!(idle.clear_label, "Clear");
        assert_eq!(idle.recreate_label, "Recreate");

        let clearing = status(1, true, false, 0, 0, false, "Clearing…");
        let clearing_state = cache_button_state(1, Some(&clearing));
        assert!(clearing_state.disabled);
        assert!(clearing_state.clear_loading);
        assert!(!clearing_state.recreate_loading);
        assert_eq!(clearing_state.clear_label, "Clearing…");

        let recreating = status(1, true, true, 2, 5, false, "Scanning…");
        let recreating_state = cache_button_state(1, Some(&recreating));
        assert!(recreating_state.disabled);
        assert!(!recreating_state.clear_loading);
        assert!(recreating_state.recreate_loading);
        assert_eq!(recreating_state.recreate_label, "Recreating…");

        let other_running = cache_button_state(2, Some(&recreating));
        assert!(other_running.disabled);
        assert!(!other_running.clear_loading);
        assert!(!other_running.recreate_loading);
        assert_eq!(
            other_running.disabled_tooltip,
            Some("Another project's cache operation is currently running.")
        );

        let other_finished = status(2, false, true, 5, 5, false, "Done");
        assert!(!cache_button_state(1, Some(&other_finished)).disabled);
    }

    #[test]
    fn cache_feedback_covers_running_progress_success_failure_and_other_project() {
        assert_eq!(build_cache_feedback(1, None), None);

        let running = status(1, true, true, 3, 10, false, "Scanned 3 of 10 · figcraft");
        let fb = build_cache_feedback(1, Some(&running)).unwrap();
        assert_eq!(fb.tone, CacheFeedbackTone::Running);
        assert_eq!(fb.title, "Recreating icons");
        assert_eq!(fb.progress, Some((3, 10)));

        let clamped = status(1, true, true, 12, 10, false, "Finishing");
        assert_eq!(
            build_cache_feedback(1, Some(&clamped)).unwrap().progress,
            Some((10, 10))
        );

        let ok = status(1, false, false, 0, 0, false, "Project cache cleared.");
        let ok_fb = build_cache_feedback(1, Some(&ok)).unwrap();
        assert_eq!(ok_fb.tone, CacheFeedbackTone::Success);
        assert_eq!(ok_fb.title, "Cache cleared");
        assert_eq!(ok_fb.progress, None);

        let err = status(1, false, true, 2, 2, true, "Permission denied");
        let err_fb = build_cache_feedback(1, Some(&err)).unwrap();
        assert_eq!(err_fb.tone, CacheFeedbackTone::Failure);
        assert_eq!(err_fb.title, "Cache action failed");

        let busy_elsewhere = build_cache_feedback(2, Some(&running)).unwrap();
        assert_eq!(busy_elsewhere.tone, CacheFeedbackTone::BusyElsewhere);
        assert_eq!(build_cache_feedback(2, Some(&ok)), None);
    }
}
