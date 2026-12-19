//! Declarative menu line definitions and End Task eligibility rules.

use windows::core::w;

use super::{
    GLYPH_CLOSE, GLYPH_END, GLYPH_PAUSE, GLYPH_PIN, GLYPH_PLAY, GLYPH_REFRESH, GLYPH_SETTINGS, GLYPH_TASKBAR, GLYPH_TASK_MANAGER, GLYPH_UNPIN, MenuCmd,
    TASK_MANAGER_EXE,
};
use crate::controls::registry::read_number;
use crate::i18n::tr;
use crate::log;
use crate::window::tray::TrayCommand;

/// A line of an app's right-click menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TaskLine {
    Pin,
    Unpin,
    CloseOne,
    CloseAll,
    /// Ends the app's programs, as Windows' taskbar can.
    EndTask,
}

impl TaskLine {
    pub(super) fn label(self) -> &'static str {
        match self {
            TaskLine::Pin => k!("Pin to taskbar"),
            TaskLine::Unpin => k!("Unpin from taskbar"),
            TaskLine::CloseOne => k!("Close window"),
            TaskLine::CloseAll => k!("Close all windows"),
            TaskLine::EndTask => k!("End task"),
        }
    }

    pub(super) fn glyph(self) -> char {
        match self {
            TaskLine::Pin => GLYPH_PIN,
            TaskLine::Unpin => GLYPH_UNPIN,
            TaskLine::CloseOne | TaskLine::CloseAll => GLYPH_CLOSE,
            TaskLine::EndTask => GLYPH_END,
        }
    }
}

/// An app's menu: pin or unpin, and close what is open; with `end_task`
/// (Windows' own switch for it), end it too.
pub(super) fn task_lines(pinned: bool, windows: usize, end_task: bool) -> Vec<TaskLine> {
    let pin = if pinned { TaskLine::Unpin } else { TaskLine::Pin };
    let mut v = match windows {
        0 => vec![pin],
        1 => vec![pin, TaskLine::CloseOne],
        _ => vec![pin, TaskLine::CloseAll],
    };
    if windows > 0 && end_task {
        v.push(TaskLine::EndTask);
    }
    v
}

/// A line of the dock's own right-click menu: PixelPerch's commands (also on
/// the tray icon's menu, which can be hidden), with the dock's own between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DockLine {
    /// Install the update that is ready.
    Update,
    /// Windows' Task Manager, as on Windows' own taskbar menu.
    TaskManager,
    Settings,
    /// Pause the notch, or show it again while paused.
    Pause(bool),
    /// Turn the dock's auto-hide on or off.
    Autohide(bool),
    WindowsTaskbar,
    Restart,
    Quit,
}

impl DockLine {
    pub(super) fn label(self) -> &'static str {
        match self {
            DockLine::Update => k!("Install update"),
            DockLine::TaskManager => k!("Task Manager"),
            DockLine::Settings => k!("Settings"),
            DockLine::Pause(paused) => if paused { k!("Show notch") } else { k!("Pause notch") },
            DockLine::Autohide(on) => if on { k!("Turn auto-hide on") } else { k!("Turn auto-hide off") },
            DockLine::WindowsTaskbar => k!("Show Windows' taskbar"),
            DockLine::Restart => k!("Restart"),
            DockLine::Quit => k!("Quit"),
        }
    }

    pub(super) fn glyph(self) -> Option<char> {
        match self {
            DockLine::Update => None,
            DockLine::TaskManager => Some(GLYPH_TASK_MANAGER),
            DockLine::Settings => Some(GLYPH_SETTINGS),
            DockLine::Pause(paused) => Some(if paused { GLYPH_PLAY } else { GLYPH_PAUSE }),
            DockLine::Autohide(on) => Some(if on { GLYPH_UNPIN } else { GLYPH_PIN }),
            DockLine::WindowsTaskbar => Some(GLYPH_TASKBAR),
            DockLine::Restart => Some(GLYPH_REFRESH),
            DockLine::Quit => Some(GLYPH_CLOSE),
        }
    }

    pub(super) fn cmd(self) -> MenuCmd {
        match self {
            DockLine::Update => MenuCmd::Run(TrayCommand::Update),
            DockLine::TaskManager => MenuCmd::Start(TASK_MANAGER_EXE.into()),
            DockLine::Settings => MenuCmd::Run(TrayCommand::OpenSettings),
            DockLine::Pause(_) => MenuCmd::Run(TrayCommand::TogglePause),
            DockLine::Autohide(on) => MenuCmd::SetAutohide(on),
            DockLine::WindowsTaskbar => MenuCmd::Run(TrayCommand::ShowWindowsTaskbar),
            DockLine::Restart => MenuCmd::Run(TrayCommand::Restart),
            DockLine::Quit => MenuCmd::Run(TrayCommand::Quit),
        }
    }
}

/// The dock menu's lines, top to bottom: a ready update first, Task Manager,
/// then Settings and Pause, auto-hide, Windows' taskbar back while ours replaces
/// it, and Restart and Quit last.
pub(super) fn dock_lines(paused: bool, hides: bool, windows_taskbar: bool, update: bool) -> Vec<DockLine> {
    let mut v = Vec::new();
    if update {
        v.push(DockLine::Update);
    }
    v.push(DockLine::TaskManager);
    v.push(DockLine::Settings);
    v.push(DockLine::Pause(paused));
    v.push(DockLine::Autohide(!hides));
    if windows_taskbar {
        v.push(DockLine::WindowsTaskbar);
    }
    v.push(DockLine::Restart);
    v.push(DockLine::Quit);
    v
}

/// Whether "End task" is on in Windows (Settings, System, Advanced or For
/// developers). Newer Windows keeps it a key deeper than older.
pub(super) fn windows_offers_end_task() -> bool {
    let name = w!("TaskbarEndTask");
    let now = read_number(w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarDeveloperSettings"), name);
    now.or_else(|| read_number(w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"), name)) == Some(1)
}

/// The programs to end, each once, from the app's windows' (process id,
/// program path). Never PixelPerch (`own`), and never Explorer: that would
/// take the desktop and taskbar down; its windows are closed instead.
pub(super) fn to_end(running: &[(u32, &str)], own: u32) -> Vec<u32> {
    let mut v: Vec<u32> = Vec::new();
    for &(pid, exe) in running {
        let explorer = exe.rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"));
        if pid != 0 && pid != own && !explorer && !v.contains(&pid) {
            v.push(pid);
        }
    }
    v
}

/// Ends a program the person asked to end. Fails quietly for ones running
/// as administrator.
pub(super) fn end_program(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    unsafe {
        match OpenProcess(PROCESS_TERMINATE, false, pid) {
            Ok(h) => {
                if let Err(e) = TerminateProcess(h, 1) {
                    log::debug(&format!("taskbar: end task failed: {e}"));
                }
                let _ = CloseHandle(h);
            }
            Err(e) => log::debug(&format!("taskbar: end task not allowed: {e}")),
        }
    }
}

pub(super) fn section_title(raw: &str) -> String {
    match raw {
        "Tasks" => tr("Tasks").to_string(),
        "Pinned" => tr("Pinned").to_string(),
        "Recent" => tr("Recent").to_string(),
        "Frequent" => tr("Frequent").to_string(),
        other => other.to_string(),
    }
}
