//! Windows Lock Screen wallpaper helper (used by the Wallpaper tab).
//! Uses WinRT via PowerShell (no admin).

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::catalog::full_file;
use super::store::WallpaperStore;
use super::Pick;
use crate::config::WallpaperQuality;
use crate::log;
use crate::net::{self, Net};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct LockState {
    pub path: String,
}

/// Persistent folder outside `data\wallpapers` root so desktop `tidy()` never prunes it.
pub fn lock_dir() -> PathBuf {
    let d = crate::config::data_dir().join("lockscreen");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn state_path() -> PathBuf {
    lock_dir().join("state.json")
}

fn read_state() -> LockState {
    std::fs::read(state_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_state(s: &LockState) {
    if let Ok(bytes) = serde_json::to_vec(s) {
        let _ = std::fs::write(state_path(), bytes);
    }
}

/// Escapes a path for embedding inside a single-quoted PowerShell literal.
pub fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Builds the non-elevated PowerShell WinRT command that updates the user Lock Screen.
pub fn user_lock_script(path: &Path) -> String {
    let p = ps_quote(&path.to_string_lossy());
    format!(
        "Add-Type -AssemblyName System.Runtime.WindowsRuntime; \
         $asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]; \
         $asTaskVoid = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' }})[0]; \
         function Await($op, $t) {{ $m = $asTask.MakeGenericMethod($t); $m.Invoke($null, @($op)).GetAwaiter().GetResult() }} \
         $null = [Windows.System.UserProfile.LockScreen, Windows.System.UserProfile, ContentType=WindowsRuntime]; \
         $file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync({p})) ([Windows.Storage.StorageFile]); \
         $asTaskVoid.Invoke($null, @([Windows.System.UserProfile.LockScreen]::SetImageFileAsync($file))).GetAwaiter().GetResult()"
    )
}

/// Copies `src` into `data\lockscreen\current.<ext>` and applies it to the user Lock Screen.
pub fn set_user_lock_screen(src: &Path) -> Result<PathBuf, String> {
    if !src.exists() {
        return Err("Wallpaper file not found".into());
    }
    let ext = src.extension().and_then(|e| e.to_str()).filter(|e| (2..=5).contains(&e.len())).unwrap_or("jpg");
    let dest = lock_dir().join(format!("current.{ext}"));
    if !WallpaperStore::same_path(src, &dest) {
        std::fs::copy(src, &dest).map_err(|e| format!("copy lockscreen: {e}"))?;
    }
    let script = user_lock_script(&dest);
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("powershell: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        log::debug(&format!("lockscreen set failed: {err}"));
        return Err(if err.is_empty() { "Windows refused lock screen image".into() } else { err });
    }
    let mut st = read_state();
    st.path = dest.to_string_lossy().into_owned();
    write_state(&st);
    Ok(dest)
}

/// Applies a wallpaper tab `Pick` to the Lock Screen in the background without altering the desktop.
pub fn apply_pick_async(pick: Pick, size: (u32, u32), quality: WallpaperQuality) {
    net::spawn("lockscreen", move || {
        let src = match pick {
            Pick::Yours => {
                let kept = WallpaperStore::read_kept().ok();
                kept.and_then(|k| k.yours.into_iter().find(|(_, f)| !f.is_empty()).map(|(_, f)| WallpaperStore::dir().join(f)))
            }
            Pick::Picture(id) => Net::new().ok().and_then(|n| full_file(&n, &id, size, quality.max_save()).ok()),
        };
        if let Some(file) = src {
            if let Err(e) = set_user_lock_screen(&file) {
                log::debug(&format!("apply_pick lockscreen: {e}"));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_command_escapes_paths_safely() {
        let p = Path::new(r"C:\Users\O'Brien\Valtro\lock.jpg");
        let ps = user_lock_script(p);
        assert!(ps.contains("'C:\\Users\\O''Brien\\Valtro\\lock.jpg'"));
        assert!(ps.contains("LockScreen]::SetImageFileAsync"));
    }
}
