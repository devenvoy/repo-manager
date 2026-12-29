//! Spotlight-style `⌘K` Command Palette floating launcher (`500px` fixed).

use crate::menu::shortcuts;
use crate::styles::motion::{ease_out_cubic, ease_out_quint, lerp};
use crate::styles::theme::{is_dark_theme, metrics, modal_scrim_color};
use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon,
    input::{Input, InputState},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, BoxShadow, Context, Entity, Hsla, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Window, black, div, point, px, transparent_black, white,
};
use std::time::Duration;

const PALETTE_WIDTH: f32 = 500.;
const PALETTE_LIST_MAX_H: f32 = 412.;
const PALETTE_ENTER_MS: u64 = 140;
const SCRIM_FADE_MS: u64 = 110;

#[cfg(target_os = "macos")]
const ESC_KEY_LABEL: &str = "esc";
#[cfg(not(target_os = "macos"))]
const ESC_KEY_LABEL: &str = "Esc";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaletteCategory {
    Navigate,
    Project,
    Window,
}

impl PaletteCategory {
    fn label(self) -> &'static str {
        match self {
            Self::Navigate => "Navigate",
            Self::Project => "Project",
            Self::Window => "Window",
        }
    }
}

/// Action returned when selecting a Command Palette row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteCommand {
    OpenHub,
    OpenStore,
    OpenSettings,
    ProjectProperties,
    NewProject,
    ToggleActivity,
    CheckUpdates,
    ImportRepos,
    ToggleTheme,
}

impl PaletteCommand {
    /// Commands in grouped display order (`Navigate`, `Project`, `Window`).
    pub const ALL: [Self; 9] = [
        // Navigate
        Self::OpenHub,
        Self::OpenStore,
        // Project
        Self::NewProject,
        Self::ProjectProperties,
        Self::CheckUpdates,
        Self::ImportRepos,
        // Window
        Self::ToggleActivity,
        Self::OpenSettings,
        Self::ToggleTheme,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenHub => "Open Projects Hub",
            Self::OpenStore => "Open App Store",
            Self::NewProject => "New Project…",
            Self::ProjectProperties => "Project Properties…",
            Self::OpenSettings => "Settings…",
            Self::ToggleActivity => "Toggle Activity Window",
            Self::CheckUpdates => "Check Repository Updates",
            Self::ImportRepos => "Import Local Repositories…",
            Self::ToggleTheme => "Toggle Carbon / Paper Theme",
        }
    }

    pub fn shortcut(self) -> &'static str {
        match self {
            Self::OpenHub => shortcuts::NAV_PROJECT_HUB,
            Self::OpenStore => shortcuts::NAV_APP_STORE,
            Self::NewProject => shortcuts::NEW_PROJECT,
            Self::ProjectProperties => "",
            Self::OpenSettings => shortcuts::SETTINGS,
            Self::ToggleActivity => shortcuts::ACTIVITY,
            Self::CheckUpdates => shortcuts::CHECK_UPDATES,
            Self::ImportRepos => shortcuts::IMPORT_REPOSITORIES,
            Self::ToggleTheme => shortcuts::TOGGLE_APPEARANCE,
        }
    }

    fn category(self) -> PaletteCategory {
        match self {
            Self::OpenHub | Self::OpenStore => PaletteCategory::Navigate,
            Self::NewProject | Self::ProjectProperties | Self::CheckUpdates | Self::ImportRepos => {
                PaletteCategory::Project
            }
            Self::ToggleActivity | Self::OpenSettings | Self::ToggleTheme => {
                PaletteCategory::Window
            }
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::OpenHub => IconName::LayoutGrid,
            Self::OpenStore => IconName::Store,
            Self::NewProject => IconName::FolderPlus,
            Self::ProjectProperties => IconName::SlidersHorizontal,
            Self::CheckUpdates => IconName::RefreshCw,
            Self::ImportRepos => IconName::FolderInput,
            Self::ToggleActivity => IconName::Activity,
            Self::OpenSettings => IconName::Settings,
            Self::ToggleTheme => IconName::SunMoon,
        }
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::OpenHub => &["home", "projects", "dashboard", "workspace"],
            Self::OpenStore => &["apps", "install", "catalog", "releases", "browse"],
            Self::NewProject => &["create", "add", "setup", "wizard"],
            Self::ProjectProperties => &["edit", "folder", "maintenance", "cache", "danger"],
            Self::CheckUpdates => &["fetch", "pull", "sync", "refresh", "git"],
            Self::ImportRepos => &["scan", "add", "clone", "disk", "existing", "git"],
            Self::ToggleActivity => &["downloads", "transfers", "queue", "jobs", "git"],
            Self::OpenSettings => &[
                "preferences",
                "prefs",
                "config",
                "options",
                "appearance",
                "security",
            ],
            Self::ToggleTheme => &["dark", "light", "appearance", "mode", "color"],
        }
    }
}

