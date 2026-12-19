//! A glass popup beside the dock: the windows of an app with several, the
//! dock's menus, and later the hidden tray icons. It springs out of the
//! button that opened it, takes focus, and closes (fading) as soon as it
//! loses focus, or on Esc. The host owns it and draws its content.

mod layout;
#[cfg(test)]
mod tests;

use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, LoadCursorW,
    PostMessageW, RegisterClassExW, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow,
    SetWindowPos, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_KEYDOWN, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

pub use layout::{
    MenuRowKind, RowHit, fit_jump_sections, hit_rect, list_height,
    menu_hit, menu_hit_kinds, menu_layout, menu_max_height, overflow_cells,
    overflow_size, pop_origin, row_hit, row_rects, should_reopen,
};
#[cfg(test)]
pub use layout::{menu_rows, menu_size};

use super::geometry::{self, Side};
use super::tray::parse::TrayId;
use crate::config::{Rgba, Theme};
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::ui::painter::{Painter, TextCache, draw_on};

pub const CLASS: PCWSTR = w!("PixelPerchFlyout");

/// Corner radius and the gap from the dock (DIP).
const RADIUS: f32 = 12.0;
pub(super) const GAP: f32 = 8.0;
/// A second click on the button that opened it, this soon after it
/// closed, means "close", not "open again" (ms).
pub(super) const REOPEN_MS: u64 = 300;
/// The windows list (DIP): padding, row height and the close button.
pub const PAD: f32 = 6.0;
pub const ROW_H: f32 = 36.0;
pub const CLOSE_W: f32 = 32.0;
pub const LIST_W: f32 = 280.0;
/// How long a closed flyout takes to fade before it is dropped (ms); a
/// little longer than the fade itself.
pub const FADE_MS: u32 = 160;
/// A glass menu (DIP): its width and row heights.
pub const MENU_W: f32 = 220.0;
pub const MENU_TASK_W: f32 = 260.0;
pub const MENU_ROW_H: f32 = 32.0;
pub const MENU_HEADER_H: f32 = 26.0;
pub const MENU_SEP_H: f32 = 9.0;
/// The hover highlight, as on the dock.
const HOVER_RADIUS: f32 = 8.0;
const HOVER_ALPHA: u8 = 0x24;

/// What a flyout shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlyoutKind {
    /// The windows of the app with this group key.
    Windows(String),
    Menu(MenuOf),
    TrayOverflow,
}

/// Which menu a flyout is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuOf {
    /// Right click on the app with this group key.
    Task(String),
    /// The apps that didn't fit.
    More,
    /// Right click on the dock itself.
    Dock,
    /// Right click on a tray icon whose app can't be reached.
    Tray(TrayId),
    /// The keyboard languages.
    Lang,
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            // Double clicks on tray icons in the "^" flyout.
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let close = match msg {
        WM_ACTIVATE => (wp.0 & 0xFFFF) as u32 == WA_INACTIVE,
        WM_KEYDOWN => wp.0 as u16 == VK_ESCAPE.0,
        _ => false,
    };
    if close {
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        return LRESULT(0);
    }
    if let Some(r) = super::route(hwnd, msg, wp, lp) {
        return r;
    }
    // The host owns the window: never let Windows destroy it on its own.
    if msg == WM_CLOSE {
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

pub struct Flyout {
    pub hwnd: HWND,
    pub kind: FlyoutKind,
    visual: IslandVisual,
    scale: f32,
    /// Its size (DIP).
    pub size: (f32, f32),
    /// Where it grows from and shrinks back to (px, from its corner).
    origin: Vector2,
}

impl Flyout {
    /// A hidden flyout beside `anchor` (screen px). `show` puts it up.
    pub fn open(dev: &RenderDevice, theme: &Theme, kind: FlyoutKind, anchor: RectI, mon: &MonitorInfo, side: Side, size_dip: (f32, f32)) -> Result<Flyout> {
        register_class();
        let s = mon.scale;
        let (w, h) = ((size_dip.0 * s).round() as i32, (size_dip.1 * s).round() as i32);
        let gap = (GAP * s).round() as i32;
        let r = if matches!(kind, FlyoutKind::Menu(MenuOf::Task(_))) {
            geometry::beside(anchor, w, h, mon.rect, gap, side)
        } else {
            geometry::flyout_rect(anchor, w, h, mon.rect, gap, side)
        };
        let (ox, oy) = pop_origin(r, anchor);
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP,
                CLASS,
                w!("PixelPerch flyout"),
                WS_POPUP,
                r.left,
                r.top,
                w,
                h,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?
        };
        // From here, a failure destroys the window.
        let built = (|| {
            let on = BOOL(1);
            unsafe {
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32);
            }
            let mut visual = IslandVisual::new(dev, hwnd)?;
            visual.set_pace(super::pace());
            visual.set_theme(theme)?;
            visual.resize_content(dev, w as f32, h as f32)?;
            let size = Vector2 { x: w as f32, y: h as f32 };
            visual.set_shape(size, Vector2 { x: 0.0, y: 0.0 }, RADIUS * s, None, 0.0, false)?;
            Ok(visual)
        })();
        match built {
            Ok(visual) => Ok(Flyout { hwnd, kind, visual, scale: s, size: size_dip, origin: Vector2 { x: ox, y: oy } }),
            Err(e) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                Err(e)
            }
        }
    }

    /// Paints the content (DIP coordinates from the flyout's corner).
    pub fn draw(&self, dev: &RenderDevice, text: &TextCache, theme: &Theme, f: impl FnOnce(&mut Painter)) -> Result<()> {
        draw_on(self.visual.content_surface(), &dev.dwrite, text, theme, self.scale, f)
    }

    /// Shows it, springing out of its button, and takes focus so a click
    /// elsewhere closes it.
    pub fn show(&self) {
        if let Err(e) = self.visual.pop(self.origin, true) {
            crate::log::debug(&format!("taskbar flyout animation failed: {e}"));
        }
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    /// Shrinks it back toward its button and fades it out; the owner drops
    /// it once that is over (`FADE_MS`).
    pub fn fade_out(&self) {
        if let Err(e) = self.visual.pop(self.origin, false) {
            crate::log::debug(&format!("taskbar flyout animation failed: {e}"));
        }
    }

    /// Lights up `r` (DIP), or fades the light out.
    pub fn show_hover(&mut self, r: Option<RectF>, theme: &Theme) {
        let s = self.scale;
        let px = r.map(|r| RectF { x: r.x * s, y: r.y * s, w: r.w * s, h: r.h * s });
        let c = Rgba(theme.text.0, theme.text.1, theme.text.2, HOVER_ALPHA);
        // Like Windows' menus, the row lights up under the pointer at once.
        if let Err(e) = self.visual.set_highlight_now(px, HOVER_RADIUS * s, c) {
            crate::log::debug(&format!("taskbar flyout hover failed: {e}"));
        }
    }

    /// Its monitor's scale.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// A client point (physical px) in DIP.
    pub fn to_dip(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }
}

impl Drop for Flyout {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
