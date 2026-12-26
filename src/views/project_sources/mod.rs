//! Source profiles and repository selection dialogs.

mod avatar;
mod dialogs;

use avatar::{profile_image_with_theme, provider_choice, provider_plate_chip};
use dialogs::render_source_dialog;

use crate::components::badge::tabular_nums;
use crate::components::icons::{
    external_link_icon, folder_icon, plus_icon, refresh_icon, trash_icon,
};
use crate::components::motion_button::{Button, focus_ring_shadow};
use crate::components::toggle_button;
use crate::styles::metrics;
use crate::styles::theme::{icon_ring_color, is_dark_theme};
use crate::workspace_sources::{RepoKey, RepositoryListMode, SourceRepository, WorkspaceSource};
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{
    AnyElement, App, BoxShadow, Context, ElementId, Entity, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, RenderOnce, StatefulInteractiveElement as _, Styled as _,
    Window, black, div, point, px, white,
};
use release_desk_application::use_case::profile_ingestion::RepoClonePlan;
use release_desk_core::project::DiskLayout;
use release_desk_git::DestinationKind;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

const GRID_CARD_W: f32 = 380.;
const LIST_AVATAR_SIZE: f32 = 34.;
const GRID_AVATAR_SIZE: f32 = 40.;
const LIST_PROGRESS_W: f32 = 136.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceDialog {
    #[default]
    Closed,
    Add,
    Select(usize),
    Review(usize),
    ConfirmDelete(usize),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceFilter {
    #[default]
    All,
    Selected,
    Unselected,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SourcesLayout {
    #[default]
    List,
    Grid,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SourceStats {
    selected: usize,
    accessible: usize,
    pct: u32,
    fill_ratio: f32,
}

fn source_stats(source: &WorkspaceSource) -> SourceStats {
    let accessible = source.repositories.len();
    let selected = source.repositories.iter().filter(|r| r.selected).count();
    let (pct, fill_ratio) = if accessible > 0 {
        let ratio = (selected as f32 / accessible as f32).clamp(0.0, 1.0);
        ((ratio * 100.0).round() as u32, ratio)
    } else {
        (0, 0.0)
    };
    SourceStats {
        selected,
        accessible,
        pct,
        fill_ratio,
    }
}

fn source_summary_subtitle(sources: &[WorkspaceSource]) -> String {
    let count = sources.len();
    let selected: usize = sources
        .iter()
        .flat_map(|s| &s.repositories)
        .filter(|r| r.selected)
        .count();
    let accessible: usize = sources.iter().map(|s| s.repositories.len()).sum();
    let profile_word = if count == 1 { "profile" } else { "profiles" };
    if accessible == 0 {
        format!("{count} connected {profile_word}")
    } else {
        format!("{count} {profile_word} · {selected} / {accessible} tracked")
    }
}

fn provider_label(provider: &str) -> &'static str {
    if provider.eq_ignore_ascii_case("local") {
        return "Local";
    }
    if provider.eq_ignore_ascii_case("custom") {
        return "Custom";
    }
    provider_choice(provider).label()
}

fn profile_url_for_source(source: &WorkspaceSource) -> String {
    match source.provider.as_str() {
        "github" => format!("https://github.com/{}", source.handle),
        "gitlab" => format!("https://gitlab.com/{}", source.handle),
        "bitbucket" => format!("https://bitbucket.org/{}", source.handle),
        "gitea" => format!("https://gitea.com/{}", source.handle),
        "codeberg" => format!("https://codeberg.org/{}", source.handle),
        "azure_devops" => format!("https://dev.azure.com/{}", source.handle),
        "forgejo" | "custom" => source
            .repositories
            .first()
            .and_then(|repo| url::Url::parse(&repo.clone_url).ok())
            .map(|url| format!("{}/{}", url.origin().ascii_serialization(), source.handle))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn display_name_for_source(source: &WorkspaceSource) -> String {
    source
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&source.handle)
        .to_string()
}

fn bio_for_source(source: &WorkspaceSource) -> String {
    source
        .bio
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if source.provider.eq_ignore_ascii_case("local") {
                "Local folder repositories.".to_string()
            } else {
                format!("Connected {} profile.", provider_label(&source.provider))
            }
        })
}

pub(super) fn matches_repository(
    repo: &SourceRepository,
    query: &str,
    filter: SourceFilter,
) -> bool {
    if matches!(filter, SourceFilter::Selected) && !repo.selected
        || matches!(filter, SourceFilter::Unselected) && repo.selected
    {
        return false;
    }
    let query = query.trim().to_lowercase();
    query.is_empty()
        || [&repo.name, &repo.full_name]
            .into_iter()
            .map(String::as_str)
            .chain(repo.description.as_deref())
            .chain(repo.primary_language.as_deref())
            .any(|value| value.to_lowercase().contains(&query))
}

type AddDialogCb = Rc<dyn Fn(&mut Window, &mut App)>;
type ChooseReposCb = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;
type IndexCb = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type OpenUrlCb = Rc<dyn Fn(String, &mut Window, &mut App)>;
type NotifyHostCb = Rc<dyn Fn(&mut App)>;

#[derive(Clone)]
struct SourcesCallbacks {
    on_add_dialog: AddDialogCb,
    on_choose_repos: ChooseReposCb,
    on_refresh: IndexCb,
    on_open: OpenUrlCb,
    on_delete: IndexCb,
    on_notify_host: NotifyHostCb,
}

#[derive(IntoElement)]
struct SourcesDirectory {
    sources: Vec<WorkspaceSource>,
    callbacks: SourcesCallbacks,
}

impl RenderOnce for SourcesDirectory {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let layout_state = window.use_keyed_state("sources-directory-layout", cx, |_, _| {
            SourcesLayout::default()
        });
        let layout = *layout_state.read(cx);
        let theme = cx.theme();
        let has_sources = !self.sources.is_empty();

        let subtitle = if has_sources {
            source_summary_subtitle(&self.sources)
        } else {
            "Connect Git profiles or local folders to discover repositories.".to_string()
        };

        let mut header_actions = div().flex().items_center().flex_shrink_0().gap_2();
        if has_sources {
            header_actions = header_actions
                .child(render_layout_segmented(
                    layout,
                    layout_state.clone(),
                    self.callbacks.on_notify_host.clone(),
                    theme,
                ))
                .child({
                    let on_add_dialog = self.callbacks.on_add_dialog.clone();
                    Button::new("show-add-source")
                        .icon(plus_icon())
                        .label("Add Source…")
                        .compact()
                        .primary()
                        .on_click(move |_, window, cx| on_add_dialog(window, cx))
                });
        }

        let body = if !has_sources {
            div()
                .w_full()
                .flex()
                .justify_center()
                .pt_6()
                .child(render_empty_state(self.callbacks.on_add_dialog, theme))
                .into_any_element()
        } else {
            match layout {
                SourcesLayout::List => {
                    render_list_view(&self.sources, &self.callbacks, theme).into_any_element()
                }
                SourcesLayout::Grid => {
                    render_grid_view(&self.sources, &self.callbacks, theme).into_any_element()
                }
            }
        };

        div()
            .w_full()
            .max_w(px(metrics::MAX_SOURCES_W))
            .flex()
            .flex_col()
            .gap_3p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .child("Sources"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_features(tabular_nums())
                                    .text_color(theme.muted_foreground)
                                    .truncate()
                                    .child(subtitle),
                            ),
                    )
                    .child(header_actions),
            )
            .child(body)
    }
}