fn score_command(cmd: PaletteCommand, needle: &str) -> Option<u8> {
    if needle.is_empty() {
        return Some(100);
    }

    let label = cmd.label().to_lowercase();
    if label == needle {
        return Some(100);
    }
    if label.starts_with(needle) {
        return Some(90);
    }
    if label
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(needle))
    {
        return Some(75);
    }
    if label.contains(needle) {
        return Some(60);
    }
    if cmd.keywords().iter().any(|kw| kw.starts_with(needle)) {
        return Some(45);
    }
    if cmd.keywords().iter().any(|kw| kw.contains(needle)) {
        return Some(35);
    }
    if cmd.category().label().to_lowercase().contains(needle) {
        return Some(25);
    }
    if needle.chars().count() >= 2 && is_subsequence(&label, needle) {
        return Some(15);
    }
    None
}

fn is_subsequence(haystack: &str, needle: &str) -> bool {
    let mut chars = haystack.chars();
    for target in needle.chars() {
        if !chars.any(|ch| ch == target) {
            return false;
        }
    }
    true
}

/// Returns commands matching the query, preserving category order when empty and
/// ranking by match quality when filtering.
pub fn filtered_commands(query: &str) -> Vec<PaletteCommand> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return PaletteCommand::ALL.to_vec();
    }

    let mut ranked: Vec<(u8, PaletteCommand)> = PaletteCommand::ALL
        .into_iter()
        .filter_map(|cmd| score_command(cmd, &needle).map(|score| (score, cmd)))
        .collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.0));
    ranked.into_iter().map(|(_, cmd)| cmd).collect()
}

/// Computes the next highlighted row index for arrow-key navigation with wrap-around.
pub fn step_selection(current: usize, len: usize, delta: isize) -> usize {
    if len == 0 {
        return 0;
    }
    let clamped = current.min(len - 1) as isize;
    (clamped + delta).rem_euclid(len as isize) as usize
}

fn floating_palette_shadows(is_dark: bool) -> Vec<BoxShadow> {
    if is_dark {
        vec![
            BoxShadow {
                color: black().opacity(0.68),
                offset: point(px(0.), px(22.)),
                blur_radius: px(56.),
                spread_radius: px(-8.),
                inset: false,
            },
            BoxShadow {
                color: black().opacity(0.42),
                offset: point(px(0.), px(6.)),
                blur_radius: px(16.),
                spread_radius: px(-2.),
                inset: false,
            },
            // Crisp top specular rim inside dark obsidian chrome.
            BoxShadow {
                color: white().opacity(0.08),
                offset: point(px(0.), px(1.)),
                blur_radius: px(0.),
                spread_radius: px(0.),
                inset: true,
            },
        ]
    } else {
        vec![
            BoxShadow {
                color: black().opacity(0.22),
                offset: point(px(0.), px(22.)),
                blur_radius: px(52.),
                spread_radius: px(-10.),
                inset: false,
            },
            BoxShadow {
                color: black().opacity(0.10),
                offset: point(px(0.), px(5.)),
                blur_radius: px(14.),
                spread_radius: px(-3.),
                inset: false,
            },
        ]
    }
}

