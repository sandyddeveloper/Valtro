//! Phone connectivity (`[phone]`) configuration section.

use serde::Deserialize;

pub const DEFAULT_CTRL_PORT: u16 = 41821;
pub const DEFAULT_FILE_PORT: u16 = 41822;
pub const DEFAULT_DISC_PORT: u16 = 41820;

/// Configuration for same-Wi-Fi mobile sync, notifications, calling, and file sharing.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PhoneCfg {
    pub enabled: bool,
    pub notifications: bool,
    pub call_popups: bool,
    pub clipboard_sync: bool,
    pub auto_accept_files: bool,
    pub auto_open_files: bool,
    pub discovery: bool,
    pub dock_status: bool,
    pub port: u16,
    pub transfer_port: u16,
    pub download_dir: String,
}

impl Default for PhoneCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            notifications: true,
            call_popups: true,
            clipboard_sync: false,
            auto_accept_files: true,
            auto_open_files: false,
            discovery: true,
            dock_status: true,
            port: DEFAULT_CTRL_PORT,
            transfer_port: DEFAULT_FILE_PORT,
            download_dir: String::new(),
        }
    }
}
