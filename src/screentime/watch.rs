//! Background foreground/running-app sampler for screen time.

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use windows::Win32::System::Power::{CallNtPowerInformation, ES_DISPLAY_REQUIRED, SystemExecutionState};
use windows::Win32::System::SystemInformation::{GetTickCount, GetTickCount64};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOTOWNER, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId};

use super::{App, Log};
use crate::calendar::dates::Day;
use crate::taskbar::winwatch::{class_of, process_of};
use crate::task_manager::calc::display_fallback;
use crate::task_manager::sys::{ProcReader, exe_path, file_description};
use crate::{kept, log, net};

const EVERY: Duration = Duration::from_secs(5);
const LOOKS: u32 = 6;
const MOST_MS: u64 = 10_000;
pub(super) const AWAY_MS: u32 = 2 * 60_000;
const SAVE_MS: u64 = 60_000;

const NOT_APPS: [&str; 8] = [
    "lockapp.exe",
    "logonui.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "textinputhost.exe",
    "screenclippinghost.exe",
];
const FOLDERS: [&str; 2] = ["CabinetWClass", "ExploreWClass"];

#[derive(Default)]
pub(super) struct State {
    pub log: Log,
    pub off: bool,
    pub dirty: bool,
    pub saved_at: u64,
}

/// The counting; it ends when this is dropped.
pub struct Counter {
    pub(super) state: Arc<Mutex<State>>,
    file: PathBuf,
}

pub(super) fn locked(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn save(s: &mut State, file: &Path) {
    if !s.dirty {
        return;
    }
    s.saved_at = unsafe { GetTickCount64() };
    match kept::save(file, &s.log) {
        Ok(()) => s.dirty = false,
        Err(e) => log::debug(&format!("keeping the screen time failed: {e}")),
    }
}

impl Counter {
    pub fn start(file: PathBuf) -> Counter {
        let mut log: Log = kept::load(&file);
        log.forget(Day::today().number());
        let state = Arc::new(Mutex::new(State { log, saved_at: unsafe { GetTickCount64() }, ..State::default() }));
        let (shared, to) = (state.clone(), file.clone());
        net::spawn("screen-time", move || run(&shared, &to));
        Counter { state, file }
    }

    pub fn log(&self) -> Log {
        locked(&self.state).log.clone()
    }

    pub fn add_focus(&self, day: i64, ms: u64) {
        let mut s = locked(&self.state);
        s.log.add_focus(day, ms);
        s.dirty = true;
        save(&mut s, &self.file);
    }

    pub fn clear(&self) {
        let mut s = locked(&self.state);
        s.log = Log::default();
        s.dirty = true;
        save(&mut s, &self.file);
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        let mut s = locked(&self.state);
        s.off = true;
        save(&mut s, &self.file);
    }
}

fn run(state: &Mutex<State>, file: &Path) {
    let mut finder = Finder::default();
    let mut last = unsafe { GetTickCount64() };
    let (mut running, mut looks) = (BTreeSet::new(), 0);
    loop {
        std::thread::sleep(EVERY);
        let now = unsafe { GetTickCount64() };
        let ms = now - std::mem::replace(&mut last, now);
        let here = ms <= MOST_MS && present(idle_ms(), playing());
        let app = if here { finder.in_front() } else { None };
        if here {
            if looks % LOOKS == 0 {
                let known = locked(state).log.known().clone();
                running = finder.running(&known);
            }
            looks = looks.wrapping_add(1);
        }
        let mut s = locked(state);
        if s.off {
            return;
        }
        let today = Day::today().number();
        if here {
            let front = app.as_ref().map(|a| a.name.as_str());
            for name in running.iter().filter(|n| Some(n.as_str()) != front) {
                s.log.add_behind(today, name, ms);
                s.dirty = true;
            }
        }
        if let Some(app) = app {
            s.log.add(today, &app, ms);
            s.dirty = true;
        }
        if now - s.saved_at >= SAVE_MS {
            save(&mut s, file);
        }
    }
}

pub(super) fn present(idle: u32, playing: bool) -> bool {
    idle < AWAY_MS || playing
}

pub(crate) fn idle_ms() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if unsafe { GetLastInputInfo(&mut i) }.as_bool() { unsafe { GetTickCount() }.wrapping_sub(i.dwTime) } else { 0 }
}

pub(crate) fn playing() -> bool {
    let mut state = 0u32;
    let out = Some((&mut state as *mut u32).cast());
    let read = unsafe { CallNtPowerInformation(SystemExecutionState, None, 0, out, size_of::<u32>() as u32) };
    read.is_ok() && state & ES_DISPLAY_REQUIRED.0 != 0
}

pub(super) fn is_app(exe: &str, class: &str) -> bool {
    match file_of(exe).as_str() {
        "" => false,
        "explorer.exe" => FOLDERS.contains(&class),
        f => !NOT_APPS.contains(&f),
    }
}

pub(super) fn file_of(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub(super) fn is_windows_own(exe: &str) -> bool {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase();
    exe.to_lowercase().starts_with(&format!("{root}\\")) || file_of(exe) == "explorer.exe"
}

#[derive(Default)]
pub(super) struct Finder {
    last: Option<(isize, u32, Option<App>)>,
    names: HashMap<String, String>,
    procs: ProcReader,
}

impl Finder {
    pub(super) fn in_front(&mut self) -> Option<App> {
        let front = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) };
        if front.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
        if pid == std::process::id() {
            return None;
        }
        let key = (front.0 as isize, pid);
        if let Some((hwnd, p, app)) = &self.last
            && (*hwnd, *p) == key
        {
            return app.clone();
        }
        let (app_pid, path) = process_of(front);
        let exe = if path.is_empty() { self.image(app_pid) } else { path };
        let app = is_app(&exe, &class_of(front)).then(|| App { name: self.name(&exe), exe });
        self.last = Some((key.0, key.1, app.clone()));
        app
    }

    pub(super) fn running(&mut self, known: &BTreeMap<String, String>) -> BTreeSet<String> {
        let files: HashMap<String, &String> = known.iter().filter(|(_, exe)| !is_windows_own(exe)).map(|(name, exe)| (file_of(exe), name)).collect();
        let mut out = BTreeSet::new();
        for p in self.procs.read() {
            let Some(name) = files.get(&p.image.to_lowercase()) else { continue };
            let name = exe_path(p.id.pid).map_or_else(|| name.to_string(), |exe| self.name(&exe));
            if known.contains_key(&name) {
                out.insert(name);
            }
        }
        out
    }

    fn image(&mut self, pid: u32) -> String {
        self.procs.read().into_iter().find(|p| p.id.pid == pid).map(|p| p.image).unwrap_or_default()
    }

    pub(super) fn name(&mut self, exe: &str) -> String {
        if let Some(n) = self.names.get(exe) {
            return n.clone();
        }
        let file = Path::new(exe).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let name = file_description(exe).unwrap_or_else(|| display_fallback(&file));
        self.names.insert(exe.into(), name.clone());
        name
    }
}