fn keycap(label: impl Into<String>, bg: Hsla, border: Hsla, fg: Hsla) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .h(px(18.))
        .min_w(px(18.))
        .px(px(4.5))
        .rounded(px(4.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .text_size(px(10.))
        .font_medium()
        .text_color(fg)
        .child(label.into())
}

fn icon_keycap(icon: IconName, bg: Hsla, border: Hsla, fg: Hsla) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .h(px(18.))
        .w(px(18.))
        .rounded(px(4.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(icon).w(px(10.)).h(px(10.)).text_color(fg))
}

fn match_count_label(count: usize, filtering: bool) -> String {
    match (filtering, count) {
        (false, 1) => "1 command".to_string(),
        (false, n) => format!("{n} commands"),
        (true, 1) => "1 match".to_string(),
        (true, n) => format!("{n} matches"),
    }
}

pub(crate) fn render_command_palette<T: 'static>(
    search: &Entity<InputState>,
    selected_index: usize,
    cx: &Context<T>,
    on_move: impl Fn(isize, &mut T, &mut Context<T>) + Copy + 'static,
    on_run: impl Fn(PaletteCommand, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    on_close: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_dark = is_dark_theme(theme);

    let panel_border = if is_dark {
        white().opacity(0.14)
    } else {
        black().opacity(0.14)
    };
    let divider = if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.085)
    };
    let hover_bg = if is_dark {
        white().opacity(0.06)
    } else {
        black().opacity(0.05)
    };
    let selected_bg = if is_dark {
        white().opacity(0.10)
    } else {
        black().opacity(0.08)
    };
    let footer_bg = if is_dark {
        black().opacity(0.24)
    } else {
        theme.muted.opacity(0.72)
    };
    let kbd_bg = theme.background;
    let kbd_border = if is_dark {
        white().opacity(0.11)
    } else {
        black().opacity(0.11)
    };
    let selected_kbd_border = if is_dark {
        white().opacity(0.18)
    } else {
        black().opacity(0.17)
    };
    let accent = theme.primary;
    let foreground = theme.foreground;
    let muted_fg = theme.muted_foreground;
    let panel_bg = theme.secondary;

    let raw_query = search.read(cx).value();
    let trimmed_query = raw_query.trim().to_string();
    let is_filtering = !trimmed_query.is_empty();
    let matches = filtered_commands(&trimmed_query);
    let match_count = matches.len();
    let active_index = if matches.is_empty() {
        0
    } else {
        selected_index.min(matches.len() - 1)
    };
    let active_cmd = matches.get(active_index).copied();

    let mut list = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .px(px(6.))
        .pt(px(6.))
        .pb(px(7.));

    if matches.is_empty() {
        list = list.child(
            div()
                .w_full()
                .px_4()
                .py_8()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .w(px(36.))
                        .h(px(36.))
                        .rounded(px(9.))
                        .border_1()
                        .border_color(divider)
                        .bg(theme.background)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(IconName::SearchX)
                                .w(px(16.))
                                .h(px(16.))
                                .text_color(muted_fg),
                        ),
                )
                .child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_size(px(12.5))
                        .font_medium()
                        .text_color(foreground)
                        .child(format!("No commands matching \"{trimmed_query}\"")),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(muted_fg)
                        .child("Try \"hub\", \"store\", \"updates\", \"import\", or \"theme\"."),
                ),
        );
    } else {
        let mut last_category: Option<PaletteCategory> = None;
        for (idx, cmd) in matches.into_iter().enumerate() {
            if !is_filtering {
                let category = cmd.category();
                if last_category != Some(category) {
                    let top_pad = if last_category.is_none() {
                        px(2.)
                    } else {
                        px(8.)
                    };
                    list = list.child(
                        div()
                            .px(px(10.))
                            .pt(top_pad)
                            .pb(px(3.))
                            .text_size(px(10.))
                            .font_semibold()
                            .text_color(muted_fg)
                            .child(category.label().to_uppercase()),
                    );
                    last_category = Some(category);
                }
            }

            let is_selected = idx == active_index;
            let row_kbd_border = if is_selected {
                selected_kbd_border
            } else {
                kbd_border
            };
            let row_kbd_fg = if is_selected { foreground } else { muted_fg };

            list = list.child(
                div()
                    .id(format!("cmdk-item-{idx}"))
                    .relative()
                    .cursor_pointer()
                    .h(px(34.))
                    .px(px(10.))
                    .rounded(px(metrics::RADIUS_CONTROL))
                    .bg(if is_selected {
                        selected_bg
                    } else {
                        transparent_black()
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .hover(move |s| {
                        s.bg(if is_selected { selected_bg } else { hover_bg })
                            .text_color(foreground)
                    })
                    .active(move |s| s.bg(selected_bg))
                    .on_click(cx.listener(move |this, _, window, cx| on_run(cmd, this, window, cx)))
                    .when(is_selected, |row| {
                        row.child(
                            div()
                                .absolute()
                                .left(px(0.))
                                .top(px(9.))
                                .w(px(2.5))
                                .h(px(16.))
                                .rounded_full()
                                .bg(accent),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .flex_1()
                            .min_w_0()
                            .child(
                                Icon::new(cmd.icon())
                                    .w(px(14.))
                                    .h(px(14.))
                                    .flex_shrink_0()
                                    .text_color(if is_selected { foreground } else { muted_fg }),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.5))
                                    .when(is_selected, |t| t.font_medium())
                                    .text_color(if is_selected {
                                        foreground
                                    } else {
                                        foreground.opacity(0.84)
                                    })
                                    .child(cmd.label()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .flex_shrink_0()
                            .when(is_filtering, |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .whitespace_nowrap()
                                        .pr(px(3.))
                                        .text_size(px(10.5))
                                        .text_color(muted_fg)
                                        .child(cmd.category().label()),
                                )
                            })
                            .when(!cmd.shortcut().is_empty(), |row| {
                                row.child(keycap(
                                    cmd.shortcut(),
                                    kbd_bg,
                                    row_kbd_border,
                                    row_kbd_fg,
                                ))
                            })
                            .when(is_selected, |row| {
                                row.child(icon_keycap(
                                    IconName::CornerDownLeft,
                                    kbd_bg,
                                    selected_kbd_border,
                                    foreground,
                                ))
                            }),
                    ),
            );
        }
    }

    let search_icon_color = if is_filtering {
        foreground.opacity(0.78)
    } else {
        muted_fg
    };

    let search_bar = div()
        .h(px(46.))
        .px(px(14.))
        .border_b_1()
        .border_color(divider)
        .flex()
        .items_center()
        .gap(px(10.))
        .flex_shrink_0()
        .child(
            Icon::new(IconName::Search)
                .w(px(15.))
                .h(px(15.))
                .flex_shrink_0()
                .text_color(search_icon_color),
        )
        .child(
            div().flex_1().min_w_0().child(
                Input::new(search)
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .cleanable(true)
                    .px(px(0.))
                    .text_size(px(13.5))
                    .accessibility_id("command-palette-search")
                    .aria_label("Search commands"),
            ),
        )
        .child(
            div()
                .id("cmdk-esc-btn")
                .cursor_pointer()
                .flex_shrink_0()
                .rounded(px(metrics::RADIUS_CHIP))
                .hover(move |s| s.bg(hover_bg))
                .on_click(cx.listener(move |this, _, _, cx| on_close(this, cx)))
                .child(keycap(ESC_KEY_LABEL, kbd_bg, kbd_border, muted_fg)),
        );

    let footer = div()
        .h(px(30.))
        .px(px(12.))
        .border_t_1()
        .border_color(divider)
        .bg(footer_bg)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(10.5))
                .text_color(muted_fg)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.))
                        .child(icon_keycap(IconName::ArrowUp, kbd_bg, kbd_border, muted_fg))
                        .child(icon_keycap(
                            IconName::ArrowDown,
                            kbd_bg,
                            kbd_border,
                            muted_fg,
                        ))
                        .child(div().pl(px(2.)).child("Navigate")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(icon_keycap(
                            IconName::CornerDownLeft,
                            kbd_bg,
                            kbd_border,
                            muted_fg,
                        ))
                        .child("Run"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(keycap(ESC_KEY_LABEL, kbd_bg, kbd_border, muted_fg))
                        .child("Close"),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_size(px(10.5))
                .text_color(muted_fg)
                .child(match_count_label(match_count, is_filtering)),
        );

    let box_el = div()
        .occlude()
        .relative()
        .w(px(PALETTE_WIDTH))
        .max_w_full()
        .rounded(px(metrics::RADIUS_MODAL))
        .border_1()
        .border_color(panel_border)
        .bg(panel_bg)
        .shadow(floating_palette_shadows(is_dark))
        .overflow_hidden()
        .flex()
        .flex_col()
        .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            let key = event.keystroke.key.as_str();
            let mods = event.keystroke.modifiers;
            let ctrl_only = mods.control && !mods.alt && !mods.platform;
            match key {
                "down" => {
                    on_move(1, this, cx);
                    cx.stop_propagation();
                }
                "up" => {
                    on_move(-1, this, cx);
                    cx.stop_propagation();
                }
                "n" if ctrl_only => {
                    on_move(1, this, cx);
                    cx.stop_propagation();
                }
                "p" if ctrl_only => {
                    on_move(-1, this, cx);
                    cx.stop_propagation();
                }
                "enter" => {
                    if let Some(cmd) = active_cmd {
                        on_run(cmd, this, window, cx);
                        cx.stop_propagation();
                    }
                }
                "escape" => {
                    on_close(this, cx);
                    cx.stop_propagation();
                }
                _ => {}
            }
        }))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(search_bar)
        .child(
            div()
                .max_h(px(PALETTE_LIST_MAX_H))
                .overflow_y_scrollbar()
                .child(list),
        )
        .child(footer);

    let scrim_layer = div()
        .absolute()
        .inset_0()
        .bg(modal_scrim_color(is_dark))
        .with_animation(
            "cmdk-scrim-fade",
            Animation::new(Duration::from_millis(SCRIM_FADE_MS)).with_easing(ease_out_cubic),
            |el, t| el.opacity(t),
        );

    let animated_box = box_el.with_animation(
        "cmdk-box-enter",
        Animation::new(Duration::from_millis(PALETTE_ENTER_MS)).with_easing(ease_out_quint),
        |el, t| el.opacity(lerp(0.25, 1.0, t)).top(px(lerp(8.0, 0.0, t))),
    );

    div()
        .occlude()
        .id("cmdk-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_start()
        .justify_center()
        .pt(px(88.))
        .px_6()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| on_close(this, cx)))
        .child(scrim_layer)
        .child(animated_box)
}

