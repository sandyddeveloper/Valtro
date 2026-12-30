//! Host message routing, keyboard navigation, and click actions for `AppsModal`.

use std::path::PathBuf;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, VK_BACK, VK_ESCAPE, VK_RETURN, VK_SPACE};
use windows::Win32::UI::WindowsAndMessaging::{
    SetForegroundWindow, WM_CHAR, WM_CLOSE, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_RBUTTONUP,
};

use super::items::{desktop_roots, filter_entries, launch_entry};
use super::open_with::{OpenWithChoice, OpenWithMenu, choices_for, launch_choice};
use super::open_with_ui::{pick_custom_exe, pin_custom_exe};
use super::quick_look::QuickLook;
use super::render::ModalHit;
use super::AppsModal;
use super::super::bar::BarHit;
use super::super::buttons::now_ms;
use super::super::windows_events::track_leave;
use super::super::{Host, WM_MOUSELEAVE, desktop_hide, point};
use crate::config::AppsLayout;
use crate::log;
use crate::settings::edit::save_key;

const REOPEN_MS: u64 = 300;
const WHEEL_STEP: f32 = 38.0;

enum Action {
    None,
    Close,
    Launch(PathBuf),
}

impl Host {
    pub(in crate::taskbar) fn toggle_apps_modal(&mut self, i: usize) {
        self.close_flyout();
        self.close_snap_modal();
        if self.apps_modal.is_some() {
            self.close_apps_modal();
            return;
        }
        if let Some((bar, at)) = self.last_apps_close
            && bar == i
            && now_ms().saturating_sub(at) < REOPEN_MS
        {
            return;
        }
        let Some(anchor) = self.bars[i].part_on_screen(BarHit::Apps) else { return };
        let mon = self.bars[i].monitor.clone();
        let side = self.bars[i].side;
        match AppsModal::open(&self.dev, &self.theme, &self.text, &self.cfg, anchor, mon, side, i) {
            Ok(m) => self.apps_modal = Some(m),
            Err(e) => log::debug(&format!("taskbar apps modal failed: {e}")),
        }
    }

    pub(in crate::taskbar) fn close_apps_modal(&mut self) {
        if let Some(m) = self.apps_modal.take() {
            self.last_apps_close = Some((m.bar, now_ms()));
        }
    }

    pub(in crate::taskbar) fn on_apps_modal(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let action = match msg {
            WM_CLOSE => self.handle_apps_close(),
            WM_MOUSEMOVE => {
                self.handle_apps_move(lp);
                Action::None
            }
            WM_MOUSELEAVE => {
                if let Some(m) = self.apps_modal.as_mut() {
                    m.tracking = false;
                    if m.hover.take().is_some() {
                        if m.open_with.is_some() {
                            m.draw(&self.dev, &self.text, &self.theme);
                        } else {
                            m.apply_hover(None, &self.theme);
                        }
                    }
                }
                Action::None
            }
            WM_MOUSEWHEEL => {
                if let Some(m) = self.apps_modal.as_mut() {
                    let delta = (wp.0 >> 16) as u16 as i16;
                    let next = (m.scroll - f32::from(delta) / 120.0 * WHEEL_STEP).clamp(0.0, m.max_scroll);
                    if (next - m.scroll).abs() > 0.1 { m.scroll = next; m.draw(&self.dev, &self.text, &self.theme); }
                }
                Action::None
            }
            WM_CHAR => {
                if let Some(m) = self.apps_modal.as_mut() && let Some(ch) = char::from_u32(wp.0 as u32) && !matches!(ch, '\r' | '\n' | '\u{1b}') {
                    m.query.type_char(ch);
                    m.scroll = 0.0;
                    m.draw(&self.dev, &self.text, &self.theme);
                }
                Action::None
            }
            WM_KEYDOWN => self.handle_apps_key(wp.0 as u16),
            WM_RBUTTONUP => self.handle_apps_right_click(lp),
            WM_LBUTTONUP => self.handle_apps_left_click(lp),
            _ => return None,
        };
        match action {
            Action::None => {}
            Action::Close => self.close_apps_modal(),
            Action::Launch(path) => { self.close_apps_modal(); launch_entry(&path); }
        }
        Some(LRESULT(0))
    }