fn render_layout_segmented(
    active_layout: SourcesLayout,
    layout_state: Entity<SourcesLayout>,
    on_notify_host: NotifyHostCb,
    theme: &Theme,
) -> impl IntoElement {
    let is_dark = is_dark_theme(theme);
    let track_bg = if is_dark {
        black().opacity(0.32)
    } else {
        theme.muted
    };
    let track_border = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.075)
    };

    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap_0p5()
        .p(px(2.))
        .rounded(px(7.))
        .bg(track_bg)
        .border_1()
        .border_color(track_border)
        .child(render_layout_segment(
            "sources-layout-list",
            "List",
            active_layout == SourcesLayout::List,
            SourcesLayout::List,
            layout_state.clone(),
            on_notify_host.clone(),
            theme,
        ))
        .child(render_layout_segment(
            "sources-layout-grid",
            "Grid",
            active_layout == SourcesLayout::Grid,
            SourcesLayout::Grid,
            layout_state,
            on_notify_host,
            theme,
        ))
}

fn render_layout_segment(
    id: &'static str,
    label: &'static str,
    active: bool,
    target: SourcesLayout,
    layout_state: Entity<SourcesLayout>,
    on_notify_host: NotifyHostCb,
    theme: &Theme,
) -> AnyElement {
    let is_dark = is_dark_theme(theme);
    let focus_ring = focus_ring_shadow(theme);
    let active_bg = if is_dark {
        white().opacity(0.13)
    } else {
        theme.secondary
    };
    let active_border = if is_dark {
        white().opacity(0.11)
    } else {
        black().opacity(0.09)
    };
    let hover_bg = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.05)
    };
    let thumb_shadows = vec![
        BoxShadow {
            color: black().opacity(if is_dark { 0.42 } else { 0.11 }),
            offset: point(px(0.), px(1.)),
            blur_radius: px(2.),
            spread_radius: px(0.),
            inset: false,
        },
        BoxShadow {
            color: white().opacity(if is_dark { 0.08 } else { 0.55 }),
            offset: point(px(0.), px(1.)),
            blur_radius: px(0.),
            spread_radius: px(0.),
            inset: true,
        },
    ];

    let item = div()
        .id(ElementId::Name(id.into()))
        .relative()
        .tab_stop(true)
        .focus_visible(move |s| s.shadow(vec![focus_ring]))
        .h(px(22.))
        .px_2p5()
        .rounded(px(metrics::RADIUS_CHIP))
        .border_1()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.5))
        .whitespace_nowrap()
        .flex_shrink_0()
        .on_mouse_down(MouseButton::Left, |_, window, _| {
            window.prevent_default();
        })
        .on_click(move |_, window, cx| {
            let changed = layout_state.update(cx, |current, cx| {
                if *current != target {
                    *current = target;
                    cx.notify();
                    true
                } else {
                    false
                }
            });
            if changed {
                on_notify_host(cx);
                window.refresh();
            }
        });

    if active {
        item.cursor_default()
            .bg(active_bg)
            .border_color(active_border)
            .shadow(thumb_shadows)
            .font_semibold()
            .text_color(theme.foreground)
            .child(label)
            .into_any_element()
    } else {
        let fg = theme.foreground;
        item.cursor_pointer()
            .border_color(theme.transparent)
            .font_medium()
            .text_color(theme.muted_foreground)
            .hover(move |s| s.bg(hover_bg).text_color(fg))
            .active(|s| s.top(px(1.)))
            .child(label)
            .into_any_element()
    }
}

