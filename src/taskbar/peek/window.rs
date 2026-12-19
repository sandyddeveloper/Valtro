//! Peek preview Win32 window, DWM thumbnails, and card surface rendering.

use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
    DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DWMWA_USE_HOSTBACKDROPBRUSH,
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmSetWindowAttribute,
    DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, LoadCursorW,
    MA_NOACTIVATE, RegisterClassExW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetWindowPos, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEACTIVATE,
    WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use super::super::geometry;
use super::{
    APP_GLYPH, CARD_RADIUS, CLOSE_GLYPH, Card, DOCK_GAP, HOVER_ALPHA, PeekHit, PeekOf, RADIUS,
    TITLE, cards, fitted, hit,
};
use crate::config::{Rgba, Theme};
use crate::i18n::tr;
use crate::layout::{RectF, RectI};
use crate::log;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::ui::painter::{Align, TextCache, TextStyle, draw_on};

pub const CLASS: PCWSTR = w!("PixelPerchPeek");

/// A window's live picture; unregistered when dropped.
struct Thumb(isize);

impl Thumb {
    /// Registers `source`'s picture on `dest`. `None` when Windows has none.
    fn new(dest: HWND, source: HWND) -> Option<Thumb> {
        unsafe { DwmRegisterThumbnail(dest, source) }.ok().map(Thumb)
    }

    fn source_size(&self) -> Option<(f32, f32)> {
        let s = unsafe { DwmQueryThumbnailSourceSize(self.0) }.ok()?;
        (s.cx > 0 && s.cy > 0).then_some((s.cx as f32, s.cy as f32))
    }

    /// Shows it at `r` (physical px in the popup).
    fn place(&self, r: RECT) -> Result<()> {
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: r,
            opacity: 255,
            fVisible: BOOL(1),
            fSourceClientAreaOnly: BOOL(0),
            ..Default::default()
        };
        unsafe { DwmUpdateThumbnailProperties(self.0, &p) }
    }
}

