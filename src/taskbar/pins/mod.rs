//! Pinned apps: imported once from Windows' own taskbar, then kept in the
//! config as paths or `shell:AppsFolder\<app id>` entries.

mod launch;
#[cfg(test)]
mod tests;

pub use launch::{
    entry_for_window, invoke_item, keys_for, launch, launch_app, program_of_app, valid_app_id,
    watch_windows_pins,
};
#[cfg(test)]
pub use launch::{moved_to, newest_version};

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    IShellItem, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_INVOKEIDLIST, SHCreateItemFromIDList,
    SHGetKnownFolderPath, SHELLEXECUTEINFOW, SIGDN_DESKTOPABSOLUTEPARSING, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// The Applications folder's parsing prefix (`shell:AppsFolder`).
pub(super) const APPS_FOLDER_PARSING: &str = "::{4234D49B-0245-4DF3-B780-3893943456E1}\\";
pub(super) const APPS_FOLDER_SHELL: &str = "shell:AppsFolder\\";
/// Where Windows keeps its taskbar pins.
pub(super) const TASKBAND: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband");

/// Splits Windows' `Taskband\Favorites` value into its item lists:
/// repeated `[0x00][u32 LE length][item list]`, ending at `0xFF`. Stops at
/// any other marker or a length that runs past the end.
pub fn parse_favorites(blob: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut i = 0;
    while blob.get(i) == Some(&0x00) {
        let Some(len) = blob.get(i + 1..i + 5) else { break };
        let len = u32::from_le_bytes([len[0], len[1], len[2], len[3]]) as usize;
        let start = i + 5;
        let Some(item) = start.checked_add(len).and_then(|end| blob.get(start..end)) else { break };
        out.push(item);
        i = start + len;
    }
    out
}

/// `shell:AppsFolder\<id>` for an Applications-folder item, else `None`.
pub fn apps_folder_entry(parsing: &str) -> Option<String> {
    let head = parsing.get(..APPS_FOLDER_PARSING.len())?;
    let rest = &parsing[APPS_FOLDER_PARSING.len()..];
    (head.eq_ignore_ascii_case(APPS_FOLDER_PARSING) && !rest.is_empty()).then(|| format!("{APPS_FOLDER_SHELL}{rest}"))
}

/// The config entry for a pinned item from its parsing name and its parent
/// folder's. Store-app pins name only their app id, so their parent
/// (the Applications folder) is what tells them apart from paths.
pub fn pin_entry(parsing: &str, parent: Option<&str>) -> String {
    if let Some(e) = apps_folder_entry(parsing) {
        return e;
    }
    let in_apps = parent.is_some_and(|p| p.trim_end_matches('\\').eq_ignore_ascii_case(APPS_FOLDER_PARSING.trim_end_matches('\\')));
    if in_apps && !parsing.is_empty() { format!("{APPS_FOLDER_SHELL}{parsing}") } else { parsing.to_string() }
}

/// Replaces a leading `{known folder GUID}` with its path when `resolve`
/// knows it. Desktop apps in the Applications folder are named this way.
pub fn expand_known_folder(path: &str, resolve: impl Fn(&str) -> Option<String>) -> String {
    if path.starts_with('{')
        && let Some(end) = path.find('}')
        && let Some(dir) = resolve(&path[..=end])
    {
        return format!("{dir}{}", &path[end + 1..]);
    }
    path.to_string()
}

/// What a pin entry opens.
#[derive(Clone, Debug, PartialEq)]
pub enum PinTarget {
    /// An app id in the Applications folder.
    App(String),
    /// A program, shortcut or file.
    Path(String),
}

pub fn pin_target(entry: &str) -> PinTarget {
    match entry.get(..APPS_FOLDER_SHELL.len()) {
        Some(head) if head.eq_ignore_ascii_case(APPS_FOLDER_SHELL) => PinTarget::App(entry[APPS_FOLDER_SHELL.len()..].to_string()),
        _ => PinTarget::Path(entry.to_string()),
    }
}

/// The pins with `entry` added at the end, unless it's already there (in
/// any case) or empty.
pub fn pinned_with(list: &[String], entry: &str) -> Vec<String> {
    let mut out = list.to_vec();
    if !entry.is_empty() && !list.iter().any(|e| e.eq_ignore_ascii_case(entry)) {
        out.push(entry.to_string());
    }
    out
}

/// The pins without the one in slot `index`.
pub fn pinned_without(list: &[String], index: usize) -> Vec<String> {
    list.iter().enumerate().filter(|(i, _)| *i != index).map(|(_, e)| e.clone()).collect()
}

/// Reads a string the shell allocated, then frees it.
pub(super) unsafe fn take_shell_string(p: PWSTR) -> Option<String> {
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s.filter(|s| !s.is_empty())
}

/// A known folder's path from its `{GUID}`.
pub fn known_folder(guid: &str) -> Option<String> {
    unsafe {
        let id = windows::Win32::System::Com::CLSIDFromString(&HSTRING::from(guid)).ok()?;
        let p = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
        take_shell_string(p)
    }
}

