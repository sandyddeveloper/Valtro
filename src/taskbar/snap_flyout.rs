//! Floating Glass Workspaces & Window Snap Presets flyout anchored to the dock.

use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, LoadCursorW,
    PostMessageW, RegisterClassExW, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos,
    WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use super::bar::BarHit;
use super::buttons::now_ms;
use super::desktops::{self, WorkspaceState};
use super::geometry::{self, Side};
use super::snap::{self, SnapPreset};
use super::windows_events::track_leave;
use super::{Host, WM_MOUSELEAVE, point};
use crate::config::{Rgba, Theme};
use crate::i18n::tr;
use crate::layout::{RectF, RectI};
use crate::log;
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::ui::painter::{Align, Painter, TextCache, TextStyle, draw_on};

pub const CLASS: PCWSTR = w!("ValtroSnapModal");
const REOPEN_MS: u64 = 300;
const MODAL_W: f32 = 340.0;
const MODAL_H: f32 = 278.0;
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const RADIUS: f32 = 14.0;
const HOVER_ALPHA: u8 = 0x20;
const GLYPH_PLUS: char = '\u{E710}';
const GLYPH_TASKVIEW: char = '\u{E7C4}';

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SnapHit {
    Desktop(usize),
    NewDesktop,
    TaskView,
    Snap(SnapPreset),
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: inst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_ACTIVATE && (wp.0 & 0xFFFF) as u32 == WA_INACTIVE {
        unsafe { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
        return LRESULT(0);
    }
    if msg == WM_KEYDOWN && wp.0 as u16 == VK_ESCAPE.0 {
        unsafe { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
        return LRESULT(0);
    }
    if let Some(r) = super::route(hwnd, msg, wp, lp) {
        return r;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Glass popover presenting Virtual Desktop switching and miniature visual Snap Presets.
pub struct SnapModal {
    pub hwnd: HWND,
    pub bar: usize,
    scale: f32,
    visual: IslandVisual,
    ws: WorkspaceState,
    target_hwnd: Option<isize>,
    target_title: String,
    hits: Vec<(RectF, SnapHit)>,
    hover: Option<SnapHit>,
    tracking: bool,
}

impl SnapModal {
    pub fn open(dev: &RenderDevice, theme: &Theme, text: &TextCache, anchor: RectI, mon: &MonitorInfo, side: Side, bar: usize) -> Result<Self> {
        register_class();
        let (target_hwnd, target_title) = match snap::target_window() {
            Some((h, t)) => (Some(h), t),
            None => (None, tr("No active window").into()),
        };
        let ws = desktops::read();
        let (pw, ph) = ((MODAL_W * mon.scale).round() as i32, (MODAL_H * mon.scale).round() as i32);
        let rect = geometry::beside(anchor, pw, ph, mon.rect, (GAP * mon.scale).round() as i32, side);
        let (x, y) = (rect.left, rect.top);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP;
        let hwnd = unsafe {
            CreateWindowExW(ex, CLASS, w!("Workspaces & Snap"), WS_POPUP, x, y, pw, ph, None, None, Some(GetModuleHandleW(None)?.into()), None)?
        };
        let yes = BOOL(1);
        unsafe { let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&yes as *const BOOL).cast(), size_of::<BOOL>() as u32); }
        let mut visual = IslandVisual::new(dev, hwnd)?;
        visual.set_pace(super::pace());
        visual.resize_content(dev, pw as f32, ph as f32)?;
        visual.set_shape(Vector2 { x: pw as f32, y: ph as f32 }, Vector2::default(), RADIUS * mon.scale, None, 0.0, false)?;
        visual.set_theme(theme)?;
        let mut modal = Self {
            hwnd,
            bar,
            scale: mon.scale,
            visual,
            ws,
            target_hwnd,
            target_title,
            hits: Vec::new(),
            hover: None,
            tracking: false,
        };
        modal.draw(dev, text, theme);
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, pw, ph, SWP_SHOWWINDOW);
            let _ = SetForegroundWindow(hwnd);
        }
        Ok(modal)
    }

    pub fn draw(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        let mut hits = Vec::new();
        let _ = draw_on(self.visual.content_surface(), &dev.dwrite, text, theme, self.scale, |p| {
            Self::paint(p, theme, &self.ws, &self.target_title, &mut hits);
        });
        self.hits = hits;
    }

    fn paint(p: &mut Painter, theme: &Theme, ws: &WorkspaceState, title: &str, hits: &mut Vec<(RectF, SnapHit)>) {
        let inner_w = MODAL_W - 2.0 * PAD;
        let head = RectF { x: PAD, y: PAD, w: inner_w - 56.0, h: 20.0 };
        p.text(tr("Workspaces"), head, &TextStyle { size: 12.5, weight: 700, color: theme.text, ..TextStyle::default() });
        let plus_r = RectF { x: MODAL_W - PAD - 50.0, y: PAD - 2.0, w: 22.0, h: 22.0 };
        let tv_r = RectF { x: MODAL_W - PAD - 24.0, y: PAD - 2.0, w: 22.0, h: 22.0 };
        for (r, glyph, act) in [(plus_r, GLYPH_PLUS, SnapHit::NewDesktop), (tv_r, GLYPH_TASKVIEW, SnapHit::TaskView)] {
            p.round_rect(r, 7.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16));
            p.icon(glyph, r, 11.0, theme.text);
            hits.push((r, act));
        }

        let mut x = PAD;
        let pills_y = PAD + 26.0;
        let shown = ws.count.min(6);
        let max_pill_w = ((inner_w - (shown.saturating_sub(1) as f32) * 6.0) / shown.max(1) as f32).max(32.0);
        for i in 0..shown {
            let name = ws.names.get(i).map(String::as_str).unwrap_or("");
            let st = TextStyle { size: 11.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
            let pw = (p.text_width(name, &st).ceil() + 18.0).clamp(32.0, max_pill_w);
            let r = RectF { x, y: pills_y, w: pw, h: 26.0 };
            let cur = i == ws.current;
            let bg = if cur { theme.accent } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x18) };
            let fg = if cur { Rgba(0x10, 0x10, 0x12, 0xFF) } else { theme.text };
            p.round_rect(r, 8.0, bg);
            p.text(name, r, &TextStyle { color: fg, ..st });
            hits.push((r, SnapHit::Desktop(i)));
            x += pw + 6.0;
        }

        let sep_y = pills_y + 36.0;
        p.round_rect(RectF { x: PAD, y: sep_y, w: inner_w, h: 1.0 }, 0.5, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x1C));
        let snap_y = sep_y + 9.0;
        p.text(tr("Snap window"), RectF { x: PAD, y: snap_y, w: 96.0, h: 18.0 }, &TextStyle { size: 12.0, weight: 700, color: theme.text, ..TextStyle::default() });
        p.text(title, RectF { x: PAD + 98.0, y: snap_y, w: inner_w - 98.0, h: 18.0 }, &TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() });

        let grid_y = snap_y + 24.0;
        let cell_w = (inner_w - 3.0 * GAP) / 4.0;
        let cell_h = (MODAL_H - grid_y - PAD - 2.0 * GAP) / 3.0;
        for (idx, preset) in SnapPreset::ALL.iter().enumerate() {
            let col = idx % 4;
            let row = idx / 4;
            let r = RectF { x: PAD + col as f32 * (cell_w + GAP), y: grid_y + row as f32 * (cell_h + GAP), w: cell_w, h: cell_h };
            p.round_rect(r, 9.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12));
            let frame = RectF { x: r.x + 12.0, y: r.y + 7.0, w: r.w - 24.0, h: (r.h - 24.0).max(12.0) };
            p.round_rect(frame, 3.5, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x18));
            let (px, py, pw, ph) = preset.preview_rect();
            let zone = RectF { x: frame.x + px * frame.w, y: frame.y + py * frame.h, w: (pw * frame.w).max(4.0), h: (ph * frame.h).max(4.0) }.inset(1.5);
            p.round_rect(zone, 2.5, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0xD8));
            p.text(preset.label(), RectF { x: r.x + 2.0, y: r.y + r.h - 15.0, w: r.w - 4.0, h: 13.0 }, &TextStyle { size: 9.5, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
            hits.push((r, SnapHit::Snap(*preset)));
        }
    }

    fn hit_at(&self, px_x: i32, px_y: i32) -> Option<(RectF, SnapHit)> {
        let (x, y) = (px_x as f32 / self.scale, px_y as f32 / self.scale);
        self.hits.iter().find(|(r, _)| r.contains(x, y)).cloned()
    }
}