fn render_empty_state(on_add_dialog: AddDialogCb, theme: &Theme) -> impl IntoElement {
    let is_dark = is_dark_theme(theme);

    div()
        .w_full()
        .max_w(px(520.))
        .p_7()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .flex()
        .flex_col()
        .items_center()
        .gap_4()
        .child(
            div()
                .relative()
                .w(px(44.))
                .h(px(44.))
                .rounded(px(10.))
                .bg(theme.background)
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme.foreground.opacity(0.85))
                .child(folder_icon().w(px(20.)).h(px(20.)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(icon_ring_color(is_dark)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1p5()
                .text_center()
                .child(
                    div()
                        .text_size(px(16.))
                        .font_semibold()
                        .text_color(theme.foreground)
                        .child("No sources yet"),
                )
                .child(
                    div()
                        .max_w(px(380.))
                        .text_size(px(12.5))
                        .text_color(theme.muted_foreground)
                        .child(
                            "Add a Git user, organization, or local folder, then choose which repositories to track in this project.",
                        ),
                ),
        )
        .child(
            Button::new("empty-sources-add")
                .icon(plus_icon())
                .label("Add Source…")
                .primary()
                .on_click(move |_, window, cx| on_add_dialog(window, cx)),
        )
}

fn render_progress_bar(fill_ratio: f32, theme: &Theme) -> impl IntoElement {
    let is_dark = is_dark_theme(theme);
    let track_bg = if is_dark {
        black().opacity(0.42)
    } else {
        black().opacity(0.09)
    };
    div()
        .h(px(3.))
        .w_full()
        .rounded_full()
        .bg(track_bg)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(theme.primary)
                .w(gpui_kit::relative(fill_ratio)),
        )
}

fn render_source_actions(
    source_index: usize,
    source: &WorkspaceSource,
    profile_url: String,
    callbacks: &SourcesCallbacks,
    theme: &Theme,
) -> impl IntoElement {
    let handle = source.handle.clone();
    let label = provider_label(&source.provider);
    let needs_initial_fetch = source.repositories.is_empty();
    let on_choose = callbacks.on_choose_repos.clone();
    let on_refresh = callbacks.on_refresh.clone();
    let on_open = callbacks.on_open.clone();
    let on_delete = callbacks.on_delete.clone();

    let mut actions = div().flex().items_center().flex_shrink_0().gap_1();
    actions = actions.child(
        Button::new(format!("source-repos-{source_index}"))
            .label("Choose Repos…")
            .compact()
            .outline()
            .on_click(move |_, window, cx| {
                on_choose(source_index, needs_initial_fetch, window, cx)
            }),
    );
    if !profile_url.is_empty() {
        actions = actions.child(
            Button::new(format!("source-provider-{source_index}"))
                .icon(external_link_icon())
                .compact()
                .ghost()
                .tooltip(format!("Open @{handle} on {label}"))
                .on_click(move |_, window, cx| on_open(profile_url.clone(), window, cx)),
        );
    }
    actions
        .child(
            Button::new(format!("source-refresh-{source_index}"))
                .icon(refresh_icon().w(px(14.)).h(px(14.)))
                .compact()
                .ghost()
                .tooltip(format!("Refresh @{handle} repositories"))
                .on_click(move |_, window, cx| on_refresh(source_index, window, cx)),
        )
        .child(
            Button::new(format!("source-remove-{source_index}"))
                .icon(trash_icon().w(px(14.)).h(px(14.)).text_color(theme.danger))
                .compact()
                .ghost()
                .tooltip(format!("Remove @{handle}"))
                .on_click(move |_, window, cx| on_delete(source_index, window, cx)),
        )
}

fn render_provider_chip(source: &WorkspaceSource, theme: &Theme) -> impl IntoElement {
    let choice = provider_choice(&source.provider);
    let label = provider_label(&source.provider);
    div()
        .h(px(20.))
        .px_1p5()
        .rounded(px(metrics::RADIUS_CHIP))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .flex()
        .items_center()
        .gap_1()
        .flex_shrink_0()
        .child(provider_plate_chip(
            &source.provider,
            choice,
            14.,
            9.,
            theme,
        ))
        .child(
            div()
                .text_size(px(11.))
                .font_medium()
                .text_color(theme.muted_foreground)
                .whitespace_nowrap()
                .child(label),
        )
}

fn render_list_view(
    sources: &[WorkspaceSource],
    callbacks: &SourcesCallbacks,
    theme: &Theme,
) -> impl IntoElement {
    let is_dark = is_dark_theme(theme);
    let divider = if is_dark {
        white().opacity(0.065)
    } else {
        black().opacity(0.07)
    };
    let hover_bg = if is_dark {
        white().opacity(0.025)
    } else {
        black().opacity(0.02)
    };

    let mut table = div()
        .w_full()
        .rounded(px(metrics::RADIUS_CARD))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .overflow_hidden()
        .flex()
        .flex_col();

    for (source_index, source) in sources.iter().enumerate() {
        let stats = source_stats(source);
        let display_name = display_name_for_source(source);
        let bio = bio_for_source(source);
        let label = provider_label(&source.provider);
        let profile_url = profile_url_for_source(source);

        let mut row = div()
            .id(format!("source-list-row-{source_index}"))
            .w_full()
            .px_3p5()
            .py(px(11.))
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .hover(move |s| s.bg(hover_bg))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .gap(px(11.))
                    .child(profile_image_with_theme(source, LIST_AVATAR_SIZE, theme))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .truncate()
                                            .child(display_name),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(theme.muted_foreground)
                                            .flex_shrink_0()
                                            .whitespace_nowrap()
                                            .child(format!("@{}", source.handle)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(theme.muted_foreground.opacity(0.75))
                                            .flex_shrink_0()
                                            .whitespace_nowrap()
                                            .child(format!("· {label}")),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(theme.muted_foreground)
                                    .truncate()
                                    .child(bio),
                            ),
                    ),
            )
            .child(
                div()
                    .w(px(LIST_PROGRESS_W))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .font_features(tabular_nums())
                            .text_size(px(11.))
                            .text_color(theme.muted_foreground)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .child(
                                        div()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(stats.selected.to_string()),
                                    )
                                    .child(format!("/{}", stats.accessible)),
                            )
                            .child(format!("{}%", stats.pct)),
                    )
                    .child(render_progress_bar(stats.fill_ratio, theme)),
            )
            .child(render_source_actions(
                source_index,
                source,
                profile_url,
                callbacks,
                theme,
            ));

        if source_index + 1 < sources.len() {
            row = row.border_b_1().border_color(divider);
        }
        table = table.child(row);
    }

    table
}

