//! Executing menu commands (pinning, closing, ending tasks, launching).

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, SetTimer};

use super::MenuCmd;
use super::menu_lines::{end_program, to_end};
use crate::events::AppEvent;
use crate::log;
use crate::taskbar::bar::BarHit;
use crate::taskbar::tasks::Group;
use crate::taskbar::{Host, LANG_MS, TIMER_LANG, jumplist, lang, pins, winwatch};

impl Host {
    /// Does what a menu line says.
    pub(super) fn run_menu(&mut self, i: usize, cmd: MenuCmd) {
        let groups = self.bar_groups(i);
        let find = |key: &str| groups.iter().position(|g| g.key == key);
        match cmd {
            MenuCmd::TogglePin(key) => {
                if let Some(g) = find(&key) {
                    self.toggle_pin(&groups[g]);
                }
            }
            MenuCmd::CloseAll(key) => {
                if let Some(g) = find(&key) {
                    groups[g].windows.iter().for_each(|w| winwatch::close(*w));
                }
            }
            MenuCmd::EndTask(key) => {
                if let Some(g) = find(&key) {
                    self.end_task(&groups[g]);
                    self.sweep_tray_soon(self.bars[i].hwnd);
                }
            }
            MenuCmd::Launch(key) => {
                if let Some(g) = find(&key) {
                    self.launch_group(&groups[g]);
                }
            }
            MenuCmd::Jump(action) => { jumplist::launch_item(&action); }
            MenuCmd::Open(key) => {
                if let Some(g) = find(&key) {
                    let anchor = self.bars[i].part_on_screen(BarHit::More);
                    self.click_task(i, g, anchor);
                }
            }
            MenuCmd::Run(c) => self.tx.send(AppEvent::Run(c)),
            MenuCmd::Start(exe) => crate::controls::system::open(&exe),
            MenuCmd::SetAutohide(on) => self.save("autohide", if on { "true" } else { "false" }),
            MenuCmd::Language(hkl) => {
                lang::switch_to(self.lang_target, hkl);
                // The app takes it a moment later; the label follows then.
                unsafe {
                    SetTimer(Some(self.bars[i].hwnd), TIMER_LANG, LANG_MS, None);
                }
            }
        }
    }

    /// Ends the app's programs; Explorer's windows are only closed.
    fn end_task(&self, g: &Group) {
        let running: Vec<(u32, &str, isize)> = g
            .windows
            .iter()
            .map(|&h| {
                let mut pid = 0u32;
                unsafe {
                    GetWindowThreadProcessId(HWND(h as *mut _), Some(&mut pid));
                }
                (pid, self.tasks.window(h).map_or("", |w| w.exe.as_str()), h)
            })
            .collect();
        let pids: Vec<(u32, &str)> = running.iter().map(|&(p, e, _)| (p, e)).collect();
        let ending = to_end(&pids, unsafe { GetCurrentProcessId() });
        for &(pid, _, h) in &running {
            if !ending.contains(&pid) {
                winwatch::close(h);
            }
        }
        ending.into_iter().for_each(end_program);
    }

    fn toggle_pin(&mut self, g: &Group) {
        let list = self.cfg.pinned.clone().unwrap_or_default();
        let unpinned = g.pin.and_then(|slot| list.get(slot).cloned());
        let new = match g.pin {
            Some(slot) => pins::pinned_without(&list, slot),
            None => match self.launch_entry(g) {
                Some(e) => pins::pinned_with(&list, &e),
                None => return,
            },
        };
        self.set_pinned(new);
        // Off Windows' own taskbar too, or Start still offers to unpin it (#38).
        if let Some(entry) = unpinned {
            let done = pins::unpin_from_windows(&entry);
            log::debug(&format!("taskbar: unpinned in Windows too: {done}"));
        }
    }
}
