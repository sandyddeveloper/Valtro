//! Per-user Windows sign-in registration via `HKCU\...\Run`.

use std::path::Path;

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegDeleteKeyValueW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE: PCWSTR = w!("PixelPerch");

/// Encapsulates management of the Windows per-user Run registry key.
pub struct AutoStartManager;

impl AutoStartManager {
    /// Builds the quoted sign-in command line for `exe`.
    pub fn build_command(exe: &Path) -> String {
        format!("\"{}\" {}", exe.display(), crate::launch::SIGN_IN)
    }

    /// Returns true if the stored Run entry differs from `desired`.
    pub fn needs_update(current: &Option<String>, desired: &Option<String>) -> bool {
        current != desired
    }

    /// Enables or disables automatic startup for the current user.
    pub fn set_enabled(enabled: bool) -> windows::core::Result<()> {
        if crate::store::STORE {
            crate::store::start_with_windows(enabled);
            return Ok(());
        }
        let exe = std::env::current_exe()
            .map_err(|err| windows::core::Error::new(windows::core::HRESULT(-1), err.to_string()))?;
        let desired = enabled.then(|| Self::build_command(&exe));
        let current = Self::read_current();
        if !Self::needs_update(&current, &desired) {
            return Ok(());
        }
        Self::write_entry(desired.as_deref())
    }

    /// Removes the Run entry during uninstall.
    pub fn remove_entry() -> windows::core::Result<()> {
        if Self::read_current().is_none() {
            return Ok(());
        }
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE) }.ok()
    }

    fn write_entry(command: Option<&str>) -> windows::core::Result<()> {
        unsafe {
            let mut key = HKEY::default();
            RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, KEY_SET_VALUE | KEY_QUERY_VALUE, &mut key).ok()?;
            let result = match command {
                Some(cmd) => {
                    let wide: Vec<u8> = cmd.encode_utf16().chain([0]).flat_map(|u| u.to_le_bytes()).collect();
                    RegSetValueExW(key, VALUE, None, REG_SZ, Some(&wide)).ok()
                }
                None => RegDeleteValueW(key, VALUE).ok(),
            };
            let _ = RegCloseKey(key);
            result
        }
    }

    fn read_current() -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                VALUE,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut len),
            )
        };
        if status.is_err() {
            return None;
        }
        let count = (len as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..count]))
    }
}

pub fn run_command(exe: &Path) -> String {
    AutoStartManager::build_command(exe)
}

pub fn needs_update(current: &Option<String>, want: &Option<String>) -> bool {
    AutoStartManager::needs_update(current, want)
}

pub fn apply(enabled: bool) -> windows::core::Result<()> {
    AutoStartManager::set_enabled(enabled)
}

pub fn remove() -> windows::core::Result<()> {
    AutoStartManager::remove_entry()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_command_quotes_the_path_and_marks_the_launch_as_sign_in() {
        assert_eq!(
            run_command(Path::new(r"E:\My Apps\pixelperch.exe")),
            r#""E:\My Apps\pixelperch.exe" --startup"#
        );
    }

    #[test]
    fn an_enabled_entry_written_by_the_older_version_is_updated() {
        let path = Path::new(r"E:\My Apps\pixelperch.exe");
        let old = Some(format!("\"{}\"", path.display()));
        let new = Some(run_command(path));
        assert!(needs_update(&old, &new));
        assert!(!needs_update(&new, &new));
    }

    #[test]
    fn needs_update_only_when_entry_differs() {
        let want = Some("\"a\"".to_string());
        assert!(!needs_update(&want, &want));
        assert!(needs_update(&None, &want));
        assert!(needs_update(&Some("\"old\"".into()), &want));
        assert!(needs_update(&want, &None));
        assert!(!needs_update(&None, &None));
    }
}