fn render_grid_view(
    sources: &[WorkspaceSource],
    callbacks: &SourcesCallbacks,
    theme: &Theme,
) -> impl IntoElement {
    let mut grid = div().w_full().flex().flex_wrap().items_stretch().gap_3();

    for (source_index, source) in sources.iter().enumerate() {
        let stats = source_stats(source);
        let display_name = display_name_for_source(source);
        let bio = bio_for_source(source);
        let profile_url = profile_url_for_source(source);
        let handle = source.handle.clone();
        let label = provider_label(&source.provider);
        let needs_initial_fetch = source.repositories.is_empty();
        let on_choose = callbacks.on_choose_repos.clone();
        let on_refresh = callbacks.on_refresh.clone();
        let on_open = callbacks.on_open.clone();
        let on_delete = callbacks.on_delete.clone();

        let mut card_actions = div().flex().items_center().flex_shrink_0().gap_1();
        if !profile_url.is_empty() {
            card_actions = card_actions.child(
                Button::new(format!("source-grid-provider-{source_index}"))
                    .icon(external_link_icon())
                    .compact()
                    .ghost()
                    .tooltip(format!("Open @{handle} on {label}"))
                    .on_click(move |_, window, cx| on_open(profile_url.clone(), window, cx)),
            );
        }
        card_actions = card_actions
            .child(
                Button::new(format!("source-grid-refresh-{source_index}"))
                    .icon(refresh_icon().w(px(14.)).h(px(14.)))
                    .compact()
                    .ghost()
                    .tooltip(format!("Refresh @{handle} repositories"))
                    .on_click(move |_, window, cx| on_refresh(source_index, window, cx)),
            )
            .child(
                Button::new(format!("source-grid-remove-{source_index}"))
                    .icon(trash_icon().w(px(14.)).h(px(14.)).text_color(theme.danger))
                    .compact()
                    .ghost()
                    .tooltip(format!("Remove @{handle}"))
                    .on_click(move |_, window, cx| on_delete(source_index, window, cx)),
            )
            .child(
                Button::new(format!("source-grid-repos-{source_index}"))
                    .label("Choose Repos…")
                    .compact()
                    .outline()
                    .on_click(move |_, window, cx| {
                        on_choose(source_index, needs_initial_fetch, window, cx)
                    }),
            );

        let card = div()
            .id(format!("source-grid-card-{source_index}"))
            .w(px(GRID_CARD_W))
            .max_w_full()
            .p(px(14.))
            .rounded(px(metrics::RADIUS_CARD))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary)
            .flex()
            .flex_col()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(10.))
                                    .child(profile_image_with_theme(
                                        source,
                                        GRID_AVATAR_SIZE,
                                        theme,
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .flex_1()
                                            .min_w_0()
                                            .gap_0p5()
                                            .child(
                                                div()
                                                    .text_size(px(13.))
                                                    .font_semibold()
                                                    .text_color(theme.foreground)
                                                    .truncate()
                                                    .child(display_name),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(theme.muted_foreground)
                                                    .truncate()
                                                    .child(format!("@{}", source.handle)),
                                            ),
                                    ),
                            )
                            .child(render_provider_chip(source, theme)),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.foreground.opacity(0.78))
                            .line_clamp(2)
                            .child(bio),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(render_progress_bar(stats.fill_ratio, theme))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .font_features(tabular_nums())
                                    .text_size(px(11.5))
                                    .text_color(theme.muted_foreground)
                                    .whitespace_nowrap()
                                    .child(
                                        div()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .child(stats.selected.to_string()),
                                    )
                                    .child(format!(" of {}", stats.accessible)),
                            )
                            .child(card_actions),
                    ),
            );

        grid = grid.child(card);
    }

    grid
}

