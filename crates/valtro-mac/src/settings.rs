//! Persistent macOS settings & Todo storage in `~/Library/Application Support/Valtro`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MacSettings {
    pub hover_to_open: bool,
    pub autostart: bool,
    pub use_24h: bool,
    pub new_year_banner: bool,
    #[serde(default)]
    pub dock_enabled: bool,
    #[serde(default)]
    pub wheel_enabled: bool,
    #[serde(default)]
    pub sticky_enabled: bool,
}

impl Default for MacSettings {
    fn default() -> Self {
        Self {
            hover_to_open: false,
            autostart: false,
            use_24h: false,
            new_year_banner: true,
            dock_enabled: false,
            wheel_enabled: false,
            sticky_enabled: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TodoItem {
    pub title: String,
    pub done: bool,
}

pub fn data_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join("Library/Application Support/Valtro")
    } else {
        std::env::temp_dir().join("ValtroMac")
    }
}

pub fn load_settings() -> MacSettings {
    let p = data_dir().join("settings.json");
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_settings(cfg: &MacSettings) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(dir.join("settings.json"), json);
    }
}

pub fn load_todos() -> Vec<TodoItem> {
    let p = data_dir().join("todos.json");
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| {
            vec![
                TodoItem { title: "Check daily calendar".into(), done: false },
                TodoItem { title: "Review tasks & focus timer".into(), done: false },
                TodoItem { title: "Drink water".into(), done: true },
            ]
        })
}

pub fn save_todos(items: &[TodoItem]) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let _ = std::fs::write(dir.join("todos.json"), json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_json() {
        let s = MacSettings {
            hover_to_open: true,
            autostart: true,
            use_24h: true,
            new_year_banner: false,
            dock_enabled: true,
            wheel_enabled: true,
            sticky_enabled: true,
        };
        let j = serde_json::to_string(&s).unwrap();
        let back: MacSettings = serde_json::from_str(&j).unwrap();
        assert_eq!(s, back);
    }
}
