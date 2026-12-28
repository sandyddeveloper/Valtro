//! Centered Desktop Notes Folder Modal (`ValtroNotesModal`): unfolds cleanly at screen center
//! with Folder Icons, drag-and-drop between folders, interactive checklist strip, and outside-click close.

use std::cell::RefCell;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, HWND_TOPMOST, KillTimer, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow,
};

use super::desktop_check::toggle_task;
use super::desktop_drag::CardDrag;
use super::desktop_draw::{DeskAction, DeskHit, DragVisual, MODAL_H, MODAL_W, draw_modal};
use super::desktop_wnd::{self, create_hwnd};
use super::store::{NoteFilter, NotesStore};
use crate::clipboard::panel::tick_ms;
use crate::config::{Config, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::sidebar::fold::{compute_fold_plan, effective_pill_rect};
use crate::ui::field::Field;
use crate::ui::hover::animations_on;
use crate::ui::painter::{TextCache, draw_on};
use crate::ui::textbox::TextBox;
use crate::window::overlay;

pub(super) const TIMER_FOLD_DONE: usize = 121;
pub(super) const TIMER_EXT_WATCH: usize = 122;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase { Hidden, Opening, Open, Closing }

pub(super) struct NotesDesktopHost {
    pub hwnd: HWND,
    pub visual: IslandVisual,
    pub dev: RenderDevice,
    pub text: TextCache,
    pub tx: EventSender,
    pub cfg: Config,
    pub monitor: MonitorInfo,
    pub pill_rect: RectI,
    pub store: NotesStore,
    pub search: Field,
    pub editor: TextBox,
    pub editing_id: Option<u64>,
    pub scroll: f32,
    pub content_h: f32,
    pub grid_rect: RectF,
    pub hits: Vec<DeskHit>,
    pub folder_drops: Vec<(RectF, String)>,
    pub card_drag: Option<CardDrag>,
    pub phase: Phase,
    pub opened_ms: u64,
    pub was_ext_down: bool,
    pub copied_until: u64,
    pub exported_until: u64,
    pub modal_rect: RectI,
    pub hwnd_rect: RectI,
}

thread_local! {
    pub(super) static HOST: RefCell<Option<NotesDesktopHost>> = const { RefCell::new(None) };
}

impl NotesDesktopHost {
    pub(super) fn centered_rect(&self) -> RectI {
        let (s, m) = (self.monitor.scale.max(1.0), self.monitor.rect);
        let (w, h) = ((MODAL_W * s).round() as i32, (MODAL_H * s).round() as i32);
        let (left, top) = (m.left + (m.width() - w) / 2, m.top + (m.height() - h) / 2);
        RectI { left, top, right: left + w, bottom: top + h }
    }

    pub(super) fn sync_hwnd(&mut self, rect: RectI, sw: f32, sh: f32) {
        let _ = self.visual.set_backdrop_visible(true);
        if self.modal_rect.width() as f32 != sw || self.modal_rect.height() as f32 != sh || self.hwnd_rect == RectI::default() {
            let _ = self.visual.resize_content(&self.dev, sw, sh);
            self.visual.snap_content_next_shape();
            let _ = self.visual.set_shape(Vector2 { x: sw, y: sh }, Vector2::default(), self.cfg.island.radius_expanded * self.monitor.scale.max(1.0), None, 0.0, false);
        }
        if self.hwnd_rect != rect {
            self.hwnd_rect = rect;
            unsafe { let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE); }
        }
    }

    pub(super) fn redraw(&mut self) {
        if self.phase == Phase::Hidden { return; }
        let (theme, s) = (self.cfg.active_theme().clone(), self.monitor.scale.max(1.0));
        let full = RectF { x: 0.0, y: 0.0, w: self.modal_rect.width() as f32 / s, h: self.modal_rect.height() as f32 / s };
        let spec = self.cfg.taskbar.style.spec();
        let rad = self.cfg.island.radius_expanded.clamp(14.0, 28.0);
        let drag_vis = self.card_drag.as_ref().filter(|d| d.active).map(|d| DragVisual {
            note_id: d.note_id,
            title: d.title.as_str(),
            cursor: d.cursor_dip,
            hover_folder: d.hover_folder.as_deref(),
            accent: d.accent,
        });
        let (store, search, ed_id, ed, scr) = (&self.store, &self.search, self.editing_id, &mut self.editor, self.scroll);
        let (cu, eu) = (self.copied_until, self.exported_until);
        let mut res = None;
        let _ = draw_on(self.visual.content_surface(), &self.dev.dwrite, &self.text, &theme, s, |p| {
            res = Some(draw_modal(p, full, &theme, spec, rad, store, search, ed_id, ed, scr, cu, eu, drag_vis));
        });
        if let Some(out) = res {
            (self.hits, self.grid_rect, self.content_h, self.folder_drops) = (out.hits, out.grid, out.content_h, out.folder_drops);
            self.scroll = self.scroll.min((out.content_h - out.grid.h).max(0.0)).max(0.0);
        }
    }

    fn open_modal(&mut self, focus_id: Option<u64>) {
        if matches!(self.phase, Phase::Open | Phase::Opening) {
            if let Some(id) = focus_id && let Some(txt) = self.store.select_by_id(id) {
                (self.editing_id, _) = (Some(id), self.editor.set(&txt));
                self.editor.keys.focus(self.hwnd);
                self.redraw();
            }
            unsafe { let _ = ShowWindow(self.hwnd, SW_SHOW); let _ = SetForegroundWindow(self.hwnd); }
            return;
        }
        self.store.load(data_dir().join("notes.json"));
        (self.editing_id, self.scroll, self.card_drag, self.opened_ms) = (None, 0.0, None, unsafe { GetTickCount64() });
        if let Some(id) = focus_id && let Some(txt) = self.store.select_by_id(id) {
            (self.editing_id, _) = (Some(id), self.editor.set(&txt));
            self.search.release();
            self.editor.keys.focus(self.hwnd);
        }
        self.was_ext_down = unsafe { ((GetAsyncKeyState(i32::from(VK_LBUTTON.0)) | GetAsyncKeyState(i32::from(VK_RBUTTON.0))) as u16 & 0x8000) != 0 };
        overlay::set_click_through(self.hwnd, false);
        let _ = self.visual.reset_root_transform();
        self.modal_rect = self.centered_rect();
        self.sync_hwnd(self.modal_rect, self.modal_rect.width() as f32, self.modal_rect.height() as f32);
        self.phase = Phase::Open;
        self.redraw();
        if animations_on() {
            let s = self.monitor.scale.max(1.0);
            let pill = effective_pill_rect(self.pill_rect, self.monitor.rect, s);
            let plan = compute_fold_plan(self.modal_rect, pill, (MODAL_W * 0.5, MODAL_H * 0.28), s);
            self.phase = Phase::Opening;
            self.sync_hwnd(plan.union, self.modal_rect.width() as f32, self.modal_rect.height() as f32);
            let _ = self.visual.unfold_from_pill(plan.hub_px, plan.end_off, plan.start_off, plan.pill_scale, 170);
            unsafe { SetTimer(Some(self.hwnd), TIMER_FOLD_DONE, 240, None); }
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            SetTimer(Some(self.hwnd), TIMER_EXT_WATCH, 25, None);
        }
    }

    pub(super) fn close_modal(&mut self) {
        if matches!(self.phase, Phase::Hidden | Phase::Closing) { return; }
        self.card_drag = None;
        if self.editing_id.is_some() { self.save_and_notify(); }
        (self.search.release(), self.editor.keys.release());
        overlay::set_click_through(self.hwnd, true);
        unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_EXT_WATCH); }
        if animations_on() && self.modal_rect.width() > 0 {
            self.phase = Phase::Closing;
            let s = self.monitor.scale.max(1.0);
            let pill = effective_pill_rect(self.pill_rect, self.monitor.rect, s);
            let plan = compute_fold_plan(self.modal_rect, pill, (MODAL_W * 0.5, MODAL_H * 0.28), s);
            self.sync_hwnd(plan.union, self.modal_rect.width() as f32, self.modal_rect.height() as f32);
            let _ = self.visual.fold_into_pill(plan.hub_px, plan.start_off, plan.end_off, plan.pill_scale, 185);
            unsafe { SetTimer(Some(self.hwnd), TIMER_FOLD_DONE, 250, None); }
        } else {
            self.finish_hide();
        }
    }

    pub(super) fn finish_hide(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_FOLD_DONE);
            let _ = KillTimer(Some(self.hwnd), TIMER_EXT_WATCH);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.phase = Phase::Hidden;
        let _ = self.visual.reset_root_transform();
        overlay::set_click_through(self.hwnd, false);
        self.hwnd_rect = RectI::default();
        self.tx.send(AppEvent::SidebarMerged);
    }

    pub(super) fn save_and_notify(&mut self) {
        if self.editing_id.is_some() { self.store.update_open_text(self.editor.text()); }
        self.store.save(true);
        self.tx.send(AppEvent::NotesChanged);
    }

    pub(super) fn handle_click(&mut self, lp: LPARAM) {
        let (x, y) = self.dip_at(lp);
        if self.editing_id.is_some() && self.editor.press(x, y) {
            self.search.release();
            self.editor.keys.focus(self.hwnd);
            self.redraw();
            return;
        }
        let Some(hit) = self.hits.iter().rev().find(|h| h.rect.contains(x, y)).cloned() else { return };
        match hit.action {
            DeskAction::Close => self.close_modal(),
            DeskAction::FocusSearch => { self.editor.keys.release(); self.search.focus(self.hwnd); self.redraw(); }
            DeskAction::NewNote => if let Some(txt) = self.store.new_note() {
                self.editing_id = self.store.notes.get(self.store.open).map(|n| n.id);
                self.editor.set(&txt);
                self.search.release();
                self.editor.keys.focus(self.hwnd);
                self.save_and_notify();
                self.redraw();
            }
            DeskAction::SelectFolder(name) => {
                self.store.filter = match name.as_str() { "All" => NoteFilter::All, "Trash" => NoteFilter::Trash, f => NoteFilter::Folder(f.into()) };
                self.scroll = 0.0;
                self.redraw();
            }
            DeskAction::BackToFolders => { self.save_and_notify(); self.editing_id = None; self.editor.keys.release(); self.redraw(); }
            DeskAction::EditCard(id) => if let Some(txt) = self.store.select_by_id(id) {
                (self.editing_id, _) = (Some(id), self.editor.set(&txt));
                self.search.release();
                self.editor.keys.focus(self.hwnd);
                self.redraw();
            }
            DeskAction::DeleteCard(id) => {
                if self.editing_id.is_none() { let _ = self.store.select_by_id(id); self.store.delete_armed = Some(tick_ms()); }
                if let Some(txt) = self.store.delete_open() { self.editor.set(&txt); self.editing_id = None; }
                self.save_and_notify();
                self.redraw();
            }
            DeskAction::RestoreCard(id) => { let _ = self.store.select_by_id(id); let _ = self.store.restore_open(); self.save_and_notify(); self.redraw(); }
            DeskAction::PinCard(id) => { let _ = self.store.select_by_id(id); self.store.toggle_pin_open(); self.tx.send(AppEvent::NotesChanged); self.redraw(); }
            DeskAction::SetFolder(f) => { self.store.set_open_folder(&f); self.tx.send(AppEvent::NotesChanged); self.redraw(); }
            DeskAction::SetColor(c) => { self.store.set_open_color(c); self.tx.send(AppEvent::NotesChanged); self.redraw(); }
            DeskAction::InsertCheck => { for ch in "\n- [ ] ".chars() { self.editor.on_char(ch, self.hwnd); } self.save_and_notify(); self.redraw(); }
            DeskAction::ToggleCheck(line_idx) => if let Some(updated) = toggle_task(self.editor.text(), line_idx) {
                let prev_scroll = self.editor.scroll;
                self.editor.set(&updated);
                self.editor.scroll = prev_scroll;
                self.save_and_notify();
                self.redraw();
            }
            DeskAction::CopyOpen => if let Some(n) = self.store.open_note() { let _ = crate::clipboard::watch::write(self.hwnd, crate::clipboard::watch::Payload::Text(&n.text)); self.copied_until = tick_ms() + 1800; self.redraw(); }
            DeskAction::ExportOpen => if self.store.export_open_md().is_some() { self.exported_until = tick_ms() + 1800; self.redraw(); }
        }
    }
}