/// Bounded `820px` Sources directory supporting List and Grid views matching `docs/redesign-app.html`.
#[allow(clippy::too_many_arguments)]
pub fn render_project_sources<
    T: 'static,
    FAdd: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FRemove: Fn(usize, &mut T, &mut Context<T>) + Copy + 'static,
    FRefresh: Fn(usize, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FToggle: Fn(usize, usize, &mut T, &mut Context<T>) + Copy + 'static,
    FReview: Fn(usize, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FDialog: Fn(SourceDialog, &mut T, &mut Context<T>) + Copy + 'static,
    FOpen: Fn(String, &mut T, &mut Context<T>) + Copy + 'static,
>(
    sources: &[WorkspaceSource],
    project_directory: &Path,
    disk_layout: DiskLayout,
    input: &Entity<InputState>,
    search: &Entity<InputState>,
    dialog: SourceDialog,
    busy: bool,
    destinations: &HashMap<RepoKey, DestinationKind>,
    destinations_pending: bool,
    cx: &Context<T>,
    on_add: FAdd,
    on_remove: FRemove,
    on_refresh: FRefresh,
    on_toggle: FToggle,
    on_review: FReview,
    on_dialog: FDialog,
    on_open: FOpen,
) -> impl IntoElement {
    let host_add = cx.entity().clone();
    let host_choose = cx.entity().clone();
    let host_refresh = cx.entity().clone();
    let host_open = cx.entity().clone();
    let host_delete = cx.entity().clone();
    let host_notify = cx.entity().clone();

    let callbacks = SourcesCallbacks {
        on_add_dialog: Rc::new(move |_, cx| {
            host_add.update(cx, |this, cx| on_dialog(SourceDialog::Add, this, cx));
        }),
        on_choose_repos: Rc::new(move |index, needs_initial_fetch, window, cx| {
            host_choose.update(cx, |this, cx| {
                if needs_initial_fetch {
                    on_refresh(index, this, window, cx);
                } else {
                    on_dialog(SourceDialog::Select(index), this, cx);
                }
            });
        }),
        on_refresh: Rc::new(move |index, window, cx| {
            host_refresh.update(cx, |this, cx| on_refresh(index, this, window, cx));
        }),
        on_open: Rc::new(move |url, _, cx| {
            host_open.update(cx, |this, cx| on_open(url.clone(), this, cx));
        }),
        on_delete: Rc::new(move |index, _, cx| {
            host_delete.update(cx, |this, cx| {
                on_dialog(SourceDialog::ConfirmDelete(index), this, cx)
            });
        }),
        on_notify_host: Rc::new(move |cx| {
            host_notify.update(cx, |_, cx| cx.notify());
        }),
    };

    let directory = SourcesDirectory {
        sources: sources.to_vec(),
        callbacks,
    };

    let modal = render_source_dialog(
        sources,
        project_directory,
        disk_layout,
        input,
        search,
        dialog,
        busy,
        destinations,
        destinations_pending,
        cx,
        on_add,
        on_remove,
        on_refresh,
        on_toggle,
        on_review,
        on_dialog,
        on_open,
    );

    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .size_full()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .h_full()
                .px_6()
                .py_5()
                .pb_8()
                .overflow_y_scrollbar()
                .child(directory),
        )
        .child(modal)
        .into_any_element()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DestinationStatus {
    Available,
    Exists,
    Unknown,
}

fn destination_status(path: &Path) -> DestinationStatus {
    match std::fs::symlink_metadata(path) {
        Ok(_) => DestinationStatus::Exists,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => DestinationStatus::Available,
        Err(_) => DestinationStatus::Unknown,
    }
}

/// Render the Clone Review Modal showing exact planned disk paths before execution.
pub fn render_clone_review_modal<
    T: 'static,
    FConfirm: Fn(&mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    FCancel: Fn(&mut T, &mut Context<T>) + Copy + 'static,
>(
    project_name: &str,
    project_dir: &Path,
    disk_layout: DiskLayout,
    plans: &[RepoClonePlan],
    cx: &Context<T>,
    on_confirm: FConfirm,
    on_cancel: FCancel,
) -> impl IntoElement {
    let layout_text = match disk_layout {
        DiskLayout::Grouped => "Grouped (owner / repository)",
        DiskLayout::Flat => "Flat (repository)",
    };

    let mut plan_list = div().flex().flex_col().gap_2();
    let mut existing_count = 0;
    for plan in plans {
        let status = destination_status(&plan.target_path);
        if status == DestinationStatus::Exists {
            existing_count += 1;
        }
        let status_text = match status {
            DestinationStatus::Available => "Ready",
            DestinationStatus::Exists => "Exists · skipped",
            DestinationStatus::Unknown => "Cannot check",
        };
        plan_list = plan_list.child(
            div()
                .px_3()
                .py_2()
                .rounded(px(8.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary)
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .font_semibold()
                                .text_size(px(12.5))
                                .child(plan.repo_name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(cx.theme().muted_foreground)
                                .child(status_text),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(cx.theme().muted_foreground)
                        .child(plan.target_path.display().to_string()),
                ),
        );
    }
    if plans.is_empty() {
        plan_list = plan_list.child(
            div()
                .text_size(px(12.5))
                .text_color(cx.theme().muted_foreground)
                .child("No repositories selected."),
        );
    } else if existing_count > 0 {
        plan_list = plan_list.child(
            div()
                .text_size(px(11.5))
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "{existing_count} destination(s) already exist and will be skipped."
                )),
        );
    }

    div()
        .w_full()
        .max_w(px(680.))
        .flex()
        .flex_col()
        .gap_4()
        .p_5()
        .rounded(px(11.))
        .bg(cx.theme().background)
        .border_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_size(px(16.))
                .font_semibold()
                .child("Review Clone Target Paths"),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "Cloning into '{project_name}' at '{}' ({layout_text}):",
                    project_dir.display()
                )),
        )
        .child(plan_list)
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("cancel-clone-plan")
                        .label("Back")
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| on_cancel(this, cx))),
                )
                .child(
                    Button::new("confirm-clone-plan")
                        .label("Clone selected")
                        .primary()
                        .disabled(plans.is_empty())
                        .on_click(
                            cx.listener(move |this, _, window, cx| on_confirm(this, window, cx)),
                        ),
                ),
        )
}

