//! WIC image decoding, scaling, premultiplication, and shell item icon extraction.

use windows::Win32::Foundation::{E_FAIL, SIZE};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Gdi::{DeleteObject, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeHighQualityCubic,
    WICBitmapPaletteTypeMedianCut, WICBitmapUsePremultipliedAlpha,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromIDList, SHCreateItemFromParsingName, SIIGBF, SIIGBF_ICONONLY};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW};
use windows::core::{HSTRING, Interface, PCWSTR, Result};

use crate::render::device::RenderDevice;
use crate::render::image::upload_pbgra;

/// BGRA pixels with their colour multiplied by their alpha. The shell hands
/// out both kinds without saying which; only plain alpha has a colour
/// brighter than its alpha.
pub(super) fn premultiplied(px: Vec<u8>) -> Vec<u8> {
    let brightest = |p: &[u8]| p[0].max(p[1]).max(p[2]);
    if px.chunks_exact(4).all(|p| brightest(p) <= p[3]) {
        return px;
    }
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        // No alpha kept at all: a solid picture.
        return px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    }
    let times = |c: u8, a: u8| ((c as u32 * a as u32 + 127) / 255) as u8;
    px.chunks_exact(4).flat_map(|p| [times(p[0], p[3]), times(p[1], p[3]), times(p[2], p[3]), p[3]]).collect()
}

/// Pixels made `side` square, smoothly (as they are when they already are).
pub(super) fn resized(wic: &IWICImagingFactory, (w, h, buf): (u32, u32, Vec<u8>), side: u32) -> Result<(u32, u32, Vec<u8>)> {
    if (w, h) == (side, side) {
        return Ok((w, h, buf));
    }
    unsafe {
        let src = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppPBGRA, w * 4, &buf)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&src, side, side, WICBitmapInterpolationModeHighQualityCubic)?;
        let mut out = vec![0u8; (side * side * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), side * 4, &mut out)?;
        Ok((side, side, out))
    }
}

/// How far apart two same-size icons' outlines are: the mean difference of
/// their alpha, 0 to 255.
pub(super) fn shape_distance(a: &[u8], b: &[u8]) -> f32 {
    let n = (a.len() / 4).max(1) as f32;
    a.chunks_exact(4).zip(b.chunks_exact(4)).map(|(x, y)| (x[3] as i32 - y[3] as i32).unsigned_abs()).sum::<u32>() as f32 / n
}

/// Our own program's icon, as premultiplied pixels.
pub(super) fn own_icon(wic: &IWICImagingFactory, px: i32) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let h = LoadImageW(Some(GetModuleHandleW(None)?.into()), PCWSTR(1 as _), IMAGE_ICON, px, px, LR_DEFAULTCOLOR)?;
        let icon = HICON(h.0);
        let bmp = wic.CreateBitmapFromHICON(icon);
        let _ = DestroyIcon(icon);
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&bmp?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        pixels_of(&conv.cast()?)
    }
}

/// Converts a borrowed `HICON` into a crisp, premultiplied `px`-square D2D bitmap.
pub(in crate::taskbar) fn hicon_bitmap(dev: &RenderDevice, icon: HICON, px: i32) -> Result<ID2D1Bitmap1> {
    let side = px.max(1) as u32;
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let src = wic.CreateBitmapFromHICON(icon)?;
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let (w, h, buf) = pixels_of(&conv.cast()?)?;
        let (w, h, buf) = resized(&wic, (w, h, premultiplied(buf)), side)?;
        upload_pbgra(dev, w, h, &buf)
    }
}

/// Decodes an image file (`.png`, `.jpg`, etc.) into a `px`-square D2D bitmap.
pub(in crate::taskbar) fn image_file_bitmap(dev: &RenderDevice, path: &str, px: i32) -> Result<ID2D1Bitmap1> {
    let side = px.max(1) as u32;
    // An icon is small; anything larger isn't one and would hold up the menu.
    const MOST: u64 = 4 << 20;
    let fail = || windows::core::Error::from_hresult(E_FAIL);
    if std::fs::metadata(path).map_err(|_| fail())?.len() > MOST {
        return Err(fail());
    }
    let bytes = std::fs::read(path).map_err(|_| fail())?;
    let (w, h, buf) = crate::render::image::decode_pixels(&bytes, side)?;
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    let (w, h, buf) = resized(&wic, (w, h, buf), side)?;
    upload_pbgra(dev, w, h, &buf)
}

/// Loads the shell icon for a serialized PIDL using `IShellItemImageFactory`.
pub(in crate::taskbar) fn pidl_icon(dev: &RenderDevice, pidl: &[u8], px: i32) -> Result<ID2D1Bitmap1> {
    let side = px.max(1) as u32;
    let mut aligned = vec![0u16; pidl.len() / 2 + 2];
    unsafe { std::ptr::copy_nonoverlapping(pidl.as_ptr(), aligned.as_mut_ptr().cast::<u8>(), pidl.len()) };
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromIDList(aligned.as_ptr().cast::<ITEMIDLIST>()) }?;
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    let (w, h, buf) = factory_pixels(&wic, &factory, px, SIIGBF_ICONONLY)?;
    let (w, h, buf) = resized(&wic, (w, h, buf), side)?;
    upload_pbgra(dev, w, h, &buf)
}

/// The shell's icon, asked for at exactly `px` (the app's own image of that
/// size when it has one), as premultiplied pixels.
pub(super) fn shell_pixels(wic: &IWICImagingFactory, source: &str, px: i32, what: SIIGBF) -> Result<(u32, u32, Vec<u8>)> {
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(&HSTRING::from(source), None)? };
    factory_pixels(wic, &factory, px, what)
}

fn factory_pixels(wic: &IWICImagingFactory, factory: &IShellItemImageFactory, px: i32, what: SIIGBF) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let hbm = factory.GetImage(SIZE { cx: px, cy: px }, what)?;
        // The bytes exactly as the shell made them.
        let bmp = wic.CreateBitmapFromHBITMAP(hbm, HPALETTE::default(), WICBitmapUsePremultipliedAlpha);
        let _ = DeleteObject(hbm.into());
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(&bmp?, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let (w, h, buf) = pixels_of(&conv.cast()?)?;
        Ok((w, h, premultiplied(buf)))
    }
}

fn pixels_of(src: &IWICBitmapSource) -> Result<(u32, u32, Vec<u8>)> {
    let (mut w, mut h) = (0u32, 0u32);
    unsafe {
        src.GetSize(&mut w, &mut h)?;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        src.CopyPixels(std::ptr::null(), w * 4, &mut buf)?;
        Ok((w, h, buf))
    }
}
