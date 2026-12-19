//! Reading and writing the Windows clipboard (UI thread only).

mod encode;
#[cfg(test)]
mod tests;

pub use encode::{
    INTERNAL_FORMAT, bmp_from_dib, capture_decision, dib_from_bgra, dropfiles_bytes, keep_copy,
    should_paste,
};

use std::time::Duration;

use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, EnumClipboardFormats,
    GetClipboardData, GetClipboardFormatNameW, GetClipboardOwner, IsClipboardFormatAvailable,
    OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_CONTROL, VK_V,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{HSTRING, Result};

const OPEN_TRIES: u32 = 3;
const OPEN_RETRY_MS: u64 = 50;

pub enum Captured {
    Files(Vec<String>),
    Image(Vec<u8>),
    Text(String),
}

pub enum Payload<'a> {
    Text(&'a str),
    Files(&'a [String]),
    Image { png: &'a [u8], dib: &'a [u8] },
}

pub fn listen(hwnd: HWND) -> Result<()> {
    unsafe { AddClipboardFormatListener(hwnd) }
}

fn owner_app() -> Option<String> {
    let w = unsafe { GetClipboardOwner() }.ok()?;
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
    let path = crate::task_manager::sys::exe_path(pid)?;
    path.rsplit(['\\', '/']).next().map(str::to_lowercase)
}

fn format(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

fn open(hwnd: HWND) -> bool {
    for i in 0..OPEN_TRIES {
        if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
            return true;
        }
        if i + 1 < OPEN_TRIES {
            std::thread::sleep(Duration::from_millis(OPEN_RETRY_MS));
        }
    }
    false
}

fn bytes_of(fmt: u32) -> Option<Vec<u8>> {
    unsafe {
        let h = GetClipboardData(fmt).ok()?;
        let g = HGLOBAL(h.0);
        let size = GlobalSize(g);
        let p = GlobalLock(g) as *const u8;
        if p.is_null() {
            return None;
        }
        let out = std::slice::from_raw_parts(p, size).to_vec();
        let _ = GlobalUnlock(g);
        Some(out)
    }
}

fn format_names() -> Vec<String> {
    let mut names = Vec::new();
    let mut f = 0;
    loop {
        f = unsafe { EnumClipboardFormats(f) };
        if f == 0 {
            break;
        }
        let mut buf = [0u16; 128];
        let n = unsafe { GetClipboardFormatNameW(f, &mut buf) };
        if n > 0 {
            names.push(String::from_utf16_lossy(&buf[..n as usize]));
        }
    }
    names
}

fn files() -> Option<Vec<String>> {
    let h = unsafe { GetClipboardData(CF_HDROP.0 as u32) }.ok()?;
    Some(files_in(HDROP(h.0))).filter(|f| !f.is_empty())
}

pub fn files_in(drop: HDROP) -> Vec<String> {
    unsafe {
        let n = DragQueryFileW(drop, u32::MAX, None);
        let one = |i: u32| {
            let len = DragQueryFileW(drop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            DragQueryFileW(drop, i, Some(&mut buf));
            String::from_utf16_lossy(&buf[..len])
        };
        (0..n).map(one).collect()
    }
}

fn text() -> Option<String> {
    let b = bytes_of(CF_UNICODETEXT.0 as u32)?;
    let wide: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    Some(String::from_utf16_lossy(&wide))
}

fn read_open(paused: bool, keep_private: bool, skip: &[String]) -> Option<(Captured, bool, Option<String>)> {
    let can = format("CanIncludeInClipboardHistory");
    let can_include = unsafe { IsClipboardFormatAvailable(can) }
        .is_ok()
        .then(|| bytes_of(can))
        .flatten()
        .and_then(|b| b.get(..4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])));
    let private = capture_decision(paused, &format_names(), can_include, keep_private)?;
    let has = |f: u32| unsafe { IsClipboardFormatAvailable(f) }.is_ok();
    let png = format("PNG");
    let got = if has(CF_HDROP.0 as u32) {
        files().map(Captured::Files)
    } else if has(png) {
        bytes_of(png).map(Captured::Image)
    } else if has(CF_DIB.0 as u32) {
        bytes_of(CF_DIB.0 as u32).and_then(|d| bmp_from_dib(&d)).map(Captured::Image)
    } else if has(CF_UNICODETEXT.0 as u32) {
        text().map(Captured::Text)
    } else {
        None
    };
    let app = owner_app();
    got.filter(|c| keep_copy(app.as_deref(), matches!(c, Captured::Image(_)), skip)).map(|c| (c, private, app))
}

pub fn read_text(hwnd: HWND) -> Option<String> {
    if !open(hwnd) {
        return None;
    }
    let out = unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32) }.ok().and_then(|_| text());
    unsafe {
        let _ = CloseClipboard();
    }
    out
}

pub fn read(hwnd: HWND, paused: bool, keep_private: bool, skip: &[String]) -> Option<(Captured, bool, Option<String>)> {
    if paused || !open(hwnd) {
        return None;
    }
    let out = read_open(paused, keep_private, skip);
    unsafe {
        let _ = CloseClipboard();
    }
    out
}

fn set(fmt: u32, data: &[u8]) -> Result<()> {
    unsafe {
        let g = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1))?;
        let p = GlobalLock(g) as *mut u8;
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(g);
        }
        SetClipboardData(fmt, Some(HANDLE(g.0)))?;
        Ok(())
    }
}

pub fn foreground() -> (HWND, Option<String>) {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() {
            return (h, None);
        }
        let mut buf = [0u16; 128];
        let n = GetClassNameW(h, &mut buf);
        (h, (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize])))
    }
}

pub fn send_paste() {
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() },
        },
    };
    let inputs = [key(VK_CONTROL, false), key(VK_V, false), key(VK_V, true), key(VK_CONTROL, true)];
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

pub fn write(hwnd: HWND, p: Payload) -> Result<()> {
    if !open(hwnd) {
        return Err(windows::core::Error::from_thread());
    }
    let res = (|| unsafe {
        EmptyClipboard()?;
        match p {
            Payload::Text(t) => {
                let wide: Vec<u8> = t.encode_utf16().chain([0]).flat_map(|u| u.to_le_bytes()).collect();
                set(CF_UNICODETEXT.0 as u32, &wide)?;
            }
            Payload::Files(f) => set(CF_HDROP.0 as u32, &dropfiles_bytes(f))?,
            Payload::Image { png, dib } => {
                set(format("PNG"), png)?;
                set(CF_DIB.0 as u32, dib)?;
            }
        }
        set(format(INTERNAL_FORMAT), &[0])
    })();
    unsafe {
        let _ = CloseClipboard();
    }
    res
}