pub fn sync(cfg: &Config, dev: &RenderDevice, tx: &EventSender, monitor: MonitorInfo, pill_rect: RectI) {
    desktop_wnd::set_env(cfg, dev, tx, &monitor, pill_rect);
    HOST.with(|cell| {
        if let Some(h) = cell.borrow_mut().as_mut() {
            (h.cfg, h.monitor, h.pill_rect) = (cfg.clone(), monitor, pill_rect);
            let _ = h.visual.set_theme(cfg.active_theme());
        }
    });
}

fn open_with(focus_id: Option<u64>) {
    let Some((cfg, dev, tx, monitor, pill_rect)) = desktop_wnd::get_env() else { return };
    HOST.with(|cell| {
        let Ok(mut b) = cell.try_borrow_mut() else { return };
        if b.is_none() && let Ok(hwnd) = create_hwnd() && let Ok(mut visual) = IslandVisual::new(&dev, hwnd) {
            visual.content_from_island();
            let _ = visual.set_theme(cfg.active_theme());
            *b = Some(NotesDesktopHost {
                hwnd, visual, dev, text: TextCache::default(), tx, cfg, monitor, pill_rect,
                store: NotesStore::default(), search: Field::default(), editor: TextBox::default(),
                editing_id: None, scroll: 0.0, content_h: 0.0, grid_rect: RectF::default(),
                hits: Vec::new(), folder_drops: Vec::new(), card_drag: None, phase: Phase::Hidden,
                opened_ms: 0, was_ext_down: false, copied_until: 0, exported_until: 0,
                modal_rect: RectI::default(), hwnd_rect: RectI::default(),
            });
        }
        if let Some(h) = b.as_mut() { h.open_modal(focus_id); }
    });
}

pub fn open() { open_with(None); }
pub fn open_note(id: u64) { open_with(Some(id)); }
pub fn shutdown() {
    desktop_wnd::clear_env();
    let hwnd = HOST.with(|cell| cell.borrow_mut().take().map(|h| h.hwnd));
    if let Some(hwnd) = hwnd { unsafe { let _ = DestroyWindow(hwnd); } }
}
