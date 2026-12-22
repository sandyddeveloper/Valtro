//! Windows registry Apps & Features registration, Start Menu shortcut, and file uninstallation helpers.

use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RegDeleteTreeW, RegSetKeyValueW};
use windows::Win32::UI::Shell::{FOLDERID_Programs, IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface, w};

use super::super::identity;
use super::{APPS_KEY, EXE, NEW, OLD, known, patiently, quit_in, start, this_as};
use crate::i18n::{tr, trf};
use crate::log;

fn write(name: &str, text: &str) -> windows::core::Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, APPS_KEY, &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr().cast()), size_of_val(&wide[..]) as u32) }.ok()
}

fn write_number(name: &str, n: u32) -> windows::core::Result<()> {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, APPS_KEY, &HSTRING::from(name), REG_DWORD.0, Some((&raw const n).cast()), 4) }.ok()
}

/// Into Windows' list of installed apps.
pub(super) fn list(dir: &Path, size: usize) -> windows::core::Result<()> {
    let exe = dir.join(EXE);
    write("DisplayName", "Valtro")?;
    write("DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    write("Publisher", env!("CARGO_PKG_AUTHORS"))?;
    write("DisplayIcon", &exe.to_string_lossy())?;
    write("InstallLocation", &dir.to_string_lossy())?;
    write("UninstallString", &format!("\"{}\" {}", exe.display(), crate::setup::UNINSTALL))?;
    write("URLInfoAbout", crate::update::PAGE)?;
    write_number("EstimatedSize", (size / 1024) as u32)?;
    write_number("NoModify", 1)?;
    write_number("NoRepair", 1)
}

fn shortcut_file() -> Option<PathBuf> {
    known(&FOLDERID_Programs).map(|d| d.join("Valtro.lnk"))
}

/// In the Start menu. The app has no window to show, so it opens Settings.
pub(super) fn shortcut(dir: &Path) -> windows::core::Result<()> {
    let Some(file) = shortcut_file() else { return Ok(()) };
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(dir.join(EXE).as_path()))?;
        link.SetArguments(w!("--settings"))?;
        link.SetWorkingDirectory(&HSTRING::from(dir))?;
        link.SetDescription(&HSTRING::from(tr("Dynamic Island and dock")))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_path()), true)
    }
}

/// Started in the folder that is to go: a copy outside of it does the rest.
/// It stays in the folder for temporary files, which Windows clears.
pub fn leave_and_uninstall() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no folder")?;
    let copy = std::env::temp_dir().join("Valtro-Uninstall.exe");
    std::fs::write(&copy, this_as(false)?).map_err(|e| e.to_string())?;
    start_setup(&copy, crate::setup::UNINSTALL_FROM, dir)
}

/// Starts the setup `exe` from its own folder, to do `what` with `dir`.
pub fn start_setup(exe: &Path, what: &str, dir: &Path) -> Result<(), String> {
    let home = exe.parent().ok_or("no folder")?;
    Command::new(exe)
        .arg(what)
        .arg(dir)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Takes everything back; settings and history only if `data`.
pub fn uninstall(dir: &Path, data: bool) -> Result<(), String> {
    if !dir.join(EXE).is_file() {
        return Err(tr("Valtro isn't in that folder any more").into());
    }
    quit_in(dir)?;
    // All or nothing: its watchdog, or a scanner, can still hold it.
    if let Err(e) = patiently(|| free(&dir.join(EXE))) {
        let _ = start(dir);
        return Err(trf("Valtro is still in use: {}", &[&e]));
    }
    identity::unregister();
    crate::notifications::banner_takeover::restore_all();
    if let Err(e) = crate::autostart::remove() {
        log::debug(&format!("setup: {e}"));
    }
    if let Some(link) = shortcut_file() {
        let _ = std::fs::remove_file(link);
    }
    remove_files(dir, data).map_err(|e| trf("Some files are still in use: {}", &[&e]))?;
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, APPS_KEY) };
    Ok(())
}

/// Whether nothing runs or holds it.
pub(super) fn free(exe: &Path) -> io::Result<()> {
    std::fs::OpenOptions::new().write(true).open(exe).map(|_| ())
}

/// Only what is ours; the folder too, if nothing else is in it.
pub(super) fn remove_files(dir: &Path, data: bool) -> io::Result<()> {
    patiently(|| std::fs::remove_file(dir.join(EXE)))?;
    for left in [OLD, NEW] {
        let _ = std::fs::remove_file(dir.join(left));
    }
    let kept = dir.join("data");
    if data && kept.is_dir() {
        patiently(|| std::fs::remove_dir_all(&kept))?;
    }
    let _ = std::fs::remove_dir(dir);
    Ok(())
}
