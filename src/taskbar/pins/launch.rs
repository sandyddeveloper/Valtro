//! Pin resolution, app launching, registry watching, and version-folder updates.

use std::sync::Once;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RegNotifyChangeKeyValue, RegOpenKeyExW};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    IShellItem, IShellItem2, IShellLinkW, SEE_MASK_FLAG_NO_UI, SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC,
    SHCreateItemFromParsingName, SHELLEXECUTEINFOW, SHGetIDListFromObject, ShellExecuteExW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};
use windows::core::{HSTRING, Interface};

use super::super::tasks::{PinKeys, TaskWindow};
use super::super::winwatch::PKEY_APP_USER_MODEL_ID;
use super::{APPS_FOLDER_SHELL, PinTarget, TASKBAND, expand_known_folder, known_folder, pin_target, take_shell_string};
use crate::events::WM_APP_PINS;

/// The dock window told when Windows' pins change; 0 for none.
static PIN_TARGET: AtomicIsize = AtomicIsize::new(0);
static PIN_WATCH: Once = Once::new();

/// Sends `WM_APP_PINS` to `hwnd` (0: to nobody) whenever Windows' own pin
/// list changes. The watching thread starts once and lives with the app.
pub fn watch_windows_pins(hwnd: isize) {
    PIN_TARGET.store(hwnd, Ordering::Relaxed);
    if hwnd == 0 {
        return;
    }
    PIN_WATCH.call_once(|| {
        std::thread::spawn(|| {
            let mut key = HKEY::default();
            if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, TASKBAND, Some(0), KEY_NOTIFY, &mut key) }.is_err() {
                crate::log::debug("taskbar: can't watch Windows' pins");
                return;
            }
            crate::log::debug("taskbar: watching Windows' pins");
            // Blocks until the key's values change.
            while unsafe { RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false) }.is_ok() {
                let target = PIN_TARGET.load(Ordering::Relaxed);
                if target != 0 {
                    let _ = unsafe { PostMessageW(Some(HWND(target as *mut _)), WM_APP_PINS, WPARAM(0), LPARAM(0)) };
                }
            }
        });
    });
}

/// A shortcut's target program and app id.
fn link_keys(path: &str) -> PinKeys {
    let read = || -> windows::core::Result<PinKeys> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(&HSTRING::from(path), STGM_READ)?;
            let mut buf = [0u16; 1024];
            let exe = link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok().map(|_| {
                let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                String::from_utf16_lossy(&buf[..n])
            });
            let aumid = link
                .cast::<IPropertyStore>()
                .ok()
                .and_then(|s| s.GetValue(&PKEY_APP_USER_MODEL_ID).ok())
                .map(|v| v.to_string());
            Ok(PinKeys { aumid: aumid.filter(|s| !s.is_empty()), exe: exe.filter(|s| !s.is_empty()) })
        }
    };
    read().unwrap_or_else(|_| PinKeys { aumid: None, exe: Some(path.to_string()) })
}

/// What identifies a pin's windows.
pub fn keys_for(entry: &str) -> PinKeys {
    match pin_target(entry) {
        PinTarget::App(id) if id.starts_with('{') => PinKeys { aumid: None, exe: Some(expand_known_folder(&id, known_folder)) },
        PinTarget::App(id) => PinKeys { aumid: Some(id), exe: None },
        PinTarget::Path(p) if p.to_lowercase().ends_with(".lnk") => link_keys(&p),
        PinTarget::Path(p) => PinKeys { aumid: None, exe: Some(p) },
    }
}

/// `PKEY_Link_TargetParsingPath`: the program behind a Start entry.
const PKEY_LINK_TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };

/// The program of a desktop app known by its id.
pub fn program_of_app(id: &str) -> Option<String> {
    if !valid_app_id(id) {
        return None;
    }
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(format!("{APPS_FOLDER_SHELL}{id}")), None).ok()?;
        take_shell_string(item.GetString(&PKEY_LINK_TARGET).ok()?)
    }
}

/// The longest app id accepted (Windows allows 128 for packaged apps;
/// desktop ids are paths).
const MAX_APP_ID: usize = 512;

/// Whether an app id is safe to look up and open. Any program can set its
/// window's app id, so ids with quotes, control characters or the like are
/// refused rather than passed on.
pub fn valid_app_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_APP_ID
        && id.trim() == id
        && !id.chars().any(|c| c.is_control() || matches!(c, '"' | '<' | '>' | '|' | '*' | '?' | '/' | '%'))
}

/// Opens what the shell finds at `parsing` by invoking its item directly,
/// so nothing is ever parsed as a command line.
pub fn invoke_item(parsing: &str) -> bool {
    unsafe {
        let item: windows::core::Result<IShellItem> = SHCreateItemFromParsingName(&HSTRING::from(parsing), None);
        let Ok(item) = item else { return false };
        let Ok(pidl) = SHGetIDListFromObject(&item) else { return false };
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
            lpIDList: pidl.cast(),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let ok = ShellExecuteExW(&mut info).is_ok();
        CoTaskMemFree(Some(pidl as *const _));
        ok
    }
}

/// Opens an app by its id (packaged or desktop) from the Applications
/// folder.
pub fn launch_app(id: &str) -> bool {
    valid_app_id(id) && invoke_item(&format!("{APPS_FOLDER_SHELL}{id}"))
}

/// The version in a folder named `app-<version>`, to compare.
fn version_of(dir: &str) -> Option<Vec<u64>> {
    dir.to_lowercase().strip_prefix("app-")?.split('.').map(|p| p.parse().ok()).collect()
}

/// The newest `app-<version>` among a folder's `dirs`.
pub fn newest_version(dirs: &[String]) -> Option<&str> {
    dirs.iter().filter_map(|d| version_of(d).map(|v| (v, d))).max_by(|a, b| a.0.cmp(&b.0)).map(|(_, d)| d.as_str())
}

/// Where `exe`, in an app's version folder, is in the newest of `dirs`
/// (its root's folders); None when `exe` isn't in a version folder.
pub fn moved_to(exe: &str, dirs: &[String]) -> Option<String> {
    let (rest, name) = exe.rsplit_once('\\')?;
    let (root, dir) = rest.rsplit_once('\\')?;
    version_of(dir)?;
    Some(format!("{root}\\{}\\{name}", newest_version(dirs)?))
}

/// A pinned program that updated itself into a newer version folder.
fn current_path(p: &str) -> String {
    if std::path::Path::new(p).exists() {
        return p.to_string();
    }
    let root = p.rsplitn(3, '\\').nth(2).unwrap_or_default();
    let dirs: Vec<String> = std::fs::read_dir(root)
        .map(|it| it.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect())
        .unwrap_or_default();
    moved_to(p, &dirs).filter(|n| std::path::Path::new(n).exists()).unwrap_or_else(|| p.to_string())
}

/// Opens a pin (or a new window of an app). False when it couldn't.
pub fn launch(entry: &str) -> bool {
    let ok = match pin_target(entry) {
        PinTarget::App(id) => launch_app(&id),
        PinTarget::Path(p) => !p.chars().any(char::is_control) && invoke_item(&current_path(&p)),
    };
    if !ok {
        crate::log::debug("taskbar: an app failed to open");
    }
    ok
}

/// The pin entry for a running window's app: its app id when it has a
/// sound one, else its program.
pub fn entry_for_window(w: &TaskWindow) -> String {
    match w.aumid.as_deref() {
        Some(id) if valid_app_id(id) => format!("{APPS_FOLDER_SHELL}{id}"),
        _ => w.exe.clone(),
    }
}