/// Render selected repositories using a presentation preference separate from disk layout.
pub fn render_project_repositories<
    T: 'static,
    FMode: Fn(RepositoryListMode, &mut T, &mut Context<T>) + Copy + 'static,
>(
    sources: &[WorkspaceSource],
    mode: RepositoryListMode,
    cx: &Context<T>,
    on_mode: FMode,
) -> impl IntoElement {
    let mut list = div().flex().flex_col().gap_2();
    let mut count = 0;
    for source in sources {
        let selected: Vec<_> = source.repositories.iter().filter(|r| r.selected).collect();
        if selected.is_empty() {
            continue;
        }
        if mode == RepositoryListMode::Grouped {
            list = list.child(
                div()
                    .font_semibold()
                    .text_size(px(13.))
                    .child(format!("@{}", source.handle)),
            );
        }
        for repo in selected {
            count += 1;
            let display_title = if mode == RepositoryListMode::Flat {
                format!("{}/{}", source.handle, repo.name)
            } else {
                repo.name.clone()
            };
            list = list.child(
                div()
                    .p_3()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().secondary)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_semibold()
                            .text_size(px(12.5))
                            .child(display_title),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(cx.theme().muted_foreground)
                            .child(repo.default_branch.clone()),
                    ),
            );
        }
    }
    if count == 0 {
        list = list.child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child("Select repositories in Sources to see them here."),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(16.))
                        .font_semibold()
                        .child("Selected repositories"),
                )
                .child(
                    div()
                        .flex()
                        .gap_1p5()
                        .child(
                            toggle_button(
                                "repos-grouped",
                                "Grouped",
                                mode == RepositoryListMode::Grouped,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    on_mode(RepositoryListMode::Grouped, this, cx)
                                },
                            )),
                        )
                        .child(
                            toggle_button("repos-flat", "Flat", mode == RepositoryListMode::Flat)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_mode(RepositoryListMode::Flat, this, cx)
                                })),
                        ),
                ),
        )
        .child(list)
}

