//! Settings window Win32 lifecycle, message loop handling, and surface rendering.

use std::time::{Duration, Instant};

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::CompositionStretch;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetClientRect, KillTimer, SWP_NOACTIVATE, SWP_NOZORDER, SetTimer, SetWindowPos,
    WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER,
};
use windows::core::{Interface, Result};

use super::super::apps;
use super::super::model::pages;
use super::super::widgets::{self, Pointer, WHITE, faint};
use super::{
    Hit, MK_LBUTTON, SLIDE_FRAME_MS, TIMER_APPS, TIMER_CHECK, TIMER_SLIDE, TIMER_SOUND, View,
    WHEEL_STEP, WM_MOUSELEAVE, Win, read_config,
};
use crate::calendar::feeds::{self, Check};
use crate::config::{Rgba, Theme};
use crate::layout::RectF;
use crate::log;
use crate::render::device::RenderDevice;
use crate::ui::painter::{TextCache, draw_on};
use crate::ui::touch;

impl Win {
    pub(super) fn new(hwnd: HWND, dev: RenderDevice, scale: f32) -> Result<Win> {
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        target.SetRoot(&root)?;
        let content = c.CreateSpriteVisual()?;
        root.Children()?.InsertAtTop(&content)?;
        let surface = dev.create_surface(1.0, 1.0)?;
        Ok(Win {
            hwnd,
            dev,
            _target: target,
            content,
            surface,
            text: TextCache::default(),
            view: View {
                pages: pages(),
                page: 0,
                cfg: read_config(),
                scroll: 0.0,
                search: String::new(),
                search_focused: false,
                recording_shortcut: None,
                draft_action: crate::window::custom_hotkeys::ShortcutAction::MusicPlayPause,
                shortcut_err: None,
                shortcut_query: String::new(),
                shortcut_search_focused: false,
                drag: None,
                provider: 0,
                apps_said: None,
                ptr: Pointer::default(),
                size: (0.0, 0.0),
                flip: None,
            },
            hits: Vec::new(),
            finger: None,
            tracking: false,
            scale,
        })
    }

