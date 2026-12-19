//! The setup's window: one small page for installing, one for removing.

mod ops;
mod render;
#[cfg(test)]
mod tests;

use std::sync::mpsc::{Receiver, Sender, channel};

use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, IDC_ARROW, LoadCursorW,
    LoadIconW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, PostQuitMessage, RegisterClassExW, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, WINDOW_STYLE, WM_APP, WM_LBUTTONDOWN, WM_NCDESTROY, WNDCLASSEXW, WS_CAPTION, WS_EX_NOREDIRECTIONBITMAP,
    WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WM_DESTROY,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};

use super::install;
use ops::pick_folder;
use render::{H, Hit, W};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::render::device::RenderDevice;
use crate::settings::window::{glass, raise};
use crate::ui::painter::TextCache;

pub use render::Page;

const CLASS: PCWSTR = w!("PixelPerchSetup");
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);
/// The work in the background is done.
pub(super) const WM_DONE: u32 = WM_APP + 1;
/// Close the window (once nothing of it is running any more).
pub(super) const WM_LEAVE: u32 = WM_APP + 2;

pub(super) struct Win {
    pub(super) hwnd: HWND,
    pub(super) dev: RenderDevice,
    _target: DesktopWindowTarget,
    pub(super) content: SpriteVisual,
    pub(super) surface: CompositionDrawingSurface,
    pub(super) text: TextCache,
    pub(super) page: Page,
    pub(super) hits: Vec<(RectF, Hit)>,
    pub(super) scale: f32,
    pub(super) done: (Sender<Page>, Receiver<Page>),
}

/// Shows the window until it is closed.
pub fn show(page: Page) -> std::result::Result<(), String> {
    run(page).map_err(|e| {
        let text = HSTRING::from(format!("{}\n{}", tr("The window couldn't be opened."), e.message()));
        unsafe { MessageBoxW(None, &text, w!("Valtro"), MB_OK | MB_ICONERROR) };
        e.to_string()
    })
}

fn run(page: Page) -> Result<()> {
    let _queue = crate::ui_thread()?;
    let hwnd = create(page)?;
    raise(hwnd);
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn create(page: Page) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let icon = LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icon,
            hIconSm: icon,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let title = HSTRING::from(if matches!(page, Page::Remove { .. }) { tr("Remove Valtro") } else { tr("Valtro Setup") });
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            &title,
            STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            W as i32,
            H as i32,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let dpi = GetDpiForWindow(hwnd);
        centre(hwnd, dpi);
        glass(hwnd);
        let win = Win::new(hwnd, page, dpi as f32 / 96.0)?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(win)) as isize);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        if let Some(w) = state(hwnd) {
            w.layout();
        }
        Ok(hwnd)
    }
}

/// In the middle of the main screen, with room for the page.
fn centre(hwnd: HWND, dpi: u32) {
    unsafe {
        let k = dpi as f32 / 96.0;
        let mut r = RECT { left: 0, top: 0, right: (W * k) as i32, bottom: (H * k) as i32 };
        let _ = AdjustWindowRectExForDpi(&mut r, STYLE, false, WS_EX_NOREDIRECTIONBITMAP, dpi);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut info);
        let a = info.rcWork;
        let _ = SetWindowPos(hwnd, None, (a.left + a.right - w) / 2, (a.top + a.bottom - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn state(hwnd: HWND) -> Option<&'static mut Win> {
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Win;
    unsafe { p.as_mut() }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let usual = || unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    match msg {
        WM_NCDESTROY => {
            let p = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *mut Win;
            if !p.is_null() {
                drop(unsafe { Box::from_raw(p) });
            }
            usual()
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_LEAVE => {
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_LBUTTONDOWN if state(hwnd).and_then(|w| w.hit_at(lparam)) == Some(Hit::Folder) => {
            let picked = pick_folder(hwnd);
            if let (Some(w), Ok(dir)) = (state(hwnd), picked) {
                w.set_folder(install::folder_in(&dir));
            }
            LRESULT(0)
        }
        _ => state(hwnd).and_then(|w| w.handle(msg, wparam, lparam)).unwrap_or_else(usual),
    }
}

impl Win {
    fn new(hwnd: HWND, page: Page, scale: f32) -> Result<Win> {
        let dev = RenderDevice::new()?;
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let content = c.CreateSpriteVisual()?;
        target.SetRoot(&content)?;
        let surface = dev.create_surface(1.0, 1.0)?;
        Ok(Win { hwnd, _target: target, content, surface, dev, text: TextCache::default(), page, hits: Vec::new(), scale, done: channel() })
    }
}
