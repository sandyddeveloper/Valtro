//! Glass `Apps & Folders` modal and vertical drawer anchored to the left dock `Apps` button.

mod interact;
pub mod items;
pub mod open_with;
mod open_with_ui;
mod quick_look;
pub mod render;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, LoadCursorW,
    PostMessageW, RegisterClassExW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetForegroundWindow, SetWindowPos, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use items::{DesktopEntry, desktop_roots, filter_entries, scan_folder, scan_roots};
use open_with::OpenWithMenu;
use quick_look::QuickLook;
use render::{ModalHit, ModalView, RADIUS, paint_modal, window_size};
use super::buttons::now_ms;
use super::geometry::{self, Side};
use super::icons::{native_icon_px, shell_icon};
use crate::config::{AppsLayout, Rgba, TaskbarCfg, Theme};
use crate::i18n::tr;
use crate::layout::{RectF, RectI};
use crate::log;
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::ui::field::Field;
use crate::ui::painter::{TextCache, draw_on};

pub const CLASS: PCWSTR = w!("ValtroAppsModal");
const DOCK_GAP: f32 = 8.0;
const HOVER_ALPHA: u8 = 0x1E;

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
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
    if msg == WM_ACTIVATE && (wp.0 & 0xFFFF) as u32 == WA_INACTIVE {
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        return LRESULT(0);
    }
    if let Some(r) = super::route(hwnd, msg, wp, lp) {
        return r;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Translucent floating Desktop Apps & Folders window (`Grid modal` or `Vertical`).
pub struct AppsModal {
    pub hwnd: HWND,
    pub bar: usize,
    anchor: RectI,
    monitor: MonitorInfo,
    side: Side,
    visual: IslandVisual,
    pub(super) scale: f32,
    pub(super) layout: AppsLayout,
    pub(super) clean_desktop: bool,
    pub(super) nav_stack: Vec<PathBuf>,
    pub(super) entries: Vec<DesktopEntry>,
    icons: HashMap<PathBuf, Option<ID2D1Bitmap1>>,
    pub(super) query: Field,
    pub(super) scroll: f32,
    pub(super) max_scroll: f32,
    pub(super) hits: Vec<(RectF, ModalHit)>,
    pub(super) hover: Option<ModalHit>,
    pub(super) open_with: Option<OpenWithMenu>,
    pub(super) quick_look: Option<QuickLook>,
    pub(super) tracking: bool,
    pub(super) ignore_blur_until: u64,
}

impl AppsModal {
    pub fn open(
        dev: &RenderDevice,
        theme: &Theme,
        text: &TextCache,
        cfg: &TaskbarCfg,
        anchor: RectI,
        monitor: MonitorInfo,
        side: Side,
        bar: usize,
    ) -> Result<AppsModal> {
        register_class();
        let s = monitor.scale;
        let size = window_size(cfg.apps_layout);
        let (w, h) = ((size.0 * s).round() as i32, (size.1 * s).round() as i32);
        let rect = geometry::beside(anchor, w, h, monitor.rect, (DOCK_GAP * s).round() as i32, side);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP;
        let hwnd = unsafe {
            CreateWindowExW(ex, CLASS, w!("Valtro Apps & Folders"), WS_POPUP, rect.left, rect.top, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None)?
        };
        let built = (|| {
            let on = BOOL(1);
            unsafe {
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32);
            }
            let mut visual = IslandVisual::new(dev, hwnd)?;
            visual.set_pace(super::pace());
            visual.set_theme(theme)?;
            visual.resize_content(dev, w as f32, h as f32)?;
            visual.set_shape(Vector2 { x: w as f32, y: h as f32 }, Vector2 { x: 0.0, y: 0.0 }, RADIUS * s, None, 0.0, false)?;
            Ok(visual)
        })();
        let visual = match built {
            Ok(v) => v,
            Err(e) => {
                unsafe { let _ = DestroyWindow(hwnd); }
                return Err(e);
            }
        };
        let mut m = AppsModal {
            hwnd,
            bar,
            anchor,
            monitor,
            side,
            visual,
            scale: s,
            layout: cfg.apps_layout,
            clean_desktop: cfg.clean_desktop,
            nav_stack: Vec::new(),
            entries: scan_roots(&desktop_roots()),
            icons: HashMap::new(),
            query: Field::default(),
            scroll: 0.0,
            max_scroll: 0.0,
            hits: Vec::new(),
            hover: None,
            open_with: None,
            quick_look: None,
            tracking: false,
            ignore_blur_until: now_ms() + 180,
        };
        m.preload_icons(dev);
        m.draw(dev, text, theme);
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE);
            let _ = SetForegroundWindow(hwnd);
        }
        m.query.focus(hwnd);
        m.draw(dev, text, theme);
        Ok(m)
    }

    pub(super) fn preload_icons(&mut self, dev: &RenderDevice) {
        let px = native_icon_px(32.0, self.scale);
        for e in &self.entries {
            self.icons.entry(e.path.clone()).or_insert_with(|| shell_icon(dev, &e.path.to_string_lossy(), px).ok());
        }
    }

    fn current_title(&self) -> String {
        self.nav_stack
            .last()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| tr("Desktop").into())
    }

    pub(super) fn reload_entries(&mut self, dev: &RenderDevice) {
        self.entries = match self.nav_stack.last() {
            Some(dir) => scan_folder(dir),
            None => scan_roots(&desktop_roots()),
        };
        self.scroll = 0.0;
        self.hover = None;
        self.open_with = None;
        self.quick_look = None;
        self.preload_icons(dev);
    }

    pub(super) fn sync_cfg(&mut self, cfg: &TaskbarCfg, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        let _ = self.visual.set_theme(theme);
        self.visual.set_pace(cfg.speed.pace());
        let changed_clean = self.clean_desktop != cfg.clean_desktop;
        let changed_layout = self.layout != cfg.apps_layout;
        self.clean_desktop = cfg.clean_desktop;
        self.layout = cfg.apps_layout;
        if changed_layout {
            self.resize_for_layout(dev, text, theme);
        } else if changed_clean {
            self.draw(dev, text, theme);
        }
    }

    pub fn draw(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        let title = self.current_title();
        let filtered = filter_entries(&self.entries, &self.query.text);
        let mut frame = None;
        let res = draw_on(self.visual.content_surface(), &dev.dwrite, text, theme, self.scale, |p| {
            let view = ModalView {
                title: &title,
                in_subfolder: !self.nav_stack.is_empty(),
                layout: self.layout,
                clean_desktop: self.clean_desktop,
                query: &self.query,
                entries: &filtered,
                icons: &self.icons,
                hover: self.hover.as_ref(),
                open_with: self.open_with.as_ref(),
                quick_look: self.quick_look.as_ref(),
                scroll: self.scroll,
            };
            frame = Some(paint_modal(p, theme, &view));
        });
        if let Err(e) = res {
            log::debug(&format!("taskbar apps modal draw failed: {e}"));
        }
        if let Some(f) = frame {
            self.hits = f.hits;
            self.max_scroll = f.max_scroll;
            self.scroll = self.scroll.clamp(0.0, self.max_scroll);
            self.apply_hover(f.hover_rect, theme);
        }
    }

    pub(super) fn apply_hover(&mut self, rect: Option<RectF>, theme: &Theme) {
        let s = self.scale;
        let px = rect.map(|r| RectF { x: r.x * s, y: r.y * s, w: r.w * s, h: r.h * s });
        let c = Rgba(theme.text.0, theme.text.1, theme.text.2, HOVER_ALPHA);
        let _ = self.visual.set_highlight_now(px, 9.0 * s, c);
    }

    pub(super) fn resize_for_layout(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        let s = self.scale;
        let size = window_size(self.layout);
        let (w, h) = ((size.0 * s).round() as i32, (size.1 * s).round() as i32);
        let rect = geometry::beside(self.anchor, w, h, self.monitor.rect, (DOCK_GAP * s).round() as i32, self.side);
        self.ignore_blur_until = now_ms() + 180;
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), rect.left, rect.top, w, h, SWP_NOACTIVATE);
        }
        let _ = self.visual.resize_content(dev, w as f32, h as f32);
        let _ = self.visual.set_shape(Vector2 { x: w as f32, y: h as f32 }, Vector2 { x: 0.0, y: 0.0 }, RADIUS * s, None, 0.0, false);
        self.scroll = 0.0;
        self.draw(dev, text, theme);
    }
}

impl Drop for AppsModal {
    fn drop(&mut self) {
        self.query.let_go();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