#[cfg(test)]
mod tests {
    use super::{
        PaletteCategory, PaletteCommand, filtered_commands, floating_palette_shadows,
        match_count_label, step_selection,
    };
    use crate::menu::shortcuts;

    #[test]
    fn palette_shortcuts_share_platform_menu_labels() {
        assert_eq!(
            PaletteCommand::OpenHub.shortcut(),
            shortcuts::NAV_PROJECT_HUB
        );
        assert_eq!(
            PaletteCommand::OpenStore.shortcut(),
            shortcuts::NAV_APP_STORE
        );
        assert_eq!(
            PaletteCommand::NewProject.shortcut(),
            shortcuts::NEW_PROJECT
        );
        assert_eq!(PaletteCommand::OpenSettings.shortcut(), shortcuts::SETTINGS);
        assert_eq!(
            PaletteCommand::ToggleActivity.shortcut(),
            shortcuts::ACTIVITY
        );
        assert_eq!(
            PaletteCommand::CheckUpdates.shortcut(),
            shortcuts::CHECK_UPDATES
        );
        assert_eq!(
            PaletteCommand::ImportRepos.shortcut(),
            shortcuts::IMPORT_REPOSITORIES
        );
        assert_eq!(
            PaletteCommand::ToggleTheme.shortcut(),
            shortcuts::TOGGLE_APPEARANCE
        );
    }

