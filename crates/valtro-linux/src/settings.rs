//! Linux `~/.config/valtro/settings.json` & `~/.config/autostart/valtro.desktop`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinuxSettings {
    pub hover_to_open: bool,
    pub autostart: bool,
    pub use_24h: bool,
}

impl Default for LinuxSettings {
    fn default() -> Self {
        Self { hover_to_open: false, autostart: false, use_24h: false }
    }
}

pub fn config_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        PathBuf::from(xdg).join("valtro")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".config/valtro")
    } else {
        std::env::temp_dir().join("valtro-linux")
    }
}

pub fn desktop_entry(exe: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Valtro\nExec={exe}\nX-GNOME-Autostart-enabled=true\nTerminal=false\n"
    )
}
