//! Window-owned and custom runtime icon inspection (`WM_GETICON`, class icons, comparison).

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeMedianCut,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::Win32::UI::WindowsAndMessaging::{
    GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW, HICON, IDI_APPLICATION, LoadIconW,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETICON,
};
use windows::core::{HSTRING, Result};

use super::icon_pixels;
use crate::render::device::RenderDevice;
use crate::render::image::icon_bitmap;

/// How long a window gets to hand over its icon.
const WINDOW_ASK_MS: u32 = 50;
/// WM_GETICON's sizes: the big one, the small one, the one Windows makes.
const ICON_SIZES: [usize; 3] = [1, 0, 2];

/// How often a window's own icon is looked at again: an app may change it.
const CUSTOM_CHECK: Duration = Duration::from_secs(2);
/// Icons are told apart at this size.
const COMPARE_PX: i32 = 32;
/// Closer than this on average, per colour channel (0-255), is the same
/// picture drawn again at another size.
const SAME_ICON_DIFF: u64 = 24;
/// Past this many windows looked at, the ones not seen lately are forgotten.
const CUSTOM_KEEP: usize = 256;

/// WM_GETICON's ICON_BIG.
const ICON_BIG: usize = 1;

thread_local! {
    /// Per window: when its icon was last looked at, which icon it was, and
    /// whether that differs from its program's.
    static CUSTOM: RefCell<HashMap<isize, (Instant, usize, bool)>> = RefCell::new(HashMap::new());
    /// Whether each program has an icon inside it, as found.
    static HAS_ICON: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
}

/// Whether two icons' pixels (same size, PBGRA) show the same picture.
pub(super) fn looks_alike(a: &[u8], b: &[u8]) -> bool {
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    let diff: u64 = a.iter().zip(b).map(|(x, y)| u64::from(x.abs_diff(*y))).sum();
    diff <= SAME_ICON_DIFF * a.len() as u64
}

/// The large icon window `hwnd` set for itself (WM_SETICON), not its
/// class's. Only the large one: a 16 px icon drawn bigger would look unlike
/// the program's sharp one, and would wrongly pass for an icon of its own.
fn set_icon(hwnd: isize) -> Option<usize> {
    let h = HWND(hwnd as *mut _);
    let mut icon = 0usize;
    let sent = unsafe { SendMessageTimeoutW(h, WM_GETICON, WPARAM(ICON_BIG), LPARAM(0), SMTO_ABORTIFHUNG, WINDOW_ASK_MS, Some(&mut icon)) };
    (sent.0 != 0 && icon != 0).then_some(icon)
}

/// An icon's pixels, `px` square (PBGRA).
fn hicon_pixels(icon: HICON, px: i32) -> Result<Vec<u8>> {
    let side = px.max(1) as u32;
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let src = wic.CreateBitmapFromHICON(icon)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&conv, side, side, WICBitmapInterpolationModeHighQualityCubic)?;
        let mut out = vec![0u8; (side * side * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), side * 4, &mut out)?;
        Ok(out)
    }
}

/// Whether `icon` is another picture than the one inside program `exe`
/// and than Windows' plain program icon.
fn differs_from_program(icon: usize, exe: &str) -> bool {
    let Ok(mine) = hicon_pixels(HICON(icon as *mut _), COMPARE_PX) else { return false };
    let program = icon_pixels(exe, COMPARE_PX).map(|(_, _, b)| b).unwrap_or_default();
    let plain = unsafe { LoadIconW(None, IDI_APPLICATION) }.ok().and_then(|i| hicon_pixels(i, COMPARE_PX).ok()).unwrap_or_default();
    !looks_alike(&mine, &program) && !looks_alike(&mine, &plain)
}

/// The icon window `hwnd` set for itself when it is not the one inside its
/// program `exe`: one picked in the app's settings, or a web app's (#63).
/// Looked at again every few seconds; compared only when it changed.
pub fn custom_window_icon(hwnd: isize, exe: &str) -> Option<usize> {
    let known = CUSTOM.with_borrow(|m| m.get(&hwnd).copied());
    if let Some((at, icon, custom)) = known
        && at.elapsed() < CUSTOM_CHECK
    {
        return custom.then_some(icon);
    }
    let icon = set_icon(hwnd);
    let custom = match (icon, known) {
        (None, _) => false,
        (Some(i), Some((_, was, custom))) if was == i => custom,
        (Some(i), _) => differs_from_program(i, exe),
    };
    CUSTOM.with_borrow_mut(|m| {
        if m.len() > CUSTOM_KEEP {
            m.retain(|_, (at, _, _)| at.elapsed() < CUSTOM_CHECK * 30);
        }
        m.insert(hwnd, (Instant::now(), icon.unwrap_or(0), custom));
    });
    icon.filter(|_| custom)
}

/// Whether the program `exe` has an icon of its own inside it. Without
/// one the shell shows Windows' plain program icon, and the app's icon is
/// only on its windows (Avalonia apps, #49). Unknown programs count as
/// having one.
pub fn has_icon(exe: &str) -> bool {
    if exe.is_empty() {
        return true;
    }
    HAS_ICON.with_borrow_mut(|m| *m.entry(exe.to_ascii_lowercase()).or_insert_with(|| unsafe { ExtractIconExW(&HSTRING::from(exe), -1, None, None, 0) } > 0))
}

/// The icon window `hwnd` shows in its title bar and Alt+Tab, at most `px`.
pub(super) fn window_icon(dev: &RenderDevice, hwnd: isize, px: i32) -> Result<ID2D1Bitmap1> {
    let h = HWND(hwnd as *mut _);
    let ask = |size: usize| {
        let mut icon = 0usize;
        let sent = unsafe { SendMessageTimeoutW(h, WM_GETICON, WPARAM(size), LPARAM(0), SMTO_ABORTIFHUNG, WINDOW_ASK_MS, Some(&mut icon)) };
        (sent.0 != 0 && icon != 0).then_some(icon)
    };
    let class = |which| Some(unsafe { GetClassLongPtrW(h, which) }).filter(|&i| i != 0);
    let icon = ICON_SIZES.into_iter().find_map(ask).or_else(|| class(GCLP_HICON)).or_else(|| class(GCLP_HICONSM)).ok_or_else(|| windows::core::Error::from_hresult(E_FAIL))?;
    // The icon stays the window's.
    icon_bitmap(dev, HICON(icon as *mut _), px.max(1) as u32)
}
