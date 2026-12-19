//! Keyboard and IME composition message handling for the open island.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::Ime::{
    GCS_COMPSTR, GCS_RESULTSTR, IME_COMPOSITION_STRING, ISC_SHOWUICOMPOSITIONWINDOW, ImmGetCompositionStringW,
    ImmGetContext, ImmReleaseContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_BACK};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, WM_CHAR, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_SETCONTEXT,
    WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_SYSCHAR, WM_SYSKEYUP,
};

use crate::layout::SizeClass;

use super::App;

impl App {
    pub(super) fn handle_key_ime_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_CHAR if self.size == SizeClass::Expanded => {
                let c = joined(&mut self.ptr.half_char, wparam.0 as u16);
                if c.is_some_and(|c| self.with_active(|p, ctx| p.on_char(c, ctx))) {
                    self.redraw();
                }
                Some(LRESULT(0))
            }
            WM_IME_SETCONTEXT => {
                let lp = LPARAM(lparam.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize));
                Some(unsafe { DefWindowProcW(self.hwnd(), msg, wparam, lp) })
            }
            WM_IME_STARTCOMPOSITION if self.size == SizeClass::Expanded => {
                self.ptr.ime_typed.clear();
                Some(LRESULT(0))
            }
            WM_IME_COMPOSITION if self.size == SizeClass::Expanded => {
                let flags = lparam.0 as u32;
                if flags & GCS_RESULTSTR.0 != 0 {
                    let done = ime_string(self.hwnd(), GCS_RESULTSTR);
                    self.ime_retype(&done);
                    self.ptr.ime_typed.clear();
                }
                if flags & GCS_COMPSTR.0 != 0 || flags & GCS_RESULTSTR.0 == 0 {
                    let now = if flags & GCS_COMPSTR.0 != 0 { ime_string(self.hwnd(), GCS_COMPSTR) } else { String::new() };
                    self.ime_retype(&now);
                }
                Some(LRESULT(0))
            }
            WM_IME_ENDCOMPOSITION if self.size == SizeClass::Expanded => {
                self.ime_retype("");
                Some(LRESULT(0))
            }
            WM_KEYDOWN if self.size == SizeClass::Expanded => {
                let key = VIRTUAL_KEY(wparam.0 as u16);
                if self.with_active(|p, ctx| p.on_key(key, ctx)) {
                    self.redraw();
                }
                Some(LRESULT(0))
            }
            WM_SYSKEYUP | WM_SYSCHAR if self.size == SizeClass::Expanded => Some(LRESULT(0)),
            _ => None,
        }
    }

    fn ime_retype(&mut self, want: &str) {
        let (back, add) = ime_steps(&self.ptr.ime_typed, want);
        let mut changed = false;
        for _ in 0..back {
            changed |= self.with_active(|p, ctx| p.on_key(VK_BACK, ctx));
            changed |= self.with_active(|p, ctx| p.on_char('\u{8}', ctx));
        }
        for c in add.chars() {
            changed |= self.with_active(|p, ctx| p.on_char(c, ctx));
        }
        self.ptr.ime_typed = want.to_string();
        if changed {
            self.redraw();
        }
    }
}

fn ime_string(hwnd: HWND, kind: IME_COMPOSITION_STRING) -> String {
    unsafe {
        let ctx = ImmGetContext(hwnd);
        if ctx.is_invalid() {
            return String::new();
        }
        let bytes = ImmGetCompositionStringW(ctx, kind, None, 0);
        let mut buf = vec![0u16; (bytes.max(0) as usize).div_ceil(2)];
        if !buf.is_empty() {
            ImmGetCompositionStringW(ctx, kind, Some(buf.as_mut_ptr().cast()), bytes as u32);
        }
        let _ = ImmReleaseContext(hwnd, ctx);
        String::from_utf16_lossy(&buf)
    }
}

pub(super) fn ime_steps(shown: &str, want: &str) -> (usize, String) {
    let same = shown.chars().zip(want.chars()).take_while(|(a, b)| a == b).count();
    (shown.chars().count() - same, want.chars().skip(same).collect())
}

pub(super) fn joined(half: &mut Option<u16>, unit: u16) -> Option<char> {
    let first = half.take();
    if (0xD800..0xDC00).contains(&unit) {
        *half = Some(unit);
        return None;
    }
    char::decode_utf16(first.into_iter().chain([unit])).last()?.ok()
}
