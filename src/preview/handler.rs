//! Out-of-process Windows preview handler hosting (PDF, Office, video, etc.).

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Once};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CLSIDFromString, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, STGM_READ, STGM_SHARE_DENY_NONE,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    HKEY_CLASSES_ROOT, REG_ROUTINE_FLAGS, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY, RegGetValueW,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
use windows::Win32::UI::Shell::{
    ASSOCF_INIT_DEFAULTTOSTAR, ASSOCSTR_SHELLEXTENSION, AssocQueryStringW, IInitializeWithItem,
    IPreviewHandler, IShellItem, SHCreateItemFromParsingName, SHCreateStreamOnFileEx,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_TOPMOST,
    IDC_ARROW, LoadCursorW, MA_NOACTIVATE, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW,
    RegisterClassExW, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowPos, TranslateMessage, WM_MOUSEACTIVATE, WM_QUIT,
    WNDCLASSEXW, WS_CLIPCHILDREN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, PWSTR, Result, w};

const CLASS: PCWSTR = w!("PixelPerchPreviewHost");
const PREVIEW_HANDLER: PCWSTR = w!("{8895b1c6-b41f-4c1c-a562-0d564250836f}");

pub fn handler_for(path: &str) -> Option<GUID> {
    let ext = Path::new(path).extension()?.to_string_lossy();
    let mut buf = [0u16; 64];
    let mut len = buf.len() as u32;
    let found = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_DEFAULTTOSTAR,
            ASSOCSTR_SHELLEXTENSION,
            &HSTRING::from(format!(".{ext}")),
            PREVIEW_HANDLER,
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
        )
    };
    if found.is_err() {
        return None;
    }
    let clsid = unsafe { CLSIDFromString(PCWSTR(buf.as_ptr())) }.ok()?;
    runs_apart(&clsid).then_some(clsid)
}

pub(super) fn runs_apart(clsid: &GUID) -> bool {
    let key = format!("CLSID\\{{{clsid:?}}}");
    let has = |sub: &str, value: PCWSTR, view: REG_ROUTINE_FLAGS| unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            &HSTRING::from(sub),
            value,
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND | view,
            None,
            None,
            None,
        )
        .is_ok()
    };
    [RRF_SUBKEY_WOW6464KEY, RRF_SUBKEY_WOW6432KEY].into_iter().any(|v| has(&key, w!("AppID"), v) || has(&format!("{key}\\LocalServer32"), PCWSTR::null(), v))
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
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

pub struct Shown {
    stop: Arc<AtomicBool>,
    thread: Arc<AtomicU32>,
    host: Arc<AtomicIsize>,
}

static RUNNING: AtomicUsize = AtomicUsize::new(0);
pub(super) const MOST_RUNNING: usize = 4;

pub(super) struct Place;

impl Place {
    pub(super) fn take() -> Option<Place> {
        let more = |n| (n < MOST_RUNNING).then_some(n + 1);
        RUNNING.try_update(Ordering::SeqCst, Ordering::SeqCst, more).ok().map(|_| Place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Shown {
    pub fn open(clsid: GUID, path: String, r: RECT) -> Shown {
        let stop = Arc::new(AtomicBool::new(false));
        let thread = Arc::new(AtomicU32::new(0));
        let host = Arc::new(AtomicIsize::new(0));
        let Some(place) = Place::take() else {
            crate::log::debug("preview handler: too many still running");
            return Shown { stop, thread, host };
        };
        let (s, t, up) = (stop.clone(), thread.clone(), host.clone());
        let spawned = std::thread::Builder::new().name("preview handler".into()).spawn(move || unsafe {
            let _place = place;
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
            t.store(GetCurrentThreadId(), Ordering::SeqCst);
            match show(&clsid, &path, r, &s, &up) {
                Ok((host, handler)) => {
                    while !s.load(Ordering::SeqCst) && GetMessageW(&mut m, None, 0, 0).as_bool() {
                        let _ = TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                    let _ = handler.Unload();
                    drop(handler);
                    up.store(0, Ordering::SeqCst);
                    let _ = DestroyWindow(host);
                }
                Err(e) => crate::log::debug(&format!("preview handler failed: {e}")),
            }
            CoUninitialize();
        });
        if let Err(e) = spawned {
            crate::log::debug(&format!("preview handler thread failed: {e}"));
        }
        Shown { stop, thread, host }
    }
}

unsafe fn show(clsid: &GUID, path: &str, r: RECT, stop: &AtomicBool, up: &AtomicIsize) -> Result<(HWND, IPreviewHandler)> {
    register_class();
    let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    unsafe {
        let host = CreateWindowExW(ex, CLASS, None, WS_POPUP | WS_CLIPCHILDREN, r.left, r.top, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
        let made = (|| -> Result<IPreviewHandler> {
            let handler: IPreviewHandler = CoCreateInstance(clsid, None, CLSCTX_LOCAL_SERVER)?;
            init(&handler, path)?;
            handler.SetWindow(host, &RECT { left: 0, top: 0, right: w, bottom: h })?;
            handler.DoPreview()?;
            Ok(handler)
        })();
        match made {
            Ok(handler) if !stop.load(Ordering::SeqCst) => {
                let round = DWMWCP_ROUNDSMALL;
                let _ = DwmSetWindowAttribute(host, DWMWA_WINDOW_CORNER_PREFERENCE, (&round as *const DWM_WINDOW_CORNER_PREFERENCE).cast(), size_of_val(&round) as u32);
                let _ = SetWindowPos(host, Some(HWND_TOPMOST), r.left, r.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                up.store(host.0 as isize, Ordering::SeqCst);
                Ok((host, handler))
            }
            made => {
                if let Ok(handler) = made {
                    let _ = handler.Unload();
                }
                let _ = DestroyWindow(host);
                Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_ABORT))
            }
        }
    }
}

fn init(handler: &IPreviewHandler, path: &str) -> Result<()> {
    let p = HSTRING::from(path);
    let mode = (STGM_READ | STGM_SHARE_DENY_NONE).0;
    if let Ok(i) = handler.cast::<IInitializeWithStream>() {
        let stream = unsafe { SHCreateStreamOnFileEx(&p, mode, 0, false, None)? };
        return unsafe { i.Initialize(&stream, STGM_READ.0) };
    }
    if let Ok(i) = handler.cast::<IInitializeWithItem>() {
        let item: IShellItem = unsafe { SHCreateItemFromParsingName(&p, None)? };
        return unsafe { i.Initialize(&item, STGM_READ.0) };
    }
    unsafe { handler.cast::<IInitializeWithFile>()?.Initialize(&p, STGM_READ.0) }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let host = self.host.load(Ordering::SeqCst);
        if host != 0 {
            let flags = SWP_HIDEWINDOW | SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER;
            unsafe {
                let _ = SetWindowPos(HWND(host as *mut _), None, 0, 0, 0, 0, flags);
            }
        }
        let t = self.thread.load(Ordering::SeqCst);
        if t != 0 {
            unsafe {
                let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}
