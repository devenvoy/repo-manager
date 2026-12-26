//! Cross-platform native application menu bar and keyboard shortcuts.

use gpui_kit::base::GlobalState;
use gpui_kit::component::input::{Copy, Cut, Paste, SelectAll};
use gpui_kit::{App, KeyBinding, Menu, MenuItem, OsAction, actions};

actions!(
    release_desk,
    [
        QuitApp,
        CloseWindow,
        OpenSettings,
        NewProject,
        CheckForUpdates,
        ImportRepositories,
        RefreshIcons,
        ToggleUpdateQueue,
        ToggleSidebar,
        ToggleAppearance,
        NavProjectHub,
        NavAppStore,
        NavSettings,
        GoBack,
        GoForward,
        DismissDialog,
        OpenCommandPalette,
    ]
);

/// Single source of truth for platform-aware keyboard shortcut display labels and key bindings.
pub mod shortcuts {
    #[cfg(target_os = "macos")]
    pub const SETTINGS: &str = "⌘,";
    #[cfg(not(target_os = "macos"))]
    pub const SETTINGS: &str = "Ctrl+,";

    #[cfg(target_os = "macos")]
    pub const COMMAND_PALETTE: &str = "⌘K";
    #[cfg(not(target_os = "macos"))]
    pub const COMMAND_PALETTE: &str = "Ctrl+K";

    #[cfg(target_os = "macos")]
    pub const ACTIVITY: &str = "⌘J";
    #[cfg(not(target_os = "macos"))]
    pub const ACTIVITY: &str = "Ctrl+J";

    #[cfg(target_os = "macos")]
    pub const NEW_PROJECT: &str = "⌘N";
    #[cfg(not(target_os = "macos"))]
    pub const NEW_PROJECT: &str = "Ctrl+N";

    #[cfg(target_os = "macos")]
    pub const BACK: &str = "⌘[";
    #[cfg(not(target_os = "macos"))]
    pub const BACK: &str = "Alt+←";

    #[cfg(target_os = "macos")]
    pub const FORWARD: &str = "⌘]";
    #[cfg(not(target_os = "macos"))]
    pub const FORWARD: &str = "Alt+→";

    #[cfg(target_os = "macos")]
    pub const TOGGLE_SIDEBAR: &str = "⌘\\";
    #[cfg(not(target_os = "macos"))]
    pub const TOGGLE_SIDEBAR: &str = "Ctrl+\\";

    #[cfg(target_os = "macos")]
    pub const NAV_PROJECT_HUB: &str = "⌘1";
    #[cfg(not(target_os = "macos"))]
    pub const NAV_PROJECT_HUB: &str = "Ctrl+1";

    #[cfg(target_os = "macos")]
    pub const NAV_APP_STORE: &str = "⌘2";
    #[cfg(not(target_os = "macos"))]
    pub const NAV_APP_STORE: &str = "Ctrl+2";

    #[cfg(target_os = "macos")]
    pub const CHECK_UPDATES: &str = "⌘R";
    #[cfg(not(target_os = "macos"))]
    pub const CHECK_UPDATES: &str = "Ctrl+R";

    #[cfg(target_os = "macos")]
    pub const IMPORT_REPOSITORIES: &str = "⌘I";
    #[cfg(not(target_os = "macos"))]
    pub const IMPORT_REPOSITORIES: &str = "Ctrl+I";

    #[cfg(target_os = "macos")]
    pub const REFRESH_ICONS: &str = "⇧⌘R";
    #[cfg(not(target_os = "macos"))]
    pub const REFRESH_ICONS: &str = "Ctrl+Shift+R";

    #[cfg(target_os = "macos")]
    pub const TOGGLE_APPEARANCE: &str = "⇧⌘T";
    #[cfg(not(target_os = "macos"))]
    pub const TOGGLE_APPEARANCE: &str = "Ctrl+Shift+T";

    #[cfg(target_os = "macos")]
    pub const CLOSE_WINDOW: &str = "⌘W";
    #[cfg(not(target_os = "macos"))]
    pub const CLOSE_WINDOW: &str = "Ctrl+W";

    #[cfg(target_os = "macos")]
    pub const QUIT: &str = "⌘Q";
    #[cfg(not(target_os = "macos"))]
    pub const QUIT: &str = "Ctrl+Q";

    /// Raw GPUI keystroke strings registered by [`super::install`].
    pub mod keys {
        #[cfg(target_os = "macos")]
        pub const SETTINGS: &str = "cmd-,";
        #[cfg(not(target_os = "macos"))]
        pub const SETTINGS: &str = "ctrl-,";

