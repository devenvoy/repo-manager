//! Spotlight-style `⌘K` Command Palette floating launcher (`500px` fixed).

use crate::menu::shortcuts;
use crate::styles::motion::animate_sheet_enter;
use crate::styles::theme::{is_dark_theme, modal_scrim_color};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, black, div, px,
    white,
};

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
    pub const ALL: [Self; 9] = [
        Self::OpenHub,
        Self::OpenStore,
        Self::NewProject,
        Self::ProjectProperties,
        Self::OpenSettings,
        Self::ToggleActivity,
        Self::CheckUpdates,
        Self::ImportRepos,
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
}

/// Returns commands matching the case-insensitive search query in display order.
pub fn filtered_commands(query: &str) -> Vec<PaletteCommand> {
    let needle = query.trim().to_lowercase();
    PaletteCommand::ALL
        .into_iter()
        .filter(|cmd| needle.is_empty() || cmd.label().to_lowercase().contains(&needle))
        .collect()
}

/// Computes the next highlighted row index for arrow-key navigation with wrap-around.
pub fn step_selection(current: usize, len: usize, delta: isize) -> usize {
    if len == 0 {
        return 0;
    }
    let clamped = current.min(len - 1) as isize;
    (clamped + delta).rem_euclid(len as isize) as usize
}

pub(crate) fn render_command_palette<T: 'static>(
    search: &Entity<InputState>,
    selected_index: usize,
    cx: &Context<T>,
    on_move: impl Fn(isize, &mut T, &mut Context<T>) + Copy + 'static,
    on_run: impl Fn(PaletteCommand, &mut T, &mut Window, &mut Context<T>) + Copy + 'static,
    on_close: impl Fn(&mut T, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let is_dark = is_dark_theme(cx.theme());
    let divider = if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.09)
    };
    let hover_bg = if is_dark {
        white().opacity(0.08)
    } else {
        black().opacity(0.06)
    };
    let selected_bg = if is_dark {
        white().opacity(0.11)
    } else {
        black().opacity(0.085)
    };
    let query = search.read(cx).value();
    let matches = filtered_commands(&query);
    let active_index = if matches.is_empty() {
        0
    } else {
        selected_index.min(matches.len() - 1)
    };
    let active_cmd = matches.get(active_index).copied();

    let mut list = div().flex().flex_col().gap(px(2.)).p(px(6.));
    if matches.is_empty() {
        list = list.child(
            div()
                .px_3()
                .py_4()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child("No matching commands."),
        );
    } else {
        for (idx, cmd) in matches.into_iter().enumerate() {
            let is_selected = idx == active_index;
            list = list.child(
                div()
                    .id(format!("cmdk-item-{idx}"))
                    .cursor_pointer()
                    .h(px(32.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .bg(if is_selected {
                        selected_bg
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .hover(move |s| s.bg(if is_selected { selected_bg } else { hover_bg }))
                    .active(move |s| s.bg(selected_bg))
                    .on_click(cx.listener(move |this, _, window, cx| on_run(cmd, this, window, cx)))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_medium()
                            .text_color(cx.theme().foreground)
                            .truncate()
                            .child(cmd.label()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .flex_shrink_0()
                            .when(!cmd.shortcut().is_empty(), |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .whitespace_nowrap()
                                        .px(px(4.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .bg(cx.theme().background)
                                        .text_size(px(10.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(cmd.shortcut()),
                                )
                            })
                            .when(is_selected, |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .whitespace_nowrap()
                                        .px(px(4.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .bg(cx.theme().background)
                                        .text_size(px(10.))
                                        .text_color(cx.theme().muted_foreground)
                                        .child("↵"),
                                )
                            }),
                    ),
            );
        }
    }

    let box_el = div()
        .occlude()
        .relative()
        .w(px(500.))
        .max_w_full()
        .rounded(px(12.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            match event.keystroke.key.as_str() {
                "down" => {
                    on_move(1, this, cx);
                    cx.stop_propagation();
                }
                "up" => {
                    on_move(-1, this, cx);
                    cx.stop_propagation();
                }
                "enter" => {
                    if let Some(cmd) = active_cmd {
                        on_run(cmd, this, window, cx);
                        cx.stop_propagation();
                    }
                }
                _ => {}
            }
        }))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(divider)
                .child(Input::new(search)),
        )
        .child(div().max_h(px(300.)).overflow_y_scrollbar().child(list));

    div()
        .occlude()
        .id("cmdk-backdrop")
        .absolute()
        .inset_0()
        .bg(modal_scrim_color(is_dark))
        .flex()
        .items_start()
        .justify_center()
        .pt(px(88.))
        .px_6()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, _, cx| on_close(this, cx)))
        .child(animate_sheet_enter("cmdk-box-enter", box_el))
}

#[cfg(test)]
mod tests {
    use super::{PaletteCommand, filtered_commands, step_selection};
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
    fn filtered_commands_and_arrow_stepping_wrap_cleanly() {
        assert_eq!(filtered_commands("").len(), PaletteCommand::ALL.len());
        assert_eq!(
            filtered_commands("properties"),
            vec![PaletteCommand::ProjectProperties]
        );
        assert!(filtered_commands("zzzz-no-match").is_empty());

        assert_eq!(step_selection(0, 0, 1), 0);
        assert_eq!(step_selection(0, 3, -1), 2);
        assert_eq!(step_selection(2, 3, 1), 0);
        assert_eq!(step_selection(9, 3, 1), 0);
    }
}