pub(super) fn read_favorites() -> Option<Vec<u8>> {
    let mut len = 0u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, TASKBAND, w!("Favorites"), RRF_RT_REG_BINARY, None, None, Some(&mut len)) }
        .ok()
        .ok()?;
    let mut buf = vec![0u8; len as usize];
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, TASKBAND, w!("Favorites"), RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
    }
    .ok()
    .ok()?;
    buf.truncate(len as usize);
    Some(buf)
}

/// The entry for one pinned item list: an Applications-folder entry or a
/// file path.
fn item_entry(list: &[u8]) -> Option<String> {
    // A u16-aligned copy with spare zeros, so the list always ends.
    let mut buf = vec![0u16; list.len() / 2 + 2];
    unsafe { std::ptr::copy_nonoverlapping(list.as_ptr(), buf.as_mut_ptr().cast::<u8>(), list.len()) };
    let item: IShellItem = unsafe { SHCreateItemFromIDList(buf.as_ptr().cast::<ITEMIDLIST>()) }.ok()?;
    let name = unsafe { take_shell_string(item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?) }?;
    let parent = unsafe { item.GetParent() }
        .ok()
        .and_then(|p| unsafe { take_shell_string(p.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?) });
    Some(pin_entry(&name, parent.as_deref()))
}

/// Windows' own taskbar pins, in its order.
/// Pins of apps that are no longer installed are left out.
pub fn import_windows_pins() -> Vec<String> {
    read_favorites()
        .map(|blob| parse_favorites(&blob).into_iter().filter_map(item_entry).filter(|e| super::icons::opens(e)).collect())
        .unwrap_or_default()
}

/// The dock's pins once Windows' own taskbar gained some: each Windows pin
/// not `seen` last time, and not on the dock already, goes at the end. Pins
/// are only ever added, so one taken off the dock stays off (#30).
pub fn merge_new_pins(dock: &[String], windows: &[String], seen: &[String], same: impl Fn(&str, &str) -> bool) -> Vec<String> {
    let mut out = dock.to_vec();
    for w in windows {
        let known = seen.iter().chain(out.iter()).any(|s| same(s, w));
        if !known {
            out.push(w.clone());
        }
    }
    out
}

/// The dock's pins once some left Windows' own taskbar: each one that was
/// there last time (`seen`) and isn't now comes off the dock too, as when
/// "Unpin from taskbar" is chosen in Start (#38). Pins only ever on the
/// dock stay.
pub fn drop_unpinned(dock: &[String], windows: &[String], seen: &[String], same: impl Fn(&str, &str) -> bool) -> Vec<String> {
    let gone = |d: &String| seen.iter().any(|s| same(s, d)) && !windows.iter().any(|w| same(w, d));
    dock.iter().filter(|d| !gone(d)).cloned().collect()
}

/// Which of Windows' pins (their entries, `None` where unreadable) is the
/// same app as `entry`: the same entry, else the only one of the same app.
/// With several (browser profiles, two shortcuts to one program) none is
/// taken, rather than perhaps the wrong one.
pub fn windows_pin_of(windows: &[Option<String>], entry: &str, same: impl Fn(&str, &str) -> bool) -> Option<usize> {
    let is = |w: &Option<String>, f: &dyn Fn(&str) -> bool| w.as_deref().is_some_and(f);
    if let Some(k) = windows.iter().position(|w| is(w, &|w| w.eq_ignore_ascii_case(entry))) {
        return Some(k);
    }
    let alike: Vec<usize> = windows.iter().enumerate().filter(|(_, w)| is(w, &|w| same(w, entry))).map(|(k, _)| k).collect();
    match alike[..] {
        [k] => Some(k),
        _ => None,
    }
}

/// Takes the app off Windows' own taskbar too, so Start stops offering
/// "Unpin from taskbar" for it (#38). It runs the shell's own unpin
/// command on Windows' pin of that app. False when Windows has no such
/// pin, or refused.
pub fn unpin_from_windows(entry: &str) -> bool {
    let Some(blob) = read_favorites() else { return false };
    let lists = parse_favorites(&blob);
    let entries: Vec<Option<String>> = lists.iter().map(|l| item_entry(l)).collect();
    let Some(k) = windows_pin_of(&entries, entry, same_app) else { return false };
    invoke_verb(lists[k], w!("taskbarunpin"))
}

/// Runs the shell command `verb` on the item an ID list names.
fn invoke_verb(list: &[u8], verb: PCWSTR) -> bool {
    // A u16-aligned copy with spare zeros, so the list always ends.
    let mut buf = vec![0u16; list.len() / 2 + 2];
    unsafe { std::ptr::copy_nonoverlapping(list.as_ptr(), buf.as_mut_ptr().cast::<u8>(), list.len()) };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb,
        lpIDList: buf.as_mut_ptr().cast(),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.is_ok()
}

/// Whether two pin entries open the same app, however they're written.
pub fn same_app(a: &str, b: &str) -> bool {
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let (x, y) = (keys_for(a), keys_for(b));
    let eq = |p: &Option<String>, q: &Option<String>| matches!((p, q), (Some(p), Some(q)) if !p.is_empty() && p.eq_ignore_ascii_case(q));
    eq(&x.aumid, &y.aumid) || eq(&x.exe, &y.exe)
}