impl Drop for SnapModal {
    fn drop(&mut self) {
        unsafe { let _ = DestroyWindow(self.hwnd); }
    }
}

impl Host {
    pub(in crate::taskbar) fn toggle_snap_modal(&mut self, i: usize) {
        self.close_flyout();
        self.close_apps_modal();
        if self.snap_modal.is_some() {
            self.close_snap_modal();
            return;
        }
        if let Some((bar, at)) = self.last_snap_close
            && bar == i
            && now_ms().saturating_sub(at) < REOPEN_MS
        {
            return;
        }
        let Some(anchor) = self.bars[i].part_on_screen(BarHit::Workspaces) else { return };
        let (mon, side) = (self.bars[i].monitor.clone(), self.bars[i].side);
        match SnapModal::open(&self.dev, &self.theme, &self.text, anchor, &mon, side, i) {
            Ok(m) => self.snap_modal = Some(m),
            Err(e) => log::debug(&format!("taskbar snap modal failed: {e}")),
        }
    }

    pub(in crate::taskbar) fn close_snap_modal(&mut self) {
        if let Some(m) = self.snap_modal.take() {
            self.last_snap_close = Some((m.bar, now_ms()));
        }
    }

    pub(in crate::taskbar) fn on_snap_modal(&mut self, msg: u32, lp: LPARAM) -> Option<LRESULT> {
        let Some(m) = self.snap_modal.as_mut() else { return None };
        match msg {
            WM_CLOSE => self.close_snap_modal(),
            WM_MOUSEMOVE => {
                if !m.tracking {
                    m.tracking = true;
                    track_leave(m.hwnd, TME_LEAVE);
                }
                let (px, py) = point(lp);
                let now = m.hit_at(px, py);
                let kind = now.as_ref().map(|(_, h)| *h);
                if kind != m.hover {
                    m.hover = kind;
                    let rect = now.map(|(r, _)| RectF { x: r.x * m.scale, y: r.y * m.scale, w: r.w * m.scale, h: r.h * m.scale });
                    let c = Rgba(self.theme.text.0, self.theme.text.1, self.theme.text.2, HOVER_ALPHA);
                    let _ = m.visual.set_highlight(rect, 9.0 * m.scale, c);
                }
            }
            WM_MOUSELEAVE => {
                m.tracking = false;
                if m.hover.take().is_some() {
                    let _ = m.visual.set_highlight(None, 0.0, Rgba(0, 0, 0, 0));
                }
            }
            WM_LBUTTONUP => {
                let (px, py) = point(lp);
                let act = m.hit_at(px, py).map(|(_, h)| h);
                let target = m.target_hwnd;
                let cur = m.ws.current;
                self.close_snap_modal();
                match act {
                    Some(SnapHit::Desktop(idx)) => desktops::switch_to(cur, idx),
                    Some(SnapHit::NewDesktop) => desktops::create_desktop(),
                    Some(SnapHit::TaskView) => desktops::open_task_view(),
                    Some(SnapHit::Snap(preset)) => {
                        if let Some(h) = target {
                            snap::snap_window(h, preset);
                        }
                    }
                    None => {}
                }
                self.redraw_all();
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
