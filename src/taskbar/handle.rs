//! Floating right-edge centre handle that opens the taskbar vertically on
//! the right side when an application window is open.

use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_HAND, LoadCursorW, MA_NOACTIVATE, RegisterClassExW, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, WM_MOUSEACTIVATE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use super::route;
use crate::config::{Rgba, Theme};
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::ui::painter::{TextCache, draw_on};

pub const CLASS: PCWSTR = w!("ValtroEdgeHandle");

const HANDLE_W: f32 = 30.0;
const HANDLE_H: f32 = 52.0;
const RADIUS: f32 = 12.0;
const EDGE_GAP: f32 = 6.0;

/// Floating glass trigger pill anchored at the vertical centre of a monitor's right edge.
pub struct EdgeHandle {
    pub hwnd: HWND,
    pub monitor_id: String,
    visual: IslandVisual,
    scale: f32,
    hovered: bool,
    open: bool,
    pub rect: RectI,
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if let Some(r) = route(hwnd, msg, wp, lp) {
        return r;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

impl EdgeHandle {
    /// Computes the handle rectangle (physical px) vertically centred on the right edge.
    pub fn place_rect(mon: &MonitorInfo, dock_left: Option<i32>) -> RectI {
        let s = mon.scale;
        let px = |v: f32| (v * s).round() as i32;
        let (w, h, gap) = (px(HANDLE_W), px(HANDLE_H), px(EDGE_GAP));
        let right = dock_left.map_or(mon.rect.right - gap, |l| l - gap);
        let top = mon.rect.top + (mon.rect.height() - h) / 2;
        RectI { left: right - w, top, right, bottom: top + h }
    }

    /// Creates and shows the right-centre handle window for `mon`.
    pub fn new(dev: &RenderDevice, cache: &TextCache, theme: &Theme, mon: &MonitorInfo, dock_left: Option<i32>, open: bool) -> Result<Self> {
        register_class();
        let rect = Self::place_rect(mon, dock_left);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                CLASS,
                w!("Valtro taskbar handle"),
                WS_POPUP,
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?
        };
        let built = (|| {
            let on = BOOL(1);
            unsafe {
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32);
            }
            let mut visual = IslandVisual::new(dev, hwnd)?;
            visual.set_pace(super::pace());
            visual.set_theme(theme)?;
            visual.resize_content(dev, rect.width() as f32, rect.height() as f32)?;
            visual.set_shape(
                Vector2 { x: rect.width() as f32, y: rect.height() as f32 },
                Vector2 { x: 0.0, y: 0.0 },
                RADIUS * mon.scale,
                None,
                0.0,
                false,
            )?;
            let h = EdgeHandle { hwnd, monitor_id: mon.id.clone(), visual, scale: mon.scale, hovered: false, open, rect };
            h.draw(dev, cache, theme)?;
            unsafe {
                SetWindowPos(hwnd, Some(HWND_TOPMOST), rect.left, rect.top, rect.width(), rect.height(), SWP_SHOWWINDOW | SWP_NOACTIVATE)?;
            }
            Ok(h)
        })();
        if built.is_err() {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        built
    }

    /// Updates position, theme, and state without recreating the window.
    pub fn sync(&mut self, dev: &RenderDevice, cache: &TextCache, theme: &Theme, mon: &MonitorInfo, dock_left: Option<i32>, open: bool) -> Result<()> {
        let next = Self::place_rect(mon, dock_left);
        self.visual.set_theme(theme)?;
        if next != self.rect || (self.scale - mon.scale).abs() > 1e-3 {
            self.rect = next;
            self.scale = mon.scale;
            self.visual.resize_content(dev, next.width() as f32, next.height() as f32)?;
            self.visual.set_shape(
                Vector2 { x: next.width() as f32, y: next.height() as f32 },
                Vector2 { x: 0.0, y: 0.0 },
                RADIUS * mon.scale,
                None,
                0.0,
                false,
            )?;
            unsafe {
                SetWindowPos(self.hwnd, Some(HWND_TOPMOST), next.left, next.top, next.width(), next.height(), SWP_SHOWWINDOW | SWP_NOACTIVATE)?;
            }
        }
        self.open = open;
        self.draw(dev, cache, theme)
    }

    /// Updates hover highlight and repaints.
    pub fn set_hovered(&mut self, dev: &RenderDevice, cache: &TextCache, theme: &Theme, hovered: bool) -> Result<()> {
        if self.hovered == hovered {
            return Ok(());
        }
        self.hovered = hovered;
        self.draw(dev, cache, theme)
    }

    /// Re-asserts topmost z-order above regular app windows.
    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// Paints the glass pill with a taskbar dock glyph and direction chevron.
    pub fn draw(&self, dev: &RenderDevice, cache: &TextCache, theme: &Theme) -> Result<()> {
        draw_on(self.visual.content_surface(), &dev.dwrite, cache, theme, self.scale, |p| {
            let inset = RectF { x: 2.0, y: 2.0, w: HANDLE_W - 4.0, h: HANDLE_H - 4.0 };
            if self.hovered || self.open {
                let alpha = if self.hovered { 36 } else { 22 };
                let bg = if self.open { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, alpha + 18) } else { Rgba(255, 255, 255, alpha) };
                p.round_rect(inset, RADIUS - 2.0, bg);
            }
            let icon_color = if self.open { theme.accent } else { theme.text };
            // Mini 4-tile taskbar icon in the upper half.
            let (gx, gy, sz, gap) = (9.5, 11.0, 4.5, 2.0);
            for row in 0..2 {
                for col in 0..2 {
                    let cell = RectF { x: gx + col as f32 * (sz + gap), y: gy + row as f32 * (sz + gap), w: sz, h: sz };
                    p.round_rect(cell, 1.2, icon_color);
                }
            }
            // Directional chevron below (`<` to open right dock, `>` to close it).
            let glyph = if self.open { '\u{E76C}' } else { '\u{E76B}' };
            let chevron_color = Rgba(theme.text.0, theme.text.1, theme.text.2, 210);
            p.icon(glyph, RectF { x: 0.0, y: 29.0, w: HANDLE_W, h: 14.0 }, 10.0, chevron_color);
        })
    }
}

impl Drop for EdgeHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
