//! Process shutdown helpers ensuring every app & watchdog handle in an install folder closes cleanly.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId, PostMessageW};
use windows::core::PWSTR;

use crate::events::WM_APP_QUIT;
use crate::i18n::trf;
use crate::window::overlay::CLASS_NAME;

const ENDING: Duration = Duration::from_secs(10);
const WATCHDOG_GRACE: Duration = Duration::from_millis(2500);

/// Sends `WM_APP_QUIT` to the overlay window and ensures all remaining processes inside `dir` exit.
pub(super) fn quit_in(dir: &Path) -> Result<(), String> {
    if let Ok(app) = unsafe { FindWindowW(CLASS_NAME, None) } {
        end_window(app).map_err(|e| trf("Valtro is still running and couldn't be closed: {}", &[&e]))?;
    }
    stop_dir_processes(dir);
    Ok(())
}

fn end_window(app: HWND) -> windows::core::Result<()> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(app, Some(&mut pid));
        let process = match OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) {
            Ok(p) => p,
            // It has ended meanwhile.
            Err(_) if FindWindowW(CLASS_NAME, None).is_err() => return Ok(()),
            Err(e) => return Err(e),
        };
        let _ = PostMessageW(Some(app), WM_APP_QUIT, WPARAM(0), LPARAM(0));
        let mut done = Ok(());
        if WaitForSingleObject(process, ENDING.as_millis() as u32) != WAIT_OBJECT_0 {
            done = TerminateProcess(process, 1);
            WaitForSingleObject(process, 2000);
        }
        let _ = CloseHandle(process);
        done
    }
}

fn normalize_dir(p: &Path) -> String {
    let raw = p.to_string_lossy();
    let no_unc = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    no_unc.trim_end_matches(['\\', '/']).to_lowercase()
}

pub(super) fn same_folder(exe_path: &Path, target_dir: &Path) -> bool {
    exe_path.parent().is_some_and(|parent| normalize_dir(parent) == normalize_dir(target_dir))
}

fn process_image(pid: u32) -> Option<PathBuf> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

fn pids_in_folder(dir: &Path) -> Vec<u32> {
    let self_pid = std::process::id();
    let mut pids = Vec::new();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else { return pids };
    let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            let pid = entry.th32ProcessID;
            if pid != 0 && pid != self_pid && process_image(pid).is_some_and(|exe| same_folder(&exe, dir)) {
                pids.push(pid);
            }
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    unsafe { let _ = CloseHandle(snap); }
    pids
}

fn stop_dir_processes(dir: &Path) {
    let handles: Vec<HANDLE> = pids_in_folder(dir)
        .into_iter()
        .filter_map(|pid| unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) }.ok())
        .collect();
    if handles.is_empty() {
        return;
    }
    let deadline = Instant::now() + WATCHDOG_GRACE;
    for &h in &handles {
        let left = deadline.saturating_duration_since(Instant::now()).as_millis() as u32;
        let signaled = unsafe { WaitForSingleObject(h, left) } == WAIT_OBJECT_0;
        if !signaled {
            unsafe {
                let _ = TerminateProcess(h, 1);
                WaitForSingleObject(h, 2500);
            }
        }
        unsafe { let _ = CloseHandle(h); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_folder_matches_case_and_unc_prefixes() {
        assert!(same_folder(Path::new(r"\\?\C:\Users\Test\AppData\Local\Programs\Valtro\valtro.exe"), Path::new(r"c:\users\test\appdata\local\programs\valtro\")));
        assert!(same_folder(Path::new(r"C:\Valtro\valtro.old"), Path::new(r"C:\Valtro")));
        assert!(!same_folder(Path::new(r"C:\Valtro\sub\valtro.exe"), Path::new(r"C:\Valtro")));
        assert!(!same_folder(Path::new(r"C:\ValtroBackup\valtro.exe"), Path::new(r"C:\Valtro")));
    }
}
