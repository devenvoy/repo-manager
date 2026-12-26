use crate::styles::AccentPreset;
use crate::workspace::WorkspaceProject;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

/// Settings used by the desktop application.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub snapshot_path: String,
    pub include_prereleases: bool,
    pub show_archived: bool,
    pub installer_extension: String,
    pub appearance: Appearance,
    pub accent: AccentPreset,
    pub terms_accepted: bool,
    pub applications_dir: String,
    pub library_dir: String,
    pub start_view: StartView,
    pub hub_view_mode: HubViewMode,
    pub hub_display_mode: HubDisplayMode,
    pub projects: Vec<WorkspaceProject>,
    #[serde(default)]
    pub auto_fetch_projects: std::collections::HashSet<u128>,
    #[serde(default)]
    pub auto_refresh_stale_index_projects: std::collections::HashSet<u128>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum StartView {
    AppStore,
    #[default]
    ProjectHub,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HubViewMode {
    #[default]
    Grouped,
    Flat,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HubDisplayMode {
    #[default]
    Grid,
    List,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    System,
    Light,
    #[default]
    Dark,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            snapshot_path: String::new(),
            include_prereleases: true,
            show_archived: false,
            installer_extension: "dmg".into(),
            appearance: Appearance::Dark,
            accent: AccentPreset::Mono,
            terms_accepted: false,
            applications_dir: "~/Applications".into(),
            library_dir: default_library_dir_string(),
            start_view: StartView::ProjectHub,
            hub_view_mode: HubViewMode::Grouped,
            hub_display_mode: HubDisplayMode::Grid,
            projects: Vec::new(),
            auto_fetch_projects: std::collections::HashSet::new(),
            auto_refresh_stale_index_projects: std::collections::HashSet::new(),
        }
    }
}

impl Settings {
    pub fn is_auto_fetch_enabled(&self, project_id: u128) -> bool {
        self.auto_fetch_projects.contains(&project_id)
    }

    pub fn is_auto_refresh_stale_index_enabled(&self, project_id: u128) -> bool {
        self.auto_refresh_stale_index_projects.contains(&project_id)
    }
}

pub fn default_library_dir_string() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library/Application Support/Release Desk")
                .to_string_lossy()
                .to_string();
        }
    }
    "~/.local/share/release-desk".to_string()
}

pub fn settings_path() -> io::Result<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))?;
        Ok(PathBuf::from(home).join("Library/Application Support/Release Desk/settings.json"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return Ok(PathBuf::from(xdg).join("release-desk/settings.json"));
        }
        let home = std::env::var_os("HOME")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))?;
        Ok(PathBuf::from(home).join(".config/release-desk/settings.json"))
    }
}

pub fn load() -> Result<Settings, String> {
    let path = settings_path().map_err(|e| format!("Cannot locate settings: {e}"))?;
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(e) => return Err(format!("Cannot read {}: {e}", path.display())),
    };
    serde_json::from_str(&text).map_err(|e| format!("Invalid {}: {e}", path.display()))
}

pub fn save(settings: &Settings) -> Result<(), String> {
    let path = settings_path().map_err(|e| format!("Cannot locate settings: {e}"))?;
    let parent = path
        .parent()
        .ok_or_else(|| "Settings path has no parent directory".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    let bytes = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, bytes).map_err(|e| format!("Cannot write {}: {e}", temp.display()))?;
    fs::rename(&temp, &path).map_err(|e| format!("Cannot save {}: {e}", path.display()))
}

pub fn normalized_extension(input: &str) -> Result<String, String> {
    let value = input.trim().trim_start_matches('.').to_ascii_lowercase();
    if value.is_empty() || value.len() > 12 || !value.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Installer extension must contain 1–12 letters or digits".into());
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_is_validated() {
        assert_eq!(normalized_extension(" .DMG ").unwrap(), "dmg");
        assert!(normalized_extension("../zip").is_err());
        assert!(normalized_extension("").is_err());
    }

    #[test]
    fn appearance_and_accent_defaults_and_serde_are_compatible() {
        let defaults = Settings::default();
        assert_eq!(defaults.appearance, Appearance::default());
        assert_eq!(defaults.appearance, Appearance::Dark);
        assert_eq!(defaults.accent, AccentPreset::default());
        assert_eq!(defaults.accent, AccentPreset::Mono);

        // Missing fields fall back to defaults for older settings files.
        let minimal: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(minimal.appearance, Appearance::Dark);
        assert_eq!(minimal.accent, AccentPreset::Mono);
        assert_eq!(minimal.hub_display_mode, HubDisplayMode::Grid);

        for mode in [HubDisplayMode::Grid, HubDisplayMode::List] {
            let json = serde_json::to_string(&mode).unwrap();
            assert_eq!(serde_json::from_str::<HubDisplayMode>(&json).unwrap(), mode);
        }

        for appearance in [Appearance::System, Appearance::Light, Appearance::Dark] {
            let json = serde_json::to_string(&appearance).unwrap();
            assert_eq!(
                serde_json::from_str::<Appearance>(&json).unwrap(),
                appearance
            );
        }

        for preset in AccentPreset::BUILTINS
            .into_iter()
            .chain([AccentPreset::Custom(0xD97745)])
        {
            let json = serde_json::to_string(&preset).unwrap();
            assert_eq!(serde_json::from_str::<AccentPreset>(&json).unwrap(), preset);
        }
    }
}
