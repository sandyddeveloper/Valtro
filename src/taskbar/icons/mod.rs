//! App icons for the dock, from the shell (the same icons Windows' own
//! taskbar and Start show), cached per app.

#[cfg(test)]
mod tests;
mod wic;
mod window;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SHDefExtractIconW, SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
use windows::core::{HSTRING, Result};

use crate::render::device::RenderDevice;
use crate::render::image::{icon_bitmap, upload_pbgra};

pub(in crate::taskbar) use wic::{hicon_bitmap, image_file_bitmap, pidl_icon};
pub use window::{custom_window_icon, has_icon};

/// How a running window's own icon is named among an app's icon sources.
const WINDOW_PREFIX: &str = "window:";
/// An icon inside a file, by index: `iconfile:<index>|<path>` (what a
/// browser profile's window asks for).
const FILE_PREFIX: &str = "iconfile:";
/// A window with no icon yet (an app sets it a moment after it opens) is
/// asked again this often, this many times.
pub(super) const WINDOW_RETRY_MS: u64 = 2000;
pub(super) const WINDOW_TRIES: u32 = 10;

/// Icon sizes Windows apps ship (the sizes Windows itself asks for at its
/// usual scales).
const STOCK_PX: [i32; 7] = [16, 20, 24, 32, 40, 48, 64];

/// Outlines this close are the same drawing at another size; apps that
/// ship another drawing for large sizes (DBeaver: the whole beaver, small
/// it is a head in a ring) are much further apart.
pub(super) const SAME_SHAPE: f32 = 20.0;

/// The icon source that is window `hwnd`'s own icon.
pub fn window_source(hwnd: isize) -> String {
    format!("{WINDOW_PREFIX}{hwnd}")
}

/// The icon source for icon `index` of `path` (an .exe, .dll or .ico).
pub fn file_icon_source(path: &str, index: i32) -> String {
    format!("{FILE_PREFIX}{index}|{path}")
}

/// The file and index an icon source names, if it names one.
pub(super) fn file_of(source: &str) -> Option<(i32, &str)> {
    let (index, path) = source.strip_prefix(FILE_PREFIX)?.split_once('|')?;
    Some((index.parse().ok()?, path))
}

/// Icon `index` of `path`, `px` square.
fn file_icon(dev: &RenderDevice, path: &str, index: i32, px: i32) -> Result<ID2D1Bitmap1> {
    let mut icon = HICON::default();
    let side = px.max(1) as u32;
    unsafe { SHDefExtractIconW(&HSTRING::from(path), index, 0, Some(&mut icon), None, side) }.ok()?;
    if icon.is_invalid() {
        return Err(windows::core::Error::from_hresult(E_FAIL));
    }
    let bmp = icon_bitmap(dev, icon, side);
    unsafe {
        let _ = DestroyIcon(icon);
    }
    bmp
}

/// The icon source for icon `icon` that window `hwnd` set for itself: it
/// names the icon too, so one the app sets while running is drawn.
pub fn custom_source(hwnd: isize, icon: usize) -> String {
    format!("{WINDOW_PREFIX}{hwnd}:{icon}")
}

/// The window an icon source names, if it names one.
pub(super) fn window_of(source: &str) -> Option<isize> {
    source.strip_prefix(WINDOW_PREFIX)?.split(':').next()?.parse().ok()
}

/// Whether an app whose window had no icon is due to be asked again, after
/// `tries` and `since` the last.
pub(super) fn retry_due(tries: u32, since: Duration) -> bool {
    tries < WINDOW_TRIES && since >= Duration::from_millis(WINDOW_RETRY_MS)
}

/// The icon of a pin entry, program or `shell:AppsFolder\<id>`, at least
/// `px` square.
pub fn shell_icon(dev: &RenderDevice, source: &str, px: i32) -> Result<ID2D1Bitmap1> {
    let (w, h, buf) = icon_pixels(source, px)?;
    upload_pbgra(dev, w, h, &buf)
}

/// The shipped icon size nearest a `dip` slot at `scale` (a tie takes the
/// larger): drawn at that size, an icon shows its own hand-made pixels
/// instead of a resampled blur (a 20 DIP slot at 125% is 25 px, a size no
/// app ships; 24 px is crisp).
pub fn native_icon_px(dip: f32, scale: f32) -> i32 {
    let want = dip * scale;
    let off = |s: i32| (s as f32 - want).abs();
    STOCK_PX.into_iter().min_by(|a, b| off(*a).total_cmp(&off(*b)).then(b.cmp(a))).unwrap_or(24)
}

/// The icon as premultiplied BGRA pixels, `px` square: (width, height,
/// pixels). Our own program's comes straight from its resources (the
/// shell's icon cache can hold an old one).
pub fn icon_pixels(source: &str, px: i32) -> Result<(u32, u32, Vec<u8>)> {
    let own = std::env::current_exe().map(|p| p.to_string_lossy().eq_ignore_ascii_case(source)).unwrap_or(false);
    let side = px.max(1) as u32;
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    let (w, h, buf) = if own { wic::own_icon(&wic, px)? } else { wic::shell_pixels(&wic, source, px, SIIGBF_ICONONLY)? };
    wic::resized(&wic, (w, h, buf), side)
}