    fn handle_apps_close(&mut self) -> Action {
        let Some(m) = self.apps_modal.as_mut() else { return Action::None };
        if now_ms() >= m.ignore_blur_until { return Action::Close; }
        unsafe { let _ = SetForegroundWindow(m.hwnd); }
        m.query.focus(m.hwnd);
        Action::None
    }

    fn handle_apps_move(&mut self, lp: LPARAM) {
        let Some(m) = self.apps_modal.as_mut() else { return };
        track_leave(m.hwnd, TME_LEAVE);
        m.tracking = true;
        let (px, py) = point(lp);
        let (x, y) = (px as f32 / m.scale, py as f32 / m.scale);
        let hit = m.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h.clone());
        let hover_hit = hit.filter(|h| !matches!(h, ModalHit::OpenWithDismiss | ModalHit::OpenWithSheet | ModalHit::QuickLookDismiss | ModalHit::QuickLookSheet));
        if hover_hit != m.hover {
            m.hover = hover_hit;
            if m.open_with.is_some() || m.quick_look.is_some() {
                m.draw(&self.dev, &self.text, &self.theme);
            } else {
                let rect = m.hover.as_ref().and_then(|h| m.hits.iter().rev().find(|(_, x)| x == h)).map(|(r, _)| *r);
                m.apply_hover(rect, &self.theme);
            }
        }
    }

    fn handle_apps_key(&mut self, vk: u16) -> Action {
        let Some(m) = self.apps_modal.as_mut() else { return Action::None };
        if vk == VK_ESCAPE.0 {
            if m.open_with.take().is_some() || m.quick_look.take().is_some() { m.draw(&self.dev, &self.text, &self.theme); return Action::None; }
            if !m.query.text.is_empty() { m.query.text.clear(); m.scroll = 0.0; m.draw(&self.dev, &self.text, &self.theme); return Action::None; }
            if m.nav_stack.pop().is_some() { m.reload_entries(&self.dev); m.draw(&self.dev, &self.text, &self.theme); return Action::None; }
            return Action::Close;
        }
        if vk == VK_SPACE.0 && m.query.text.is_empty() && m.open_with.is_none() {
            if m.quick_look.take().is_some() { m.draw(&self.dev, &self.text, &self.theme); return Action::None; }
            let filtered = filter_entries(&m.entries, &m.query.text);
            let entry = match &m.hover { Some(ModalHit::Entry(idx)) => filtered.get(*idx), _ => filtered.first() };
            if let Some(e) = entry {
                m.quick_look = Some(QuickLook::open(&self.dev, &e.path));
                m.hover = None;
                m.draw(&self.dev, &self.text, &self.theme);
            }
            return Action::None;
        }
        if vk == VK_BACK.0 && m.query.text.is_empty() {
            if m.nav_stack.pop().is_some() {
                m.reload_entries(&self.dev);
                m.draw(&self.dev, &self.text, &self.theme);
            }
            return Action::None;
        }
        if vk == VK_RETURN.0 {
            let filtered = filter_entries(&m.entries, &m.query.text);
            if let Some(first) = filtered.first() {
                if first.is_dir {
                    m.nav_stack.push(first.path.clone());
                    m.query.text.clear();
                    m.reload_entries(&self.dev);
                    m.draw(&self.dev, &self.text, &self.theme);
                } else {
                    return Action::Launch(first.path.clone());
                }
            }
        }
        Action::None
    }

    fn handle_apps_right_click(&mut self, lp: LPARAM) -> Action {
        let Some(m) = self.apps_modal.as_mut() else { return Action::None };
        let (px, py) = point(lp);
        let (x, y) = (px as f32 / m.scale, py as f32 / m.scale);
        let target = match m.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h.clone()) {
            Some(ModalHit::Entry(idx)) => filter_entries(&m.entries, &m.query.text).get(idx).map(|e| e.path.clone()),
            Some(ModalHit::OpenCurrent) => m.nav_stack.last().cloned().or_else(|| desktop_roots().into_iter().next()),
            _ => None,
        };
        if let Some(path) = target {
            let choices = choices_for(&path);
            m.open_with = Some(OpenWithMenu { target: path, anchor: (x, y), choices });
            m.hover = None;
            m.draw(&self.dev, &self.text, &self.theme);
        }
        Action::None
    }

    fn handle_apps_left_click(&mut self, lp: LPARAM) -> Action {
        let Some(m) = self.apps_modal.as_mut() else { return Action::None };
        let (px, py) = point(lp);
        let (x, y) = (px as f32 / m.scale, py as f32 / m.scale);
        let hit = m.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h.clone());
        match hit {
            Some(ModalHit::OpenWithItem(idx)) => {
                if let Some(menu) = m.open_with.as_mut() && let Some(choice) = menu.choices.get(idx).cloned() {
                    if matches!(choice, OpenWithChoice::PinCustomApp) {
                        m.ignore_blur_until = now_ms() + 10_000;
                        let target = menu.target.clone();
                        if let Some(exe) = pick_custom_exe() { pin_custom_exe(&target, exe); menu.choices = choices_for(&target); }
                        m.draw(&self.dev, &self.text, &self.theme);
                        return Action::None;
                    }
                    let target = menu.target.clone();
                    m.open_with = None;
                    launch_choice(&choice, &target);
                    return Action::Close;
                }
            }
            Some(ModalHit::OpenWithSheet) | Some(ModalHit::QuickLookSheet) => return Action::None,
            Some(ModalHit::OpenWithDismiss) | Some(ModalHit::OpenWithClose) => { m.open_with = None; m.hover = None; m.draw(&self.dev, &self.text, &self.theme); return Action::None; }
            Some(ModalHit::QuickLookOpen) => if let Some(ql) = m.quick_look.take() { return Action::Launch(ql.path); },
            Some(ModalHit::QuickLookOpenWith) => if let Some(ql) = m.quick_look.take() {
                m.open_with = Some(OpenWithMenu { choices: choices_for(&ql.path), target: ql.path, anchor: (0.0, 0.0) });
                m.hover = None;
                m.draw(&self.dev, &self.text, &self.theme);
                return Action::None;
            },
            Some(ModalHit::QuickLookDismiss) | Some(ModalHit::QuickLookClose) => { m.quick_look = None; m.hover = None; m.draw(&self.dev, &self.text, &self.theme); return Action::None; }
            Some(ModalHit::Close) => return Action::Close,
            Some(ModalHit::Back) => {
                if m.nav_stack.pop().is_some() {
                    m.query.text.clear();
                    m.reload_entries(&self.dev);
                    m.draw(&self.dev, &self.text, &self.theme);
                }
            }
            Some(ModalHit::OpenCurrent) => {
                if let Some(target) = m.nav_stack.last().cloned().or_else(|| desktop_roots().into_iter().next()) {
                    return Action::Launch(target);
                }
            }
            Some(ModalHit::SearchBox) => {
                m.query.focus(m.hwnd);
                m.draw(&self.dev, &self.text, &self.theme);
            }
            Some(ModalHit::ClearSearch) => {
                m.query.text.clear();
                m.scroll = 0.0;
                m.draw(&self.dev, &self.text, &self.theme);
            }
            Some(ModalHit::ToggleLayout) => {
                let next = match m.layout {
                    AppsLayout::Modal => AppsLayout::Vertical,
                    AppsLayout::Vertical => AppsLayout::Modal,
                };
                m.layout = next;
                self.cfg.apps_layout = next;
                let _ = save_key("taskbar", "apps_layout", &format!("\"{}\"", next.as_str()));
                m.resize_for_layout(&self.dev, &self.text, &self.theme);
            }
            Some(ModalHit::ToggleClean) => {
                let next = !m.clean_desktop;
                m.clean_desktop = next;
                m.ignore_blur_until = now_ms() + 250;
                self.cfg.clean_desktop = next;
                desktop_hide::sync(next);
                let _ = save_key("taskbar", "clean_desktop", if next { "true" } else { "false" });
                unsafe { let _ = SetForegroundWindow(m.hwnd); }
                m.query.focus(m.hwnd);
                m.draw(&self.dev, &self.text, &self.theme);
            }
            Some(ModalHit::Entry(idx)) => {
                let filtered = filter_entries(&m.entries, &m.query.text);
                if let Some(entry) = filtered.get(idx) {
                    if entry.is_dir {
                        m.nav_stack.push(entry.path.clone());
                        m.query.text.clear();
                        m.reload_entries(&self.dev);
                        m.draw(&self.dev, &self.text, &self.theme);
                    } else {
                        return Action::Launch(entry.path.clone());
                    }
                }
            }
            None => {}
        }
        Action::None
    }
}