impl Drop for Thumb {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.0);
        }
    }
}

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
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if super::super::BUSY.get() && matches!(msg, WM_LBUTTONUP | WM_MBUTTONUP | WM_LBUTTONDOWN | WM_MBUTTONDOWN) {
        super::super::run(super::super::Deferred::PeekClick(hwnd.0 as isize, msg, lp.0));
        return LRESULT(0);
    }
    if let Some(r) = super::super::route(hwnd, msg, wp, lp) {
        return r;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// The previews on screen.
pub struct Peek {
    pub hwnd: HWND,
    /// Whose windows these are (a group key), and from which bar.
    pub key: String,
    pub bar: usize,
    /// The button it hangs from (screen px).
    pub anchor: RectI,
    /// Where it is (screen px).
    pub rect: RectI,
    pub windows: Vec<isize>,
    pub hover: Option<PeekHit>,
    pub pressed: Option<(PeekHit, bool)>,
    pub failed_close: Option<usize>,
    pub tracking: bool,
    /// Looks in a row that found the pointer elsewhere.
    pub away: u32,
    cards: Vec<Card>,
    visual: IslandVisual,
    scale: f32,
    /// Dropped before the window they are on.
    thumbs: Vec<Option<Thumb>>,
}

impl Peek {
    pub fn open(dev: &RenderDevice, theme: &Theme, of: PeekOf) -> Result<Peek> {
        register_class();
        let s = of.monitor.scale;
        let (cards, size) = cards(of.windows.len(), of.side.is_vertical());
        let (w, h) = ((size.0 * s).round() as i32, (size.1 * s).round() as i32);
        let rect = geometry::beside(of.anchor, w, h, of.monitor.rect, (DOCK_GAP * s).round() as i32, of.side);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        let hwnd = unsafe {
            CreateWindowExW(ex, CLASS, w!("PixelPerch previews"), WS_POPUP, rect.left, rect.top, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None)?
        };
        let built = (|| {
            let on = BOOL(1);
            unsafe {
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32);
            }
            let mut visual = IslandVisual::beneath(dev, hwnd)?;
            visual.set_pace(super::super::pace());
            visual.set_theme(theme)?;
            visual.resize_content(dev, w as f32, h as f32)?;
            visual.set_shape(Vector2 { x: w as f32, y: h as f32 }, Vector2 { x: 0.0, y: 0.0 }, RADIUS * s, None, 0.0, false)?;
            Ok(visual)
        })();
        let visual = match built {
            Ok(v) => v,
            Err(e) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(e);
            }
        };
        let mut peek = Peek {
            hwnd,
            key: of.key.to_string(),
            bar: of.bar,
            anchor: of.anchor,
            rect,
            windows: of.windows,
            hover: None,
            pressed: None,
            failed_close: None,
            tracking: false,
            away: 0,
            cards,
            visual,
            scale: s,
            thumbs: Vec::new(),
        };
        peek.add_pictures();
        Ok(peek)
    }

    fn add_pictures(&mut self) {
        let px = |v: f32| (v * self.scale).round() as i32;
        let one = |(h, c): (&isize, &Card)| {
            let t = Thumb::new(self.hwnd, HWND(*h as *mut _))?;
            let src = t.source_size()?;
            let r = fitted((src.0 / self.scale, src.1 / self.scale), c.picture);
            let r = RECT { left: px(r.x), top: px(r.y), right: px(r.x + r.w), bottom: px(r.y + r.h) };
            t.place(r).map_err(|e| log::debug(&format!("taskbar preview failed: {e}"))).ok()?;
            Some(t)
        };
        self.thumbs = self.windows.iter().zip(&self.cards).map(one).collect();
    }

    /// Draws the titles (one per window) and close buttons.
    pub fn draw(&self, dev: &RenderDevice, text: &TextCache, theme: &Theme, titles: &[(String, bool)]) {
        let res = draw_on(self.visual.content_surface(), &dev.dwrite, text, theme, self.scale, |p| {
            for (i, ((c, (title, front)), thumb)) in self.cards.iter().zip(titles).zip(&self.thumbs).enumerate() {
                let st = TextStyle { size: TITLE, weight: if *front { 600 } else { 400 }, color: theme.text, align: Align::Left, ellipsis: true, ..TextStyle::default() };
                p.text(if self.failed_close == Some(i) { tr("Windows refused the change") } else if title.is_empty() { tr("Untitled window") } else { title }, c.title, &st);
                p.icon(CLOSE_GLYPH, c.close, 10.0, if self.hover == Some(PeekHit::Close(i)) { Rgba(255, 255, 255, 255) } else { theme.text });
                if thumb.is_none() {
                    p.icon(APP_GLYPH, c.picture, 32.0, theme.subtext);
                }
            }
        });
        if let Err(e) = res {
            log::debug(&format!("taskbar preview draw failed: {e}"));
        }
    }

    pub fn show(&self) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// What is under a client point (physical px).
    pub fn hit(&self, x: i32, y: i32) -> Option<PeekHit> {
        hit(&self.cards, x as f32 / self.scale, y as f32 / self.scale)
    }

    /// Lights up the card, or its close button, under the pointer.
    pub fn show_hover(&mut self, theme: &Theme) {
        let r = match self.hover {
            Some(PeekHit::Open(i)) => self.cards.get(i).map(|c| c.rect),
            Some(PeekHit::Close(i)) => self.cards.get(i).map(|c| c.close),
            None => None,
        };
        let s = self.scale;
        let px = r.map(|r| RectF { x: r.x * s, y: r.y * s, w: r.w * s, h: r.h * s });
        let c = if matches!(self.hover, Some(PeekHit::Close(_))) { Rgba(208, 42, 52, 240) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, HOVER_ALPHA) };
        if let Err(e) = self.visual.set_highlight_now(px, CARD_RADIUS * s, c) {
            log::debug(&format!("taskbar preview hover failed: {e}"));
        }
    }
}

impl Drop for Peek {
    fn drop(&mut self) {
        self.thumbs.clear();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