/// The icon at `large` px for the dock's zoom: the largest size the app
/// ships that is the drawing shown at `small` px, else that drawing made
/// larger, so the icon doesn't change under the pointer.
pub fn zoom_pixels(source: &str, small: i32, large: i32) -> Result<(u32, u32, Vec<u8>)> {
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    let base = icon_pixels(source, small)?;
    let mut sizes = vec![large];
    sizes.extend(STOCK_PX.into_iter().rev().filter(|p| *p > small && *p < large));
    for px in sizes {
        let Ok(big) = icon_pixels(source, px) else { continue };
        let down = wic::resized(&wic, (big.0, big.1, big.2.clone()), base.0)?;
        if wic::shape_distance(&base.2, &down.2) <= SAME_SHAPE {
            return wic::resized(&wic, big, large.max(1) as u32);
        }
    }
    wic::resized(&wic, base, large.max(1) as u32)
}

/// Windows' picture of what is in a file (a video's, a document's first
/// page), at most `px` square. Fails for files it has none of.
pub fn thumbnail_pixels(path: &str, px: i32) -> Result<(u32, u32, Vec<u8>)> {
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    wic::shell_pixels(&wic, path, px, SIIGBF_THUMBNAILONLY)
}

/// Whether the shell can still find an entry (an uninstalled app's pin
/// can't be found).
pub fn opens(entry: &str) -> bool {
    let item: Result<IShellItem> = unsafe { SHCreateItemFromParsingName(&HSTRING::from(entry), None) };
    item.is_ok()
}

/// An app's name as Start shows it.
pub fn shell_name(source: &str) -> Option<String> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(source), None).ok()?;
        let p = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty())
    }
}

/// Icons by app (group key) and size; a failed lookup is remembered too.
#[derive(Default)]
pub struct IconCache {
    /// With the sources it came from: other sources (a new custom icon)
    /// look it up again.
    map: HashMap<(String, i32), (Vec<String>, Option<ID2D1Bitmap1>)>,
    /// Apps whose window had no icon yet: when it was last asked, and how
    /// often before.
    waiting: HashMap<(String, i32), (Instant, u32)>,
}

impl IconCache {
    /// The icon for `key`, from the first of `sources` that has one.
    pub fn get(&mut self, dev: &RenderDevice, key: &str, sources: &[String], px: i32) -> Option<ID2D1Bitmap1> {
        let k = (key.to_string(), px);
        if let Some((was, v)) = self.map.get(&k)
            && was.as_slice() == sources
        {
            let again = self.waiting.get(&k).is_some_and(|&(at, tries)| retry_due(tries, at.elapsed()));
            if !again {
                return v.clone();
            }
        }
        let mut no_window_icon = false;
        let bmp = sources.iter().filter(|s| !s.is_empty()).find_map(|s| match window_of(s) {
            Some(h) => {
                let icon = window::window_icon(dev, h, px).ok();
                no_window_icon = icon.is_none();
                icon
            }
            None => match file_of(s) {
                Some((index, path)) => file_icon(dev, path, index, px).ok(),
                None => shell_icon(dev, s, px).ok(),
            },
        });
        if no_window_icon {
            let tries = self.waiting.get(&k).map_or(0, |&(_, t)| t + 1);
            self.waiting.insert(k.clone(), (Instant::now(), tries));
        } else {
            self.waiting.remove(&k);
        }
        self.map.insert(k, (sources.to_vec(), bmp.clone()));
        bmp
    }

    /// The icon for `key` at `large` px, for the dock's zoom: the drawing it
    /// has at `small` px (see `zoom_pixels`).
    pub fn get_zoom(&mut self, dev: &RenderDevice, key: &str, sources: &[String], small: i32, large: i32) -> Option<ID2D1Bitmap1> {
        let k = (format!("zoom:{key}"), large);
        if let Some((was, v)) = self.map.get(&k)
            && was.as_slice() == sources
        {
            return v.clone();
        }
        // Only the shell's icons come in sizes of their own; a window's
        // icon, the other kinds, are what `get` gives.
        let first = sources.iter().find(|s| !s.is_empty())?;
        if window_of(first).is_some() || file_of(first).is_some() {
            return self.get(dev, key, sources, large);
        }
        match zoom_pixels(first, small, large).and_then(|(w, h, px)| upload_pbgra(dev, w, h, &px)) {
            Ok(bmp) => {
                self.map.insert(k, (sources.to_vec(), Some(bmp.clone())));
                Some(bmp)
            }
            Err(_) => self.get(dev, key, sources, large),
        }
    }

    /// Forgets every icon (the device or the pins changed).
    pub fn clear(&mut self) {
        self.map.clear();
        self.waiting.clear();
    }
}
