//! Files dragged onto the dock: dropped on an app they open with it;
//! resting on a running app brings its window forward, to drop them there;
//! a program or shortcut dropped beside the apps is pinned.

#[cfg(test)]
#[path = "drop_tests.rs"]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium,
    RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::HDROP;
use windows::core::{Ref, Result, implement};

use super::bar::DockDropHint;
use super::buttons::now_ms;
use super::drop_launch::*;
use super::hide::Place;
use super::pins::{self, PinTarget};
use super::tasks::Group;
use super::{Host, enter, winwatch};
use crate::clipboard::watch::files_in;
use crate::events::AppEvent;
use crate::log;

/// How long a drag rests on a running app before its window comes (ms).
const SPRING_MS: u64 = 600;

/// What a drag over the dock is on, and since when.
#[derive(Default)]
pub(super) struct DragOver {
    key: String,
    since: u64,
    sprung: bool,
}

/// Takes drags over one dock's window.
#[implement(IDropTarget)]
struct Target {
    hwnd: isize,
    /// The drag carries files; some could be pinned.
    has_files: AtomicBool,
    can_pin: AtomicBool,
}

/// What a drag brings.
#[derive(Clone, Copy)]
struct Carried {
    files: bool,
    can_pin: bool,
}

fn hdrop_format() -> FORMATETC {
    FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

pub fn dropped_files(data: &IDataObject) -> Vec<String> {
    unsafe {
        let Ok(mut m) = data.GetData(&hdrop_format()) else { return Vec::new() };
        let files = files_in(HDROP(m.u.hGlobal.0));
        ReleaseStgMedium(&mut m);
        files
    }
}

impl Target {
    fn over(&self, pt: &POINTL) -> DROPEFFECT {
        let hwnd = HWND(self.hwnd as *mut _);
        let carried = Carried { files: self.has_files.load(Ordering::Relaxed), can_pin: self.can_pin.load(Ordering::Relaxed) };
        enter(|slot| slot.as_mut().map(|h| h.drag_over(hwnd, pt.x, pt.y, carried))).flatten().unwrap_or(DROPEFFECT_NONE)
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let files = data.as_ref().map(dropped_files).unwrap_or_default();
        self.has_files.store(!files.is_empty(), Ordering::Relaxed);
        self.can_pin.store(pinnable(&files).next().is_some(), Ordering::Relaxed);
        self.set(effect, pt);
        Ok(())
    }

    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.set(effect, pt);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        let hwnd = HWND(self.hwnd as *mut _);
        enter(|slot| slot.iter_mut().for_each(|h| h.drag_left(hwnd)));
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.set(effect, pt);
        let files = data.as_ref().map(dropped_files).unwrap_or_default();
        let hwnd = HWND(self.hwnd as *mut _);
        enter(|slot| {
            for h in slot.iter_mut() {
                h.dropped(hwnd, pt.x, pt.y, &files);
                h.drag_left(hwnd);
            }
        });
        Ok(())
    }
}

impl Target_Impl {
    /// What a drop here would do, within what the source allows.
    fn set(&self, effect: *mut DROPEFFECT, pt: &POINTL) {
        let want = self.over(pt);
        // SAFETY: OLE passes a valid effect for the call (checked anyway).
        if let Some(e) = unsafe { effect.as_mut() } {
            let allowed = DROPEFFECT(e.0 & want.0);
            *e = if allowed.0 == 0 && want.0 != 0 { DROPEFFECT(e.0 & DROPEFFECT_COPY.0) } else { allowed };
        }
    }
}

/// Lets `hwnd` take drags.
pub(super) fn accept(hwnd: HWND) {
    let target: IDropTarget = Target { hwnd: hwnd.0 as isize, has_files: AtomicBool::new(false), can_pin: AtomicBool::new(false) }.into();
    if let Err(e) = unsafe { RegisterDragDrop(hwnd, &target) } {
        log::debug(&format!("taskbar: no drops: {e}"));
    }
}

pub(super) fn refuse(hwnd: HWND) {
    unsafe {
        let _ = RevokeDragDrop(hwnd);
    }
}

