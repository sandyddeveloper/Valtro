//! App launching, window focus matching, and clipboard answer helpers for `SearchPanel`.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use super::super::Target;
use crate::clipboard::watch::{Payload, write};
use crate::controls::system;
use crate::log;
use crate::net::url_encode;
use crate::taskbar::{pins, tasks, winwatch};

const WEB: &str = "https://www.google.com/search?q=";

fn exe_file_name(path: &str) -> Option<&str> {
    let name = path.rsplit(['\\', '/']).next()?;
    (!name.is_empty()).then_some(name)
}

fn is_generic_host_exe(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "applicationframehost.exe"
            | "explorer.exe"
            | "rundll32.exe"
            | "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "conhost.exe"
            | "wt.exe"
            | "python.exe"
            | "pythonw.exe"
            | "java.exe"
            | "javaw.exe"
            | "msedgewebview2.exe"
    )
}

pub(super) fn find_running_window(windows: &[tasks::TaskWindow], keys: &tasks::PinKeys, app_name: &str) -> Option<isize> {
    if let Some(w) = windows.iter().find(|w| tasks::matches_pin(w, keys)) {
        return Some(w.hwnd);
    }
    if keys.aumid.as_deref().is_some_and(tasks::is_web_app) {
        return None;
    }
    if let Some(exe) = keys.exe.as_deref().filter(|s| !s.is_empty()) {
        let by_exe = tasks::PinKeys { aumid: None, exe: Some(exe.to_string()) };
        if let Some(w) = windows.iter().find(|w| tasks::matches_pin(w, &by_exe)) {
            return Some(w.hwnd);
        }
        if let Some(fname) = exe_file_name(exe).filter(|f| !is_generic_host_exe(f))
            && let Some(w) = windows.iter().find(|w| {
                !w.aumid.as_deref().is_some_and(tasks::is_web_app)
                    && exe_file_name(&w.exe).is_some_and(|wf| wf.eq_ignore_ascii_case(fname))
            })
        {
            return Some(w.hwnd);
        }
    }
    let trimmed = app_name.trim();
    if trimmed.chars().count() >= 2 {
        let low = trimmed.to_lowercase();
        if let Some(w) = windows.iter().find(|w| {
            !w.aumid.as_deref().is_some_and(tasks::is_web_app)
                && !w.title.is_empty()
                && w.title.to_lowercase() == low
        }) {
            return Some(w.hwnd);
        }
    }
    None
}

fn app_keys(id: &str) -> tasks::PinKeys {
    let mut keys = pins::keys_for(&format!("shell:AppsFolder\\{id}"));
    if keys.exe.is_none() {
        keys.exe = pins::program_of_app(id);
    }
    keys
}

fn launch_in_background(work: impl FnOnce() + Send + 'static) -> bool {
    match std::thread::Builder::new().name("search-launch".into()).spawn(move || {
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
        work();
        if com {
            unsafe {
                CoUninitialize();
            }
        }
    }) {
        Ok(_) => true,
        Err(e) => {
            log::debug(&format!("search launch thread failed: {e}"));
            false
        }
    }
}

fn open_app(id: &str, name: &str) -> bool {
    if !pins::valid_app_id(id) {
        return false;
    }
    let id = id.to_string();
    let app_name = name.to_string();
    launch_in_background(move || {
        let keys = app_keys(&id);
        let running = winwatch::enum_tasks();
        if let Some(hwnd) = find_running_window(&running, &keys, &app_name) {
            winwatch::activate(hwnd);
        } else if !pins::launch_app(&id) {
            log::debug(&format!("search app launch failed: {id}"));
        }
    })
}

pub(super) fn open(t: &Target, name: &str) -> bool {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    match t {
        Target::App(id) => return open_app(id, name),
        Target::File(path) => return pins::launch(path),
        Target::Page(address) => system::open(address),
        Target::Web(words) => system::open(&format!("{WEB}{}", url_encode(words))),
        Target::Answer(_) | Target::Color(_, _) | Target::PhoneFile { .. } | Target::TodoItem(_) | Target::NoteItem(_) | Target::Tab(_) | Target::Command(_) => return false,
    }
    true
}

pub(super) fn copy_answer(answer: &str, hwnd: HWND) -> bool {
    match write(hwnd, Payload::Text(answer)) {
        Ok(()) => true,
        Err(e) => {
            log::debug(&format!("copying the answer failed: {e}"));
            false
        }
    }
}
