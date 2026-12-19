//! The preview's window: glass in the middle of the screen, never taking the keyboard.

use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect,
    GetWindowLongPtrW, HWND_TOPMOST, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, PostMessageW,
    RegisterClassExW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos,
    WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use super::Signal;
use super::content::{Body, Loaded};
use super::draw::{
    HEAD, ICON, LEAST, LINE_H, PAD, RADIUS, ROW_H, TEXT, back_button, body_size, buttons, dense,
    draw_folder, draw_head, fitted, lines, row_at,
};
use super::handler::Shown;
use crate::config::{Rgba, Theme};
use crate::events::WM_APP_PREVIEW;
use crate::layout::RectF;
use crate::log;
use crate::monitors::{self, MonitorInfo};
use crate::render::device::RenderDevice;
use crate::render::image::upload_pbgra;
use crate::render::island::IslandVisual;
use crate::ui::painter::{TextCache, TextStyle, draw_on};

const CLASS: PCWSTR = w!("PixelPerchPreview");
const WHEEL_LINES: i32 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Back,
    Item(usize),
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
            style: CS_DBLCLKS,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

thread_local! {
    static TWICE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let say = |s: Signal, l: isize| {
            let island = HWND(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut _);
            let _ = PostMessageW(Some(island), WM_APP_PREVIEW, WPARAM(s as usize), LPARAM(l));
        };
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONUP => {
                let mut r = Default::default();
                let _ = GetClientRect(hwnd, &mut r);
                let scale = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
                let (x, y) = ((lp.0 & 0xFFFF) as i16 as f32 / scale, ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / scale);
                let [open, close] = buttons(r.right as f32 / scale);
                if TWICE.take() {
                } else if close.contains(x, y) {
                    say(Signal::Close, 0);
                } else if open.contains(x, y) {
                    say(Signal::Open, 0);
                } else {
                    say(Signal::Click, lp.0);
                }
                LRESULT(0)
            }
            WM_LBUTTONDBLCLK => {
                TWICE.set(true);
                say(Signal::Twice, lp.0);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                say(Signal::Wheel, ((wp.0 >> 16) & 0xFFFF) as i16 as isize);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

pub struct PreviewWindow {
    hwnd: HWND,
    visual: IslandVisual,
    file: Loaded,
    picture: Option<ID2D1Bitmap1>,
    lines: Vec<String>,
    back: bool,
    top: usize,
    size: (f32, f32),
    scale: f32,
    shown: Option<Shown>,
}

impl PreviewWindow {
    pub fn open(file: Loaded, explorer: HWND, island: HWND, dev: &RenderDevice, text: &TextCache, theme: &Theme) -> Result<PreviewWindow> {
        register_class();
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        let hwnd =
            unsafe { CreateWindowExW(ex, CLASS, w!("PixelPerch preview"), WS_POPUP, 0, 0, 16, 16, None, None, Some(GetModuleHandleW(None)?.into()), None)? };
        let on = BOOL(1);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, island.0 as isize);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32);
        }
        let visual = IslandVisual::new(dev, hwnd).inspect_err(|_| unsafe {
            let _ = DestroyWindow(hwnd);
        })?;
        let mut w = PreviewWindow { hwnd, visual, file, picture: None, lines: Vec::new(), back: false, top: 0, size: LEAST, scale: 1.0, shown: None };
        w.visual.set_theme(&dense(theme))?;
        w.refresh(explorer, dev, text, theme)?;
        let middle = Vector2 { x: w.size.0 * w.scale / 2.0, y: w.size.1 * w.scale / 2.0 };
        w.visual.pop(middle, true)?;
        Ok(w)
    }

    pub fn file(&self) -> &Loaded {
        &self.file
    }

    pub fn show(&mut self, file: Loaded, back: bool, explorer: HWND, dev: &RenderDevice, text: &TextCache, theme: &Theme) -> Result<()> {
        self.file = file;
        self.back = back;
        self.refresh(explorer, dev, text, theme)
    }

    pub fn hit(&self, lp: isize) -> Option<Hit> {
        let (x, y) = ((lp & 0xFFFF) as i16 as f32 / self.scale, ((lp >> 16) & 0xFFFF) as i16 as f32 / self.scale);
        if self.back && back_button().contains(x, y) {
            return Some(Hit::Back);
        }
        let Body::Folder(items) = &self.file.body else { return None };
        let i = self.top + row_at(self.body_rect().inset(PAD), self.page(), x, y)?;
        (i < items.len()).then_some(Hit::Item(i))
    }

    pub fn item_path(&self, i: usize) -> Option<String> {
        let Body::Folder(items) = &self.file.body else { return None };
        let item = items.get(i)?;
        Some(std::path::Path::new(&self.file.path).join(&item.name).to_string_lossy().into_owned())
    }

    fn refresh(&mut self, explorer: HWND, dev: &RenderDevice, text: &TextCache, theme: &Theme) -> Result<()> {
        let mon: MonitorInfo = monitors::info_for(unsafe { MonitorFromWindow(explorer, MONITOR_DEFAULTTONEAREST) }).ok_or_else(windows::core::Error::empty)?;
        self.shown = None;
        let s = mon.scale;
        self.scale = s;
        let (bw, bh) = body_size(&self.file.body, (mon.rect.width() as f32 / s, mon.rect.height() as f32 / s), s);
        self.size = (bw.max(LEAST.0) + 2.0 * PAD, bh.max(LEAST.1) + HEAD + PAD);
        self.picture = match &self.file.body {
            Body::Picture(p) | Body::Icon(Some(p)) | Body::Handler(_, Some(p)) => Some(upload_pbgra(dev, p.size.0, p.size.1, &p.data)?),
            Body::Text(_) | Body::Icon(None) | Body::Handler(_, None) | Body::Folder(_) => None,
        };
        self.top = 0;
        self.lines = Vec::new();
        let (w, h) = ((self.size.0 * s).round(), (self.size.1 * s).round());
        self.visual.resize_content(dev, w, h)?;
        self.visual.set_shape(Vector2 { x: w, y: h }, Vector2 { x: 0.0, y: 0.0 }, RADIUS * s, None, 0.0, false)?;
        self.draw(dev, text, theme)?;
        let (x, y) = (mon.rect.left + (mon.rect.width() - w as i32) / 2, mon.rect.top + (mon.rect.height() - h as i32) / 2);
        unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w as i32, h as i32, SWP_NOACTIVATE | SWP_SHOWWINDOW)? };
        if let Body::Handler(clsid, _) = &self.file.body {
            let b = self.body_rect();
            let at = |v: f32| (v * s).round() as i32;
            let r = RECT { left: x + at(b.x), top: y + at(b.y), right: x + at(b.x + b.w), bottom: y + at(b.y + b.h) };
            self.shown = Some(Shown::open(*clsid, self.file.path.clone(), r));
        }
        Ok(())
    }

    fn body_rect(&self) -> RectF {
        RectF { x: PAD, y: HEAD, w: self.size.0 - 2.0 * PAD, h: self.size.1 - HEAD - PAD }
    }

    fn row_h(&self) -> f32 {
        if matches!(self.file.body, Body::Folder(_)) { ROW_H } else { LINE_H }
    }

    fn page(&self) -> usize {
        ((self.body_rect().h - 2.0 * PAD) / self.row_h()).floor().max(1.0) as usize
    }

    fn rows(&self) -> usize {
        match &self.file.body {
            Body::Folder(items) => items.len(),
            _ => self.lines.len(),
        }
    }

    pub fn scroll(&mut self, delta: i32, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        let by = -(delta.signum() * WHEEL_LINES * (delta.abs() / 120).max(1));
        let last = self.rows().saturating_sub(self.page());
        let top = self.top.saturating_add_signed(by as isize).min(last);
        if top == self.top {
            return;
        }
        self.top = top;
        if let Err(e) = self.draw(dev, text, theme) {
            log::debug(&format!("preview redraw failed: {e}"));
        }
    }

    fn draw(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme) -> Result<()> {
        let body = self.body_rect();
        let mono = TextStyle { size: TEXT, color: theme.text, mono: true, ..TextStyle::default() };
        let (page, top) = (self.page(), self.top);
        let PreviewWindow { visual, file, picture, lines: shown, size, scale, back, .. } = self;
        draw_on(visual.content_surface(), &dev.dwrite, text, theme, *scale, |p| {
            draw_head(p, size.0, file, *back, theme);
            match (&file.body, &*picture) {
                (Body::Picture(px) | Body::Handler(_, Some(px)), Some(bmp)) => p.image(bmp, fitted(px.size, body, *scale), 10.0),
                (Body::Icon(_), Some(bmp)) => p.scaled_image(bmp, RectF { x: body.x + (body.w - ICON) / 2.0, y: body.y + (body.h - ICON) / 2.0, w: ICON, h: ICON }),
                (Body::Text(t), _) => {
                    p.round_rect(body, 10.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x0E));
                    let inner = body.inset(PAD);
                    if shown.is_empty() {
                        let one = p.text_width("0000000000", &mono) / 10.0;
                        *shown = lines(t, (inner.w / one.max(1.0)).floor() as usize);
                    }
                    for (k, l) in shown.iter().skip(top).take(page).enumerate() {
                        p.text(l, RectF { y: inner.y + k as f32 * LINE_H, h: LINE_H, ..inner }, &mono);
                    }
                }
                (Body::Folder(items), _) => draw_folder(p, body, items.iter().skip(top).take(page), theme),
                _ => {}
            }
        })
    }
}

impl Drop for PreviewWindow {
    fn drop(&mut self) {
        self.shown = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
