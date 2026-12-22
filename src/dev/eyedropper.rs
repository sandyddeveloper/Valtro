//! Lightweight Windows GDI screen magnifier eyedropper: snapshots virtual screen on start,
//! zooms 11x11 pixels cleanly under cursor, Left-click emits `AppEvent::PickedColor`, Esc cancels.

use std::sync::{Mutex, Once, OnceLock};

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, GetPixel, HDC, HGDIOBJ,
    InvalidateRect, PAINTSTRUCT, PS_SOLID, ReleaseDC, RoundRect, SRCCOPY, SelectObject, SetBkMode,
    SetTextColor, StretchBlt, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetCapture, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetCursorPos, GetSystemMetrics, IDC_CROSS, LoadCursorW,
    RegisterClassExW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SW_SHOWNOACTIVATE, SetForegroundWindow, ShowWindow, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_PAINT, WM_RBUTTONDOWN, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::events::{AppEvent, EventSender};

const CLASS: PCWSTR = w!("ValtroEyedropper");
const ZOOM_CELLS: i32 = 9;
const CELL_PX: i32 = 12;

struct PickerData {
    tx: EventSender,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    mem_dc: isize,
    bmp: isize,
    old_bmp: isize,
}

fn slot() -> &'static Mutex<Option<PickerData>> {
    static S: OnceLock<Mutex<Option<PickerData>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: HINSTANCE(inst.0),
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

fn colorref_to_rgb(c: COLORREF) -> (u8, u8, u8) {
    let v = c.0;
    ((v & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, ((v >> 16) & 0xFF) as u8)
}

/// Opens a frozen virtual-desktop magnifier overlay for picking any screen pixel color.
pub fn open(tx: EventSender) {
    register();
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, vw, vh);
        let old = SelectObject(mem, HGDIOBJ(bmp.0));
        let _ = BitBlt(mem, 0, 0, vw, vh, Some(screen), vx, vy, SRCCOPY);
        let _ = ReleaseDC(None, screen);
        if let Ok(mut g) = slot().lock() {
            *g = Some(PickerData { tx, vx, vy, vw, vh, mem_dc: mem.0 as isize, bmp: bmp.0 as isize, old_bmp: old.0 as isize });
        }
        let Ok(inst) = GetModuleHandleW(None) else { return };
        if let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            PCWSTR::null(),
            WS_POPUP,
            vx, vy, vw, vh,
            None, None, Some(HINSTANCE(inst.0)), None,
        ) {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetForegroundWindow(hwnd);
            SetCapture(hwnd);
        }
    }
}

fn cleanup() {
    if let Ok(mut g) = slot().lock()
        && let Some(d) = g.take()
    {
        unsafe {
            let mem = HDC(d.mem_dc as *mut _);
            let _ = SelectObject(mem, HGDIOBJ(d.old_bmp as *mut _));
            let _ = DeleteDC(mem);
            let _ = DeleteObject(HGDIOBJ(d.bmp as *mut _));
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let mut pt = POINT::default();
            let _ = unsafe { GetCursorPos(&mut pt) };
            let picked = slot().lock().ok().and_then(|g| {
                let d = g.as_ref()?;
                let col = unsafe { GetPixel(HDC(d.mem_dc as *mut _), pt.x - d.vx, pt.y - d.vy) };
                Some((d.tx.clone(), colorref_to_rgb(col)))
            });
            cleanup();
            unsafe { let _ = DestroyWindow(hwnd); }
            if let Some((tx, (r, g, b))) = picked {
                tx.send(AppEvent::PickedColor(r, g, b));
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            cleanup();
            unsafe { let _ = DestroyWindow(hwnd); }
            LRESULT(0)
        }
        WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => {
            cleanup();
            unsafe { let _ = DestroyWindow(hwnd); }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            if let Ok(g) = slot().lock()
                && let Some(d) = g.as_ref()
            {
                let mem = HDC(d.mem_dc as *mut _);
                let mut pt = POINT::default();
                let _ = unsafe { GetCursorPos(&mut pt) };
                let (cx, cy) = (pt.x - d.vx, pt.y - d.vy);
                unsafe {
                    let _ = BitBlt(hdc, 0, 0, d.vw, d.vh, Some(mem), 0, 0, SRCCOPY);
                    let rgb = colorref_to_rgb(GetPixel(mem, cx, cy));
                    let box_sz = ZOOM_CELLS * CELL_PX;
                    let lx = if cx + box_sz + 24 < d.vw { cx + 18 } else { cx - box_sz - 18 };
                    let ly = if cy + box_sz + 44 < d.vh { cy + 18 } else { cy - box_sz - 44 };
                    let bg = CreateSolidBrush(COLORREF(0x001E_1E22));
                    let pen = CreatePen(PS_SOLID, 2, COLORREF(0x00FF_FFFF));
                    let _ = SelectObject(hdc, HGDIOBJ(bg.0));
                    let _ = SelectObject(hdc, HGDIOBJ(pen.0));
                    let _ = RoundRect(hdc, lx - 4, ly - 4, lx + box_sz + 4, ly + box_sz + 28, 12, 12);
                    let _ = StretchBlt(hdc, lx, ly, box_sz, box_sz, Some(mem), cx - ZOOM_CELLS / 2, cy - ZOOM_CELLS / 2, ZOOM_CELLS, ZOOM_CELLS, SRCCOPY);
                    let mid_x = lx + (ZOOM_CELLS / 2) * CELL_PX;
                    let mid_y = ly + (ZOOM_CELLS / 2) * CELL_PX;
                    let _ = FillRect(hdc, &RECT { left: mid_x, top: mid_y, right: mid_x + CELL_PX, bottom: mid_y + 1 }, bg);
                    let _ = FillRect(hdc, &RECT { left: mid_x, top: mid_y + CELL_PX - 1, right: mid_x + CELL_PX, bottom: mid_y + CELL_PX }, bg);
                    let _ = SetBkMode(hdc, TRANSPARENT);
                    let _ = SetTextColor(hdc, COLORREF(0x00FF_FFFF));
                    let mut label: Vec<u16> = format!("#{:02X}{:02X}{:02X}", rgb.0, rgb.1, rgb.2).encode_utf16().collect();
                    let mut tr = RECT { left: lx, top: ly + box_sz + 4, right: lx + box_sz, bottom: ly + box_sz + 24 };
                    let _ = DrawTextW(hdc, &mut label, &mut tr, Default::default());
                    let _ = DeleteObject(HGDIOBJ(bg.0));
                    let _ = DeleteObject(HGDIOBJ(pen.0));
                }
            }
            unsafe { let _ = EndPaint(hwnd, &ps); }
            LRESULT(0)
        }
        _ => unsafe { windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