        #[cfg(target_os = "macos")]
        pub const COMMAND_PALETTE: &str = "cmd-k";
        #[cfg(not(target_os = "macos"))]
        pub const COMMAND_PALETTE: &str = "ctrl-k";

        #[cfg(target_os = "macos")]
        pub const ACTIVITY: &str = "cmd-j";
        #[cfg(not(target_os = "macos"))]
        pub const ACTIVITY: &str = "ctrl-j";

        #[cfg(target_os = "macos")]
        pub const NEW_PROJECT: &str = "cmd-n";
        #[cfg(not(target_os = "macos"))]
        pub const NEW_PROJECT: &str = "ctrl-n";

        #[cfg(target_os = "macos")]
        pub const BACK: &str = "cmd-[";
        #[cfg(not(target_os = "macos"))]
        pub const BACK: &str = "alt-left";

        #[cfg(target_os = "macos")]
        pub const FORWARD: &str = "cmd-]";
        #[cfg(not(target_os = "macos"))]
        pub const FORWARD: &str = "alt-right";

        #[cfg(target_os = "macos")]
        pub const TOGGLE_SIDEBAR: &str = "cmd-\\";
        #[cfg(not(target_os = "macos"))]
        pub const TOGGLE_SIDEBAR: &str = "ctrl-\\";

        #[cfg(target_os = "macos")]
        pub const NAV_PROJECT_HUB: &str = "cmd-1";
        #[cfg(not(target_os = "macos"))]
        pub const NAV_PROJECT_HUB: &str = "ctrl-1";

        #[cfg(target_os = "macos")]
        pub const NAV_APP_STORE: &str = "cmd-2";
        #[cfg(not(target_os = "macos"))]
        pub const NAV_APP_STORE: &str = "ctrl-2";

        #[cfg(target_os = "macos")]
        pub const CHECK_UPDATES: &str = "cmd-r";
        #[cfg(not(target_os = "macos"))]
        pub const CHECK_UPDATES: &str = "ctrl-r";

        #[cfg(target_os = "macos")]
        pub const IMPORT_REPOSITORIES: &str = "cmd-i";
        #[cfg(not(target_os = "macos"))]
        pub const IMPORT_REPOSITORIES: &str = "ctrl-i";

        #[cfg(target_os = "macos")]
        pub const REFRESH_ICONS: &str = "cmd-shift-r";
        #[cfg(not(target_os = "macos"))]
        pub const REFRESH_ICONS: &str = "ctrl-shift-r";

        #[cfg(target_os = "macos")]
        pub const TOGGLE_APPEARANCE: &str = "cmd-shift-t";
        #[cfg(not(target_os = "macos"))]
        pub const TOGGLE_APPEARANCE: &str = "ctrl-shift-t";

        #[cfg(target_os = "macos")]
        pub const CLOSE_WINDOW: &str = "cmd-w";
        #[cfg(not(target_os = "macos"))]
        pub const CLOSE_WINDOW: &str = "ctrl-w";

        #[cfg(target_os = "macos")]
        pub const QUIT: &str = "cmd-q";
        #[cfg(not(target_os = "macos"))]
        pub const QUIT: &str = "ctrl-q";
    }
}

/// Builds the cross-platform menu bar items and registers global + workspace keybindings.
pub fn install(cx: &mut App) {
    use shortcuts::keys;

    cx.bind_keys([
        KeyBinding::new(keys::QUIT, QuitApp, None),
        KeyBinding::new(keys::CLOSE_WINDOW, CloseWindow, Some("ReleaseDesk")),
        KeyBinding::new(keys::SETTINGS, OpenSettings, Some("ReleaseDesk")),
        KeyBinding::new(keys::NEW_PROJECT, NewProject, Some("ReleaseDesk")),
        KeyBinding::new(keys::CHECK_UPDATES, CheckForUpdates, Some("ReleaseDesk")),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("f5", CheckForUpdates, Some("ReleaseDesk")),
        KeyBinding::new(
            keys::IMPORT_REPOSITORIES,
            ImportRepositories,
            Some("ReleaseDesk"),
        ),
        KeyBinding::new(keys::REFRESH_ICONS, RefreshIcons, Some("ReleaseDesk")),
        KeyBinding::new(keys::ACTIVITY, ToggleUpdateQueue, Some("ReleaseDesk")),
        KeyBinding::new(keys::TOGGLE_SIDEBAR, ToggleSidebar, Some("ReleaseDesk")),
        KeyBinding::new(
            keys::TOGGLE_APPEARANCE,
            ToggleAppearance,
            Some("ReleaseDesk"),
        ),
        KeyBinding::new(keys::NAV_PROJECT_HUB, NavProjectHub, Some("ReleaseDesk")),
        KeyBinding::new(keys::NAV_APP_STORE, NavAppStore, Some("ReleaseDesk")),
        KeyBinding::new(keys::BACK, GoBack, Some("ReleaseDesk")),
        KeyBinding::new(keys::FORWARD, GoForward, Some("ReleaseDesk")),
        KeyBinding::new("escape", DismissDialog, Some("ReleaseDesk")),
        KeyBinding::new(
            keys::COMMAND_PALETTE,
            OpenCommandPalette,
            Some("ReleaseDesk"),
        ),
        KeyBinding::new(keys::CLOSE_WINDOW, CloseWindow, Some("SettingsWindow")),
        KeyBinding::new("escape", DismissDialog, Some("SettingsWindow")),
    ]);

    cx.on_action(|_: &QuitApp, cx| cx.quit());

    let menus = build_menus(cfg!(target_os = "macos"));
    let owned: Vec<_> = menus
        .iter()
        .map(|m| {
            Menu {
                name: m.name.clone(),
                items: m.items.iter().map(clone_menu_item).collect(),
                disabled: m.disabled,
            }
            .owned()
        })
        .collect();
    cx.set_menus(menus);
    GlobalState::init(cx);
    GlobalState::global_mut(cx).set_app_menus(owned);
}