#[cfg(test)]
mod filter_tests {
    use super::*;
    fn repo() -> SourceRepository {
        SourceRepository {
            name: "PaliCAD".into(),
            full_name: "brayden/PaliCAD".into(),
            description: Some("3D modelling".into()),
            stars: 0,
            forks: 0,
            primary_language: Some("Dart".into()),
            is_private: false,
            is_fork: false,
            clone_url: String::new(),
            default_branch: String::new(),
            selected: true,
        }
    }
    #[test]
    fn search_matches_metadata_case_insensitively_and_filters_selection() {
        let repo = repo();
        assert!(matches_repository(&repo, "  PALICAD ", SourceFilter::All));
        assert!(matches_repository(&repo, "3d", SourceFilter::Selected));
        assert!(matches_repository(&repo, "dart", SourceFilter::All));
        assert!(!matches_repository(&repo, "other", SourceFilter::All));
        assert!(!matches_repository(&repo, "", SourceFilter::Unselected));
        assert!(matches_repository(&repo, "", SourceFilter::Selected));
    }
}

#[cfg(test)]
mod clone_review_tests {
    use super::{DestinationStatus, destination_status};

    #[test]
    fn destination_presence_is_reported_without_changing_files() {
        let root = tempfile::tempdir().unwrap();
        let destination = root.path().join("repo");
        assert_eq!(
            destination_status(&destination),
            DestinationStatus::Available
        );
        std::fs::create_dir(&destination).unwrap();
        assert_eq!(destination_status(&destination), DestinationStatus::Exists);
        assert!(destination.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn broken_symlink_is_not_reported_as_an_available_destination() {
        let root = tempfile::tempdir().unwrap();
        let destination = root.path().join("repo");
        std::os::unix::fs::symlink(root.path().join("missing"), &destination).unwrap();
        assert_eq!(destination_status(&destination), DestinationStatus::Exists);
    }
}

#[cfg(test)]
mod directory_helpers_tests {
    use super::*;

    fn sample_repo(name: &str, selected: bool, clone_url: &str) -> SourceRepository {
        SourceRepository {
            name: name.into(),
            full_name: format!("org/{name}"),
            description: None,
            stars: 0,
            forks: 0,
            primary_language: None,
            is_private: false,
            is_fork: false,
            clone_url: clone_url.into(),
            default_branch: "main".into(),
            selected,
        }
    }

    fn sample_source(
        provider: &str,
        handle: &str,
        repos: Vec<SourceRepository>,
    ) -> WorkspaceSource {
        WorkspaceSource {
            handle: handle.into(),
            display_name: None,
            avatar_url: None,
            bio: None,
            provider: provider.into(),
            repositories: repos,
        }
    }

    #[test]
    fn stats_and_summary_handle_empty_single_and_multiple_sources() {
        let empty = sample_source("github", "empty", vec![]);
        let stats = source_stats(&empty);
        assert_eq!(stats.selected, 0);
        assert_eq!(stats.accessible, 0);
        assert_eq!(stats.pct, 0);
        assert_eq!(stats.fill_ratio, 0.0);
        assert_eq!(source_summary_subtitle(&[empty]), "1 connected profile");

        let s1 = sample_source(
            "github",
            "storytold",
            vec![
                sample_repo("figcraft", true, ""),
                sample_repo("cadcraft", false, ""),
            ],
        );
        let s2 = sample_source(
            "gitlab",
            "tangency",
            vec![sample_repo("soundcraft", true, "")],
        );
        assert_eq!(source_stats(&s1).pct, 50);
        assert_eq!(
            source_summary_subtitle(&[s1, s2]),
            "2 profiles · 2 / 3 tracked"
        );
    }

    #[test]
    fn provider_labels_and_urls_stay_concise_and_safe() {
        assert_eq!(provider_label("local"), "Local");
        assert_eq!(provider_label("custom"), "Custom");
        assert_eq!(provider_label("github"), "GitHub");
        assert_eq!(provider_label("aws_codecommit"), "AWS CodeCommit");

        let gh = sample_source("github", "storytold", vec![]);
        assert_eq!(profile_url_for_source(&gh), "https://github.com/storytold");

        let local = sample_source("local", "local-repos", vec![]);
        assert_eq!(profile_url_for_source(&local), "");

        let custom = sample_source(
            "custom",
            "team",
            vec![sample_repo(
                "app",
                true,
                "https://git.example.com/team/app.git",
            )],
        );
        assert_eq!(
            profile_url_for_source(&custom),
            "https://git.example.com/team"
        );
    }
}
