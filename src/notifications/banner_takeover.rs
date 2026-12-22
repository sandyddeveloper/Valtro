//! Suppresses native Windows 10/11 toast banners per-app (`ShowBanner = 0`) while keeping
//! `Enabled = 1` so `UserNotificationListener` still receives every notification.
//! Saves original values to `notif_banner_backup.json` so disabling or uninstalling restores them.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, RegCloseKey, RegDeleteValueW, RegEnumKeyExW,
    RegOpenKeyExW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::config::data_dir;
use crate::controls::registry::read_number;
use crate::{kept, log};

const SETTINGS_ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BannerBackup {
    /// Map of `AUMID -> previous ShowBanner DWORD (None means value did not exist)`.
    pub previous: BTreeMap<String, Option<u32>>,
}

fn backup_path() -> PathBuf {
    data_dir().join("notif_banner_backup.json")
}

/// Synchronizes Windows' per-app `ShowBanner` flags with `replace_windows_banners`.
pub fn sync(enabled: bool) {
    if enabled {
        suppress_all_known();
    } else {
        restore_all();
    }
}

/// Suppresses the native banner for a single newly observed app if takeover is active.
pub fn suppress_app_if_active(aumid: &str) {
    if !crate::taskbar::pins::valid_app_id(aumid) {
        return;
    }
    let path = backup_path();
    let mut backup: BannerBackup = kept::load(&path);
    if backup.previous.contains_key(aumid) {
        return;
    }
    if suppress_one(aumid, &mut backup) {
        let _ = kept::save(&path, &backup);
    }
}

fn suppress_all_known() {
    let path = backup_path();
    let mut backup: BannerBackup = kept::load(&path);
    let mut changed = false;
    for aumid in enum_app_keys() {
        if !crate::taskbar::pins::valid_app_id(&aumid) {
            continue;
        }
        changed |= suppress_one(&aumid, &mut backup);
    }
    if changed {
        if let Err(e) = kept::save(&path, &backup) {
            log::debug(&format!("saving banner backup failed: {e}"));
        }
    }
}

fn suppress_one(aumid: &str, backup: &mut BannerBackup) -> bool {
    let key_str = format!(r"{SETTINGS_ROOT}\{aumid}");
    let key = HSTRING::from(key_str);
    // Respect apps the user explicitly turned off completely in Windows.
    if read_number(PCWSTR(key.as_ptr()), w!("Enabled")) == Some(0) {
        return false;
    }
    let prev = read_number(PCWSTR(key.as_ptr()), w!("ShowBanner"));
    if prev == Some(0) && !backup.previous.contains_key(aumid) {
        return false;
    }
    let mut changed = false;
    if !backup.previous.contains_key(aumid) {
        backup.previous.insert(aumid.to_string(), prev);
        changed = true;
    }
    if prev != Some(0) {
        let zero: u32 = 0;
        let _ = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &key,
                w!("ShowBanner"),
                REG_DWORD.0,
                Some((&raw const zero).cast()),
                size_of::<u32>() as u32,
            )
        };
    }
    changed
}

/// Restores every app's original `ShowBanner` value and removes the backup file.
pub fn restore_all() {
    let path = backup_path();
    if !path.is_file() {
        return;
    }
    let backup: BannerBackup = kept::load(&path);
    for (aumid, prev) in &backup.previous {
        let key = HSTRING::from(format!(r"{SETTINGS_ROOT}\{aumid}"));
        match prev {
            Some(v) => {
                let _ = unsafe {
                    RegSetKeyValueW(
                        HKEY_CURRENT_USER,
                        &key,
                        w!("ShowBanner"),
                        REG_DWORD.0,
                        Some((v as *const u32).cast()),
                        size_of::<u32>() as u32,
                    )
                };
            }
            None => {
                let mut hkey = HKEY::default();
                if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &key, None, KEY_WRITE, &mut hkey) }.is_ok() {
                    let _ = unsafe { RegDeleteValueW(hkey, w!("ShowBanner")) };
                    let _ = unsafe { RegCloseKey(hkey) };
                }
            }
        }
    }
    let _ = std::fs::remove_file(path);
}

fn enum_app_keys() -> Vec<String> {
    let mut out = Vec::new();
    let mut hkey = HKEY::default();
    let root = HSTRING::from(SETTINGS_ROOT);
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &root, None, KEY_READ, &mut hkey) }.is_err() {
        return out;
    }
    let mut idx = 0u32;
    let mut buf = [0u16; 260];
    loop {
        let mut len = buf.len() as u32;
        let st = unsafe { RegEnumKeyExW(hkey, idx, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) };
        if st.is_err() {
            break;
        }
        out.push(String::from_utf16_lossy(&buf[..len as usize]));
        idx += 1;
    }
    let _ = unsafe { RegCloseKey(hkey) };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_serializes_none_and_previous_values() {
        let mut b = BannerBackup::default();
        b.previous.insert("Chrome".into(), None);
        b.previous.insert("Teams".into(), Some(1));
        let json = serde_json::to_string(&b).unwrap();
        let back: BannerBackup = serde_json::from_str(&json).unwrap();
        assert_eq!(back, b);
    }
}