    #[test]
    fn empty_query_groups_commands_by_category_without_interleaving() {
        let all = filtered_commands("");
        assert_eq!(all.len(), PaletteCommand::ALL.len());
        let expected_categories = [
            PaletteCategory::Navigate,
            PaletteCategory::Navigate,
            PaletteCategory::Project,
            PaletteCategory::Project,
            PaletteCategory::Project,
            PaletteCategory::Project,
            PaletteCategory::Window,
            PaletteCategory::Window,
            PaletteCategory::Window,
        ];
        let actual_categories: Vec<_> = all.iter().map(|cmd| cmd.category()).collect();
        assert_eq!(actual_categories, expected_categories);
    }

    #[test]
    fn filtered_commands_support_keywords_ranking_and_fuzzy_subsequence() {
        assert_eq!(
            filtered_commands("properties"),
            vec![PaletteCommand::ProjectProperties]
        );
        assert_eq!(filtered_commands("dark"), vec![PaletteCommand::ToggleTheme]);
        assert_eq!(
            filtered_commands("prefs"),
            vec![PaletteCommand::OpenSettings]
        );
        assert_eq!(filtered_commands("newp"), vec![PaletteCommand::NewProject]);
        // Word-boundary label match ranks ahead of keyword-only matches.
        let store_hits = filtered_commands("store");
        assert_eq!(store_hits.first().copied(), Some(PaletteCommand::OpenStore));
        // Category match surfaces all commands in that category.
        assert_eq!(filtered_commands("navigate").len(), 2);
        assert!(filtered_commands("zzzz-no-match").is_empty());
    }

    #[test]
    fn arrow_stepping_wraps_and_clamps_cleanly() {
        assert_eq!(step_selection(0, 0, 1), 0);
        assert_eq!(step_selection(0, 3, -1), 2);
        assert_eq!(step_selection(2, 3, 1), 0);
        assert_eq!(step_selection(9, 3, 1), 0);
    }

    #[test]
    fn footer_count_and_theme_shadows_stay_calibrated() {
        assert_eq!(match_count_label(9, false), "9 commands");
        assert_eq!(match_count_label(1, false), "1 command");
        assert_eq!(match_count_label(1, true), "1 match");
        assert_eq!(match_count_label(0, true), "0 matches");

        let dark_shadows = floating_palette_shadows(true);
        let light_shadows = floating_palette_shadows(false);
        assert_eq!(dark_shadows.len(), 3);
        assert!(dark_shadows[2].inset);
        assert_eq!(light_shadows.len(), 2);
        assert!(light_shadows.iter().all(|s| !s.inset));
    }
}
