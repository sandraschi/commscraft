use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::skins::SkinKind;

/// Non-secret desktop UI preferences persisted to `ui.json` in the per-user app data dir (`%LOCALAPPDATA%\commscraft` on Windows).
/// Never stores tokens, passwords, or API keys.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiPrefs {
    pub skin: String,
    pub zoom_factor: f32,
    #[serde(default = "on")]
    pub autostart_listeners: bool,
    #[serde(default = "on")]
    pub desktop_notifications: bool,
}

fn on() -> bool {
    true
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            skin: "slate_dark".to_string(),
            zoom_factor: 1.0,
            autostart_listeners: true,
            desktop_notifications: true,
        }
    }
}

impl UiPrefs {
    pub fn skin_kind(&self) -> SkinKind {
        match self.skin.as_str() {
            "crisp_light" => SkinKind::CrispLight,
            "midnight_indigo" => SkinKind::MidnightIndigo,
            "warm_sand" => SkinKind::WarmSand,
            _ => SkinKind::SlateDark,
        }
    }

    pub fn set_skin_kind(&mut self, skin: SkinKind) {
        self.skin = match skin {
            SkinKind::SlateDark => "slate_dark".to_string(),
            SkinKind::CrispLight => "crisp_light".to_string(),
            SkinKind::MidnightIndigo => "midnight_indigo".to_string(),
            SkinKind::WarmSand => "warm_sand".to_string(),
        };
    }

    pub fn load() -> Self {
        let Some(path) = prefs_path() else {
            return Self::default();
        };
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        let mut parsed: Self = serde_json::from_str(&raw).unwrap_or_default();
        parsed.zoom_factor = parsed.zoom_factor.clamp(0.6, 2.5);
        parsed
    }

    pub fn save(&self) {
        let Some(path) = prefs_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(raw) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, raw);
        }
    }
}

fn prefs_path() -> Option<PathBuf> {
    commscraft_core::config::app_data_dir().map(|base| base.join("ui.json"))
}