fn build_menus(is_macos: bool) -> Vec<Menu> {
    let mut menus = if is_macos {
        // Follow macOS HIG: keep app-wide Preferences/Quit in the App menu and document/window commands in File.
        vec![
            Menu::new("Release Desk").items([
                MenuItem::action("Settings…", OpenSettings),
                MenuItem::separator(),
                MenuItem::action("Quit Release Desk", QuitApp),
            ]),
            Menu::new("File").items([
                MenuItem::action("New Project…", NewProject),
                MenuItem::action("Import Local Repositories…", ImportRepositories),
                MenuItem::separator(),
                MenuItem::action("Close Window", CloseWindow),
            ]),
        ]
    } else {
        vec![Menu::new("File").items([
            MenuItem::action("New Project…", NewProject),
            MenuItem::action("Import Local Repositories…", ImportRepositories),
            MenuItem::separator(),
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
            MenuItem::action("Exit", QuitApp),
        ])]
    };

    menus.extend([
        Menu::new("Edit").items([
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::separator(),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([
            MenuItem::action("Projects", NavProjectHub),
            MenuItem::action("App Store", NavAppStore),
            MenuItem::separator(),
            MenuItem::action("Back", GoBack),
            MenuItem::action("Forward", GoForward),
            MenuItem::separator(),
            MenuItem::action("Command Palette…", OpenCommandPalette),
            MenuItem::action("Toggle Sidebar", ToggleSidebar),
            MenuItem::action("Toggle Theme", ToggleAppearance),
        ]),
        Menu::new("Tools").items([
            MenuItem::action("Check for Updates", CheckForUpdates),
            MenuItem::action("Recreate Repository Icons", RefreshIcons),
        ]),
        Menu::new("Window").items([MenuItem::action("Activity", ToggleUpdateQueue)]),
    ]);

    menus
}

fn clone_menu_item(item: &MenuItem) -> MenuItem {
    match item {
        MenuItem::Separator => MenuItem::Separator,
        MenuItem::Submenu(sub) => MenuItem::Submenu(Menu {
            name: sub.name.clone(),
            items: sub.items.iter().map(clone_menu_item).collect(),
            disabled: sub.disabled,
        }),
        MenuItem::SystemMenu(sys) => MenuItem::os_submenu(sys.name.clone(), sys.menu_type),
        MenuItem::Action {
            name,
            action,
            os_action,
            checked,
            disabled,
        } => MenuItem::Action {
            name: name.clone(),
            action: action.boxed_clone(),
            os_action: *os_action,
            checked: *checked,
            disabled: *disabled,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action_labels(menu: &Menu) -> Vec<&str> {
        menu.items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.as_ref()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn shortcuts_are_populated_for_current_platform() {
        for label in [
            shortcuts::SETTINGS,
            shortcuts::COMMAND_PALETTE,
            shortcuts::ACTIVITY,
            shortcuts::NEW_PROJECT,
            shortcuts::BACK,
            shortcuts::FORWARD,
            shortcuts::TOGGLE_SIDEBAR,
        ] {
            assert!(!label.is_empty());
        }
    }

    #[test]
    fn shortcut_labels_and_keys_match_platform_conventions() {
        let pairs = [
            (shortcuts::SETTINGS, shortcuts::keys::SETTINGS),
            (shortcuts::COMMAND_PALETTE, shortcuts::keys::COMMAND_PALETTE),
            (shortcuts::ACTIVITY, shortcuts::keys::ACTIVITY),
            (shortcuts::NEW_PROJECT, shortcuts::keys::NEW_PROJECT),
            (shortcuts::BACK, shortcuts::keys::BACK),
            (shortcuts::FORWARD, shortcuts::keys::FORWARD),
            (shortcuts::TOGGLE_SIDEBAR, shortcuts::keys::TOGGLE_SIDEBAR),
            (shortcuts::NAV_PROJECT_HUB, shortcuts::keys::NAV_PROJECT_HUB),
            (shortcuts::NAV_APP_STORE, shortcuts::keys::NAV_APP_STORE),
            (shortcuts::CHECK_UPDATES, shortcuts::keys::CHECK_UPDATES),
            (
                shortcuts::IMPORT_REPOSITORIES,
                shortcuts::keys::IMPORT_REPOSITORIES,
            ),
            (shortcuts::REFRESH_ICONS, shortcuts::keys::REFRESH_ICONS),
            (
                shortcuts::TOGGLE_APPEARANCE,
                shortcuts::keys::TOGGLE_APPEARANCE,
            ),
            (shortcuts::CLOSE_WINDOW, shortcuts::keys::CLOSE_WINDOW),
            (shortcuts::QUIT, shortcuts::keys::QUIT),
        ];
        for (label, key) in pairs {
            assert!(!label.is_empty());
            assert!(!key.is_empty());
            #[cfg(target_os = "macos")]
            {
                assert!(label.contains('⌘'), "macOS label {label} must show ⌘");
                assert!(key.starts_with("cmd-"), "macOS key {key} must use cmd");
            }
            #[cfg(not(target_os = "macos"))]
            {
                assert!(
                    label.contains("Ctrl+") || label.contains("Alt+"),
                    "desktop label {label} must name Ctrl/Alt"
                );
                assert!(
                    key.starts_with("ctrl-") || key.starts_with("alt-"),
                    "desktop key {key} must use ctrl/alt"
                );
            }
        }
    }

    #[test]
    fn macos_menus_have_no_duplicate_quit_close_or_settings() {
        let menus = build_menus(true);
        let names: Vec<&str> = menus.iter().map(|m| m.name.as_ref()).collect();
        assert_eq!(
            names,
            vec!["Release Desk", "File", "Edit", "View", "Tools", "Window"]
        );

        let app_labels = action_labels(&menus[0]);
        assert_eq!(app_labels, vec!["Settings…", "Quit Release Desk"]);
        let file_labels = action_labels(&menus[1]);
        assert_eq!(
            file_labels,
            vec!["New Project…", "Import Local Repositories…", "Close Window"]
        );

        let all_labels: Vec<&str> = menus.iter().flat_map(action_labels).collect();
        assert_eq!(
            all_labels
                .iter()
                .filter(|&&l| l == "Quit Release Desk")
                .count(),
            1
        );
        assert_eq!(
            all_labels.iter().filter(|&&l| l == "Close Window").count(),
            1
        );
        assert_eq!(
            all_labels
                .iter()
                .filter(|&&l| l.contains("Settings"))
                .count(),
            1
        );
        assert!(all_labels.contains(&"Command Palette…"));
        assert!(all_labels.contains(&"Toggle Sidebar"));
        assert!(all_labels.contains(&"Activity"));
        assert_ne!(shortcuts::REFRESH_ICONS, "Ctrl+Shift+I");
        assert_ne!(shortcuts::REFRESH_ICONS, "⇧⌘I");
    }

    #[test]
    fn windows_linux_menus_have_clean_single_entries() {
        let menus = build_menus(false);
        let names: Vec<&str> = menus.iter().map(|m| m.name.as_ref()).collect();
        assert_eq!(names, vec!["File", "Edit", "View", "Tools", "Window"]);

        let all_labels: Vec<&str> = menus.iter().flat_map(action_labels).collect();
        assert_eq!(all_labels.iter().filter(|&&l| l == "Exit").count(), 1);
        assert_eq!(
            all_labels.iter().filter(|&&l| l == "Close Window").count(),
            1
        );
        assert_eq!(
            all_labels
                .iter()
                .filter(|&&l| l.contains("Settings"))
                .count(),
            1
        );
        assert!(all_labels.contains(&"Command Palette…"));
        assert!(all_labels.contains(&"Toggle Sidebar"));
        assert!(all_labels.contains(&"Activity"));
        assert_ne!(shortcuts::REFRESH_ICONS, "Ctrl+Shift+I");
        assert_ne!(shortcuts::REFRESH_ICONS, "⇧⌘I");
    }
}