    pub(super) fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_SIZE => self.layout(),
            WM_DPICHANGED => self.on_dpi_changed(wparam, lparam),
            WM_ACTIVATE => {
                // Pick up edits made in the file or the island meanwhile.
                self.view.cfg = read_config();
                if self.view.pages[self.view.page].rows.iter().any(|r| matches!(r.control, super::super::model::Control::Updates)) {
                    crate::update::check_now_if_stale();
                }
                self.redraw();
                return None;
            }
            WM_LBUTTONDOWN => self.on_lbutton_down(lparam),
            WM_KEYDOWN | WM_SYSKEYDOWN if self.view.recording_shortcut.is_some() => self.on_shortcut_key(wparam),
            WM_CHAR if self.view.search_focused || self.view.shortcut_search_focused => self.on_char(wparam),
            WM_MOUSEMOVE if self.finger.is_some() => self.on_touch_move(lparam),
            WM_LBUTTONUP if self.finger.is_some() => self.on_touch_up(),
            // Taken away (Alt+Tab, a dialog): no button-up follows.
            WM_CAPTURECHANGED => {
                self.finger = None;
                if self.view.drag.is_some() {
                    self.on_drag_end();
                }
            }
            WM_MOUSEMOVE if self.view.drag.is_some() => self.on_drag(self.dip(lparam).0),
            WM_LBUTTONUP if self.view.drag.is_some() => self.on_drag_end(),
            WM_MOUSEMOVE => self.on_hover(self.dip(lparam), wparam.0 & MK_LBUTTON != 0),
            WM_LBUTTONUP => {
                if self.view.ptr.down {
                    self.view.ptr.down = false;
                    self.redraw();
                }
            }
            WM_MOUSELEAVE => self.on_leave(),
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
                self.view.scroll -= delta / 120.0 * WHEEL_STEP;
                self.redraw();
            }
            WM_TIMER => return self.on_timer(wparam.0),
            WM_CLOSE => unsafe { crate::sound::stop_preview(); let _ = DestroyWindow(self.hwnd); },
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn on_dpi_changed(&mut self, wparam: WPARAM, lparam: LPARAM) {
        self.scale = (wparam.0 & 0xFFFF) as f32 / 96.0;
        let r = unsafe { &*(lparam.0 as *const RECT) };
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.layout();
    }

    fn on_lbutton_down(&mut self, lparam: LPARAM) {
        let at = self.dip(lparam);
        // A finger lost on the way never lifted: start afresh.
        self.finger = None;
        self.view.ptr = Pointer { at: Some(at), down: true };
        // A finger may be scrolling: its tap counts when it lifts.
        if touch::from_finger() && !matches!(self.hit_at(at), Some(Hit::Slider(..))) {
            self.finger = Some((at, at.1, false));
            unsafe {
                SetCapture(self.hwnd);
            }
            self.redraw();
        } else {
            self.on_down(at);
        }
    }

    fn on_touch_move(&mut self, lparam: LPARAM) {
        let (x, y) = self.dip(lparam);
        if let Some(((sx, sy), last, moved)) = self.finger.as_mut() {
            *moved = *moved || touch::is_drag(x - *sx, y - *sy);
            if *moved {
                // The page follows the finger, and nothing stays pressed.
                self.view.scroll -= y - *last;
                *last = y;
                self.view.ptr = Pointer::default();
                self.redraw();
            }
        }
    }

    fn on_touch_up(&mut self) {
        // Taken first: letting go of the mouse sends WM_CAPTURECHANGED
        // straight away, and that clears it.
        let finger = self.finger.take();
        unsafe {
            let _ = ReleaseCapture();
        }
        self.view.ptr = Pointer::default();
        match finger {
            Some((at, _, false)) => self.on_down(at),
            _ => self.redraw(),
        }
    }

    fn on_timer(&mut self, id: usize) -> Option<LRESULT> {
        match id {
            TIMER_APPS => {
                if !apps::looking() { unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_APPS); } }
                self.redraw();
            }
            TIMER_SLIDE => {
                let done = self.view.flip.is_none_or(|(.., at)| at.elapsed() >= Duration::from_millis(widgets::SWITCH_MS));
                if done { self.view.flip = None; unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_SLIDE); } }
                self.redraw();
            }
            TIMER_CHECK => {
                if feeds::check() != Check::Checking { unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_CHECK); } }
                self.redraw();
            }
            TIMER_SOUND => {
                if !crate::sound::is_previewing() { unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_SOUND); } }
                self.redraw();
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }

    pub(super) fn dip(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xFFFF) as i16 as f32;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        (x / self.scale, y / self.scale)
    }

    /// The mouse moved: redraws only when it is over something else now.
    fn on_hover(&mut self, at: (f32, f32), down: bool) {
        if touch::from_finger() {
            return;
        }
        self.track_leave();
        let was = (under(&self.hits, self.view.ptr.at), self.view.ptr.down);
        self.view.ptr = Pointer { at: Some(at), down };
        if (under(&self.hits, self.view.ptr.at), down) != was {
            self.redraw();
        }
    }

    fn on_leave(&mut self) {
        self.tracking = false;
        let was = under(&self.hits, self.view.ptr.at);
        self.view.ptr = Pointer::default();
        if was.is_some() {
            self.redraw();
        }
    }

    /// Asks Windows for WM_MOUSELEAVE, once each time the mouse comes in.
    fn track_leave(&mut self) {
        if self.tracking {
            return;
        }
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
        self.tracking = unsafe { TrackMouseEvent(&mut t).is_ok() };
    }

    /// Matches the drawing surface to the client area and redraws.
    pub(super) fn layout(&mut self) {
        let mut r = RECT::default();
        unsafe { let _ = GetClientRect(self.hwnd, &mut r); }
        let (pw, ph) = ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
        if (pw, ph) != (self.view.size.0 * self.scale, self.view.size.1 * self.scale) || self.view.size.0 == 0.0 {
            if let Err(e) = self.resize(pw, ph) {
                log::debug(&format!("settings resize failed: {e}"));
                return;
            }
            self.view.size = (pw / self.scale, ph / self.scale);
        }
        self.redraw();
    }

    fn resize(&mut self, pw: f32, ph: f32) -> Result<()> {
        self.surface = self.dev.create_surface(pw, ph)?;
        let brush = self.dev.compositor.CreateSurfaceBrushWithSurface(&self.surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        self.content.SetBrush(&brush)?;
        self.content.SetSize(Vector2 { x: pw, y: ph })
    }

    /// Slides the switch for `table`.`key` over to `on`.
    pub(super) fn start_slide(&mut self, table: &'static str, key: &'static str, on: bool) {
        self.view.flip = Some((table, key, on, Instant::now()));
        unsafe { SetTimer(Some(self.hwnd), TIMER_SLIDE, SLIDE_FRAME_MS, None); }
    }

    pub(super) fn redraw(&mut self) {
        let base = crate::a11y::effective_theme(self.view.cfg.active_theme());
        let accent = base.accent;
        let theme = if crate::a11y::is_high_contrast() {
            base
        } else {
            Theme { text: WHITE, subtext: faint(0xB4), accent: Rgba(accent.0, accent.1, accent.2, 0xFF), ..Theme::default() }
        };
        let mut hits = Vec::new();
        let surface = self.surface.clone();
        let dwrite = self.dev.dwrite.clone();
        self.view.clamp_scroll();
        let blur = crate::render::transparency_enabled();
        let view = &self.view;
        let res = draw_on(&surface, &dwrite, &self.text, &theme, self.scale, |p| view.draw(p, !blur, &mut hits));
        if let Err(e) = res {
            log::debug(&format!("settings draw failed: {e}"));
        }
        self.hits = hits;
    }
}

/// The place of the topmost thing under the pointer, if any.
pub(super) fn under(hits: &[(RectF, Hit)], at: Option<(f32, f32)>) -> Option<RectF> {
    let (x, y) = at?;
    hits.iter().rev().map(|(r, _)| *r).find(|r| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
}
