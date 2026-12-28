//! Per-user Windows sign-in registration via `HKCU\...\Run` or zero-delay
//! Task Scheduler `ONLOGON` task (`fast_startup = true`).

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegDeleteKeyValueW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE: PCWSTR = w!("Valtro");
const TASK_NAME: &str = "Valtro";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Encapsulates management of Windows startup (`Run` key or zero-delay `ONLOGON` task).
pub struct AutoStartManager;

impl AutoStartManager {
    /// Builds the quoted sign-in command line for `exe`.
    pub fn build_command(exe: &Path) -> String {
        format!("\"{}\" {}", exe.display(), crate::launch::SIGN_IN)
    }

    /// Builds `schtasks` arguments for instant zero-delay `ONLOGON` startup.
    pub fn build_task_args(exe: &Path) -> Vec<String> {
        vec![
            "/Create".into(),
            "/F".into(),
            "/TN".into(),
            TASK_NAME.into(),
            "/SC".into(),
            "ONLOGON".into(),
            "/RL".into(),
            "LIMITED".into(),
            "/DELAY".into(),
            "0000:00".into(),
            "/TR".into(),
            Self::build_command(exe),
        ]
    }

    /// Returns true if the stored Run entry differs from `desired`.
    pub fn needs_update(current: &Option<String>, desired: &Option<String>) -> bool {
        current != desired
    }

    fn mode_marker_path() -> std::path::PathBuf {
        crate::config::data_dir().join("autostart_mode.txt")
    }

    fn desired_marker(enabled: bool, fast: bool, exe: &Path) -> String {
        if !enabled {
            "off".to_string()
        } else if fast {
            format!("fast:{}", exe.display())
        } else {
            format!("run:{}", exe.display())
        }
    }

    /// Enables or disables startup using `Run` or zero-delay Task Scheduler (`fast`).
    pub fn set_mode(enabled: bool, fast: bool) -> windows::core::Result<()> {
        if crate::store::STORE {
            crate::store::start_with_windows(enabled);
            return Ok(());
        }
        let exe = std::env::current_exe()
            .map_err(|err| windows::core::Error::new(windows::core::HRESULT(-1), err.to_string()))?;
        let marker_path = Self::mode_marker_path();
        let prev_marker = std::fs::read_to_string(&marker_path).unwrap_or_default();
        let desired_m = Self::desired_marker(enabled, fast, &exe);
        let desired_run = (enabled && !fast).then(|| Self::build_command(&exe));
        if prev_marker.trim() == desired_m && Self::read_current() == desired_run {
            return Ok(());
        }
        let had_task = prev_marker.trim().starts_with("fast:") || prev_marker.is_empty();
        if !enabled {
            if had_task {
                Self::delete_task();
            }
            if Self::read_current().is_some() {
                Self::write_entry(None)?;
            }
            let _ = std::fs::write(&marker_path, &desired_m);
            return Ok(());
        }
        if fast {
            if Self::create_task(&exe) {
                if Self::read_current().is_some() {
                    let _ = Self::write_entry(None);
                }
                let _ = std::fs::write(&marker_path, &desired_m);
                return Ok(());
            }
            crate::log::debug("fast_startup task failed; falling back to HKCU\\Run");
        } else if had_task {
            Self::delete_task();
        }
        let desired = Some(Self::build_command(&exe));
        if Self::needs_update(&Self::read_current(), &desired) {
            Self::write_entry(desired.as_deref())?;
        }
        let _ = std::fs::write(&marker_path, &desired_m);
        Ok(())
    }

    /// Removes both the Run entry and any `ONLOGON` scheduled task during uninstall.
    pub fn remove_entry() -> windows::core::Result<()> {
        let _ = std::fs::remove_file(Self::mode_marker_path());
        Self::delete_task();
        if Self::read_current().is_none() {
            return Ok(());
        }
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE) }.ok()
    }

    fn create_task(exe: &Path) -> bool {
        Command::new("schtasks")
            .args(Self::build_task_args(exe))
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|o| o.status.success())
    }

    fn delete_task() {
        let _ = Command::new("schtasks")
            .args(["/Delete", "/F", "/TN", TASK_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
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

pub fn apply_mode(enabled: bool, fast: bool) -> windows::core::Result<()> {
    AutoStartManager::set_mode(enabled, fast)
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
            run_command(Path::new(r"E:\My Apps\valtro.exe")),
            r#""E:\My Apps\valtro.exe" --startup"#
        );
    }

    #[test]
    fn fast_startup_builds_zero_delay_onlogon_schtasks_args() {
        let args = AutoStartManager::build_task_args(Path::new(r"C:\Apps\valtro.exe"));
        assert!(args.windows(2).any(|w| w == ["/SC", "ONLOGON"]));
        assert!(args.windows(2).any(|w| w == ["/RL", "LIMITED"]));
        assert!(args.windows(2).any(|w| w == ["/DELAY", "0000:00"]));
        assert!(args.last().is_some_and(|s| s == r#""C:\Apps\valtro.exe" --startup"#));
    }

    #[test]
    fn an_enabled_entry_written_by_the_older_version_is_updated() {
        let path = Path::new(r"E:\My Apps\valtro.exe");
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
