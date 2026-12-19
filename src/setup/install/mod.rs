//! Putting the app in its folder, taking its place in an update, and
//! removing it. Only for this account: nothing here needs an administrator.

mod ops;
#[cfg(test)]
mod tests;

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, IsUserAnAdmin, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId, PostMessageW};
use windows::core::{GUID, PCWSTR, w};

use super::identity::{self, Outcome};
use crate::events::WM_APP_QUIT;
use crate::i18n::{tr, trf};
use crate::log;
use crate::window::overlay::CLASS_NAME;
use ops::{list, shortcut};

pub use ops::{leave_and_uninstall, start_setup, uninstall};

pub const EXE: &str = "pixelperch.exe";
const NEW: &str = "pixelperch.new";
/// What an update took the place of.
const OLD: &str = "pixelperch.old";
const NAME: &str = "PixelPerch";
/// How Windows' list of apps knows it.
const APPS_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PixelPerch");
/// The app has this long to end by itself.
const ENDING: Duration = Duration::from_secs(10);

pub fn known(folder: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0 as *const _));
        path
    }
}

/// Where it was installed before.
fn installed() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, APPS_KEY, w!("InstallLocation"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    let n = buf.iter().position(|c| *c == 0)?;
    (r.is_ok() && n > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

pub fn default_dir() -> PathBuf {
    let usual = || known(&FOLDERID_LocalAppData).unwrap_or_else(|| PathBuf::from(r"C:\")).join(r"Programs\PixelPerch");
    installed().filter(|d| d.is_absolute()).unwrap_or_else(usual)
}

/// A folder of its own in the one picked.
pub fn folder_in(picked: &Path) -> PathBuf {
    let own = picked.file_name().is_some_and(|n| n.eq_ignore_ascii_case(NAME)) || picked.join(EXE).is_file();
    if own { picked.into() } else { picked.join(NAME) }
}

/// Ends the running app, wherever it was started from.
fn quit_running() -> Result<(), String> {
    let Ok(app) = (unsafe { FindWindowW(CLASS_NAME, None) }) else { return Ok(()) };
    end(app).map_err(|e| trf("Valtro is still running and couldn't be closed: {}", &[&e]))
}

fn end(app: HWND) -> windows::core::Result<()> {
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

/// Lays `program` ready in `dir`. Whatever is wrong with the folder shows
/// here, before the running app is closed.
fn stage(program: &[u8], dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(NEW), program)
}

/// Makes what `stage` laid there the app. One that is there (or still
/// running) is moved aside first, and comes back if anything goes wrong.
fn swap(dir: &Path) -> io::Result<()> {
    let (exe, new, old) = (dir.join(EXE), dir.join(NEW), dir.join(OLD));
    // A virus scanner or the program's last moments can hold it.
    let had = exe.is_file();
    if had {
        patiently(|| {
            let _ = std::fs::remove_file(&old);
            std::fs::rename(&exe, &old)
        })?;
    }
    if let Err(e) = patiently(|| std::fs::rename(&new, &exe)) {
        if had {
            let _ = std::fs::rename(&old, &exe);
        }
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    Ok(())
}

fn patiently(act: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let since = Instant::now();
    loop {
        match act() {
            Err(_) if since.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(200)),
            done => return done,
        }
    }
}

/// At the app's start: what it took the place of goes.
pub fn tidy(dir: &Path) {
    let old = dir.join(OLD);
    if !old.exists() {
        return;
    }
    crate::net::spawn("setup-tidy", move || {
        // Its watchdog can take a moment to end.
        if let Err(e) = patiently(|| std::fs::remove_file(&old)) {
            log::debug(&format!("setup: the old version is still there: {e}"));
        }
    });
}

/// This program, as the app or as a setup. Read and written, not copied: the
/// mark of a download would go along.
fn this_as(app: bool) -> Result<Vec<u8>, String> {
    let bytes = std::env::current_exe().and_then(std::fs::read).map_err(|e| trf("This file can't be read: {}", &[&e]))?;
    identity::belonging(&bytes, app)
}

pub fn install(dir: &Path, notifications: bool) -> Result<Option<Outcome>, String> {
    let program = this_as(true)?;
    let unfit = |e: io::Error| trf("It couldn't be put in that folder: {}", &[&e]);
    stage(&program, dir).map_err(unfit)?;
    quit_running()?;
    if let Err(e) = swap(dir) {
        // The one that was closed goes on.
        if let Some(d) = installed().filter(|d| d.join(EXE).is_file()) {
            let _ = start(&d);
        }
        return Err(unfit(e));
    }
    if let Err(e) = list(dir, program.len()) {
        log::debug(&format!("setup: not in the list of apps: {e}"));
    }
    if let Err(e) = shortcut(dir) {
        log::debug(&format!("setup: no shortcut: {e}"));
    }
    let known = notifications.then(|| identity::register(dir, true));
    start(dir)?;
    Ok(known)
}

/// Takes the place of the app in `dir` and starts it. If that can't be done,
/// the old one starts again.
pub fn update(dir: &Path) -> Result<(), String> {
    if !dir.join(EXE).is_file() {
        return Err(tr("there is no app to update").into());
    }
    let done = this_as(true).and_then(|program| {
        stage(&program, dir).map_err(|e| e.to_string())?;
        quit_running()?;
        swap(dir).map_err(|e| e.to_string())?;
        // Copies that were only unpacked aren't in Windows' list.
        if installed().is_some_and(|d| d == dir) {
            let _ = list(dir, program.len()).inspect_err(|e| log::debug(&format!("setup: {e}")));
        }
        identity::refresh(dir);
        Ok(())
    });
    start(dir)?;
    done
}

/// Starts the app, as the user and not as an administrator.
fn start(dir: &Path) -> Result<(), String> {
    let exe = dir.join(EXE);
    let mut run = if unsafe { IsUserAnAdmin() }.as_bool() {
        let mut shell = Command::new("explorer.exe");
        shell.arg(&exe);
        shell
    } else {
        Command::new(&exe)
    };
    run.current_dir(dir).spawn().map(|_| ()).map_err(|e| trf("It couldn't be started: {}", &[&e]))
}