impl Host {
    fn drag_over(&mut self, hwnd: HWND, x: i32, y: i32, carried: Carried) -> DROPEFFECT {
        let Some(i) = self.bar_index(hwnd) else { return DROPEFFECT_NONE };
        if self.bars[i].hiding.place() != Place::Out {
            self.call_out(i);
            return DROPEFFECT_NONE;
        }
        let (x, y) = (x - self.bars[i].rect.left, y - self.bars[i].rect.top);
        let part = self.bars[i].hit(x, y);
        self.set_hover(i, part);
        let phone = crate::phone::connected_device().is_some();
        let kind = classify_drop(part, carried.files, carried.can_pin, phone);
        let next_hint = match kind {
            DropTargetKind::Shelf => Some(DockDropHint::Shelf),
            DropTargetKind::Phone => Some(DockDropHint::Phone),
            _ => None,
        };
        if self.bars[i].drop_hint != next_hint {
            self.bars[i].drop_hint = next_hint;
            self.bars[i].repaint(&self.dev, &self.text, &self.theme);
        }
        match kind {
            DropTargetKind::App(g) => {
                let Some(group) = self.bar_groups(i).get(g).cloned() else { return DROPEFFECT_NONE };
                self.spring(&group);
                DROPEFFECT_COPY
            }
            DropTargetKind::Pin => {
                self.over = DragOver::default();
                DROPEFFECT_LINK
            }
            DropTargetKind::Shelf | DropTargetKind::Phone => {
                self.over = DragOver::default();
                DROPEFFECT_COPY
            }
            DropTargetKind::None => {
                self.over = DragOver::default();
                DROPEFFECT_NONE
            }
        }
    }

    /// A drag resting on a running app brings its window forward.
    fn spring(&mut self, g: &Group) {
        let now = now_ms();
        if self.over.key != g.key {
            self.over = DragOver { key: g.key.clone(), since: now, sprung: false };
        } else if !self.over.sprung && now.saturating_sub(self.over.since) >= SPRING_MS {
            self.over.sprung = true;
            if let Some(w) = g.windows.first() {
                winwatch::activate(*w);
            }
        }
    }

    fn drag_left(&mut self, hwnd: HWND) {
        self.over = DragOver::default();
        if let Some(i) = self.bar_index(hwnd) {
            if self.bars[i].drop_hint.take().is_some() {
                self.bars[i].repaint(&self.dev, &self.text, &self.theme);
            }
            self.set_hover(i, None);
        }
    }

    fn dropped(&mut self, hwnd: HWND, x: i32, y: i32, files: &[String]) {
        let files: Vec<String> = files.iter().filter(|f| sound(f)).cloned().collect();
        let Some(i) = self.bar_index(hwnd) else { return };
        if self.bars[i].drop_hint.take().is_some() {
            self.bars[i].repaint(&self.dev, &self.text, &self.theme);
        }
        if files.is_empty() {
            return;
        }
        let part = self.bars[i].hit(x - self.bars[i].rect.left, y - self.bars[i].rect.top);
        let can_pin = pinnable(&files).next().is_some();
        let phone = crate::phone::connected_device().is_some();
        match classify_drop(part, true, can_pin, phone) {
            DropTargetKind::App(g) => {
                if let Some(group) = self.bar_groups(i).get(g).cloned()
                    && !self.open_files(&group, &files)
                {
                    log::debug("taskbar: dropped files failed to open");
                }
            }
            DropTargetKind::Pin => {
                let list = self.cfg.pinned.clone().unwrap_or_default();
                let new = pinnable(&files).fold(list.clone(), |l, f| pins::pinned_with(&l, f));
                if new != list {
                    self.set_pinned(new);
                }
            }
            DropTargetKind::Phone => {
                self.tx.send(AppEvent::DockDrop { files, phone: true });
            }
            DropTargetKind::Shelf => {
                self.tx.send(AppEvent::DockDrop { files, phone: false });
            }
            DropTargetKind::None => {}
        }
    }

    fn open_files(&self, g: &Group, files: &[String]) -> bool {
        let running = self.first_window(g).map(|w| w.exe.clone()).filter(|e| !e.is_empty());
        match self.launch_entry(g).map(|e| pins::pin_target(&e)) {
            Some(PinTarget::App(id)) if id.contains('!') => pins::valid_app_id(&id) && open_with_app(&id, files).is_ok(),
            Some(PinTarget::Path(p)) => open_with_program(&p, files),
            // A desktop app known by its id: the program behind it.
            Some(PinTarget::App(id)) => {
                let program = running.or_else(|| pins::keys_for(&format!("shell:AppsFolder\\{id}")).exe).or_else(|| pins::program_of_app(&id));
                program.is_some_and(|p| open_with_program(&p, files))
            }
            None => false,
        }
    }
}
