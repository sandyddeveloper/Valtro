//! WIC image decoding, D2D bitmap uploading, icon extraction, and album-art accent sampling.

#[cfg(test)]
#[path = "image_tests.rs"]
mod tests;

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Direct2D::Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, ID2D1Bitmap1,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::StructuredStorage::PROPBAG2;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
use windows::core::Result;

use crate::config::Rgba;
use crate::render::device::RenderDevice;

const MIN_SATURATION: f32 = 0.18;
const ACCENT_MIN_S: f32 = 0.55;
const ACCENT_MIN_V: f32 = 0.92;
const JPEG_QUALITY: f32 = 0.93;

/// Decoded artwork GPU bitmap alongside its extracted dominant accent color.
pub struct Art {
    pub bitmap: ID2D1Bitmap1,
    pub accent: Option<Rgba>,
}

/// Encapsulates color space conversions, WIC image decoding/cropping, and D2D uploads.
pub struct ImageCodec;

impl ImageCodec {
    pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            60.0 * (((g - b) / d).rem_euclid(6.0))
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        (h, if max == 0.0 { 0.0 } else { d / max }, max)
    }

    pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
        let c = v * s;
        let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
        let m = v - c;
        let (r, g, b) = match h as u32 {
            0..=59 => (c, x, 0.0),
            60..=119 => (x, c, 0.0),
            120..=179 => (0.0, c, x),
            180..=239 => (0.0, x, c),
            240..=299 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        (r + m, g + m, b + m)
    }

    /// Computes a vivid accent color from premultiplied BGRA pixels, or `None` if grayscale.
    pub fn accent_from_pixels(bgra: &[u8]) -> Option<Rgba> {
        let (mut sr, mut sg, mut sb, mut sw, mut sat_sum, mut n) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
        for px in bgra.chunks_exact(4) {
            let (b, g, r) = (px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0);
            let (_, s, v) = Self::rgb_to_hsv(r, g, b);
            let w = s * s * v;
            sr += r * w;
            sg += g * w;
            sb += b * w;
            sw += w;
            sat_sum += s;
            n += 1.0;
        }
        if n == 0.0 || sw == 0.0 || sat_sum / n < MIN_SATURATION {
            return None;
        }
        let (h, s, v) = Self::rgb_to_hsv(sr / sw, sg / sw, sb / sw);
        let (r, g, b) = Self::hsv_to_rgb(h, s.max(ACCENT_MIN_S), v.max(ACCENT_MIN_V));
        let to8 = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        Some(Rgba(to8(r), to8(g), to8(b), 0xFF))
    }

    pub fn decode_art(dev: &RenderDevice, bytes: &[u8], max_px: u32) -> Result<Art> {
        let (w, h, px) = Self::decode_pixels(bytes, max_px)?;
        Ok(Art { bitmap: upload_pbgra(dev, w, h, &px)?, accent: Self::accent_from_pixels(&px) })
    }

    pub fn decode_pixels(bytes: &[u8], max_px: u32) -> Result<(u32, u32, Vec<u8>)> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = wic.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
            let frame = decoder.GetFrame(0)?;
            let (mut w, mut h) = (0u32, 0u32);
            frame.GetSize(&mut w, &mut h)?;
            let scale = (max_px as f32 / w.max(h).max(1) as f32).min(1.0);
            let (tw, th) = (((w as f32 * scale) as u32).max(1), ((h as f32 * scale) as u32).max(1));
            let scaler = wic.CreateBitmapScaler()?;
            scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)?;
            let conv = wic.CreateFormatConverter()?;
            conv.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
            let stride = tw * 4;
            let mut px = vec![0u8; (stride * th) as usize];
            conv.CopyPixels(std::ptr::null(), stride, &mut px)?;
            Ok((tw, th, px))
        }
    }

    pub(crate) fn middle((w, h): (u32, u32), to: (u32, u32)) -> (u32, u32, u32, u32) {
        let (tw, th) = (u64::from(to.0.max(1)), u64::from(to.1.max(1)));
        let fit_w = (u64::from(h) * tw / th).clamp(1, u64::from(w.max(1))) as u32;
        let fit_h = (u64::from(w) * th / tw).clamp(1, u64::from(h.max(1))) as u32;
        ((w - fit_w.min(w)) / 2, (h - fit_h.min(h)) / 2, fit_w, fit_h)
    }

    pub(crate) fn output_size(cropped: (u32, u32), screen: (u32, u32), max_out: Option<(u32, u32)>) -> (u32, u32) {
        let Some((mw, mh)) = max_out else { return screen };
        if cropped.0 <= screen.0 && cropped.1 <= screen.1 {
            return screen;
        }
        if cropped.0 <= mw && cropped.1 <= mh {
            return cropped;
        }
        let s = (mw as f64 / cropped.0.max(1) as f64).min(mh as f64 / cropped.1.max(1) as f64);
        (((cropped.0 as f64 * s).round() as u32).max(1), ((cropped.1 as f64 * s).round() as u32).max(1))
    }

    pub fn save_cut(bytes: &[u8], to: (u32, u32), file: &std::path::Path) -> Result<()> {
        Self::save_cut_max(bytes, to, None, file)
    }

    pub fn save_cut_max(bytes: &[u8], screen: (u32, u32), max_out: Option<(u32, u32)>, file: &std::path::Path) -> Result<()> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = wic.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
            let frame = decoder.GetFrame(0)?;
            let (mut w, mut h) = (0u32, 0u32);
            frame.GetSize(&mut w, &mut h)?;
            let (x, y, cw, ch) = Self::middle((w, h), screen);
            let to = Self::output_size((cw, ch), screen, max_out);
            let cut = wic.CreateBitmapClipper()?;
            cut.Initialize(&frame, &WICRect { X: x as i32, Y: y as i32, Width: cw as i32, Height: ch as i32 })?;
            let conv = wic.CreateFormatConverter()?;
            conv.Initialize(&cut, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
            let scaler = wic.CreateBitmapScaler()?;
            scaler.Initialize(&conv, to.0, to.1, WICBitmapInterpolationModeFant)?;

            let out = wic.CreateStream()?;
            out.InitializeFromFilename(&windows::core::HSTRING::from(file), GENERIC_WRITE.0)?;
            let encoder = wic.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
            encoder.Initialize(&out, WICBitmapEncoderNoCache)?;
            let (mut page, mut options) = (None, None);
            encoder.CreateNewFrame(&mut page, &mut options)?;
            let page = page.ok_or_else(windows::core::Error::from_thread)?;
            if let Some(o) = &options {
                let mut name: Vec<u16> = windows::core::w!("ImageQuality").as_wide().iter().copied().chain([0]).collect();
                let quality = PROPBAG2 { pstrName: windows::core::PWSTR(name.as_mut_ptr()), ..Default::default() };
                o.Write(1, &quality, &VARIANT::from(JPEG_QUALITY))?;
            }
            page.Initialize(options.as_ref())?;
            page.SetSize(to.0, to.1)?;
            page.SetPixelFormat(&mut GUID_WICPixelFormat24bppBGR.clone())?;
            page.WriteSource(&scaler, std::ptr::null())?;
            page.Commit()?;
            encoder.Commit()
        }
    }

    pub fn exe_icon(dev: &RenderDevice, path: &str) -> Result<ID2D1Bitmap1> {
        unsafe {
            let mut info = SHFILEINFOW::default();
            let wide = windows::core::HSTRING::from(path);
            let ok = SHGetFileInfoW(&wide, FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
            if ok == 0 || info.hIcon.is_invalid() {
                return Err(windows::core::Error::from_thread());
            }
            let result = icon_bitmap(dev, info.hIcon, u32::MAX);
            let _ = DestroyIcon(info.hIcon);
            result
        }
    }

    pub fn icon_bitmap(dev: &RenderDevice, icon: HICON, max_px: u32) -> Result<ID2D1Bitmap1> {
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let src = wic.CreateBitmapFromHICON(icon)?;
            let (mut w, mut h) = (0u32, 0u32);
            src.GetSize(&mut w, &mut h)?;
            let conv = wic.CreateFormatConverter()?;
            conv.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
            if w.max(h) <= max_px {
                let mut px = vec![0u8; (w * h * 4) as usize];
                conv.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
                return upload_pbgra(dev, w, h, &px);
            }
            let (sw, sh) = ((w * max_px / w.max(h)).max(1), (h * max_px / w.max(h)).max(1));
            let scaler = wic.CreateBitmapScaler()?;
            scaler.Initialize(&conv, sw, sh, WICBitmapInterpolationModeHighQualityCubic)?;
            let mut px = vec![0u8; (sw * sh * 4) as usize];
            scaler.CopyPixels(std::ptr::null(), sw * 4, &mut px)?;
            upload_pbgra(dev, sw, sh, &px)
        }
    }
}

pub(crate) fn upload_pbgra(dev: &RenderDevice, w: u32, h: u32, px: &[u8]) -> Result<ID2D1Bitmap1> {
    unsafe {
        let ctx = dev.d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        ctx.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as *const _), w * 4, &props)
    }
}

pub fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) { ImageCodec::rgb_to_hsv(r, g, b) }
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) { ImageCodec::hsv_to_rgb(h, s, v) }
pub fn accent_from_pixels(bgra: &[u8]) -> Option<Rgba> { ImageCodec::accent_from_pixels(bgra) }
pub fn decode_art(dev: &RenderDevice, bytes: &[u8], max_px: u32) -> Result<Art> { ImageCodec::decode_art(dev, bytes, max_px) }
pub fn decode_pixels(bytes: &[u8], max_px: u32) -> Result<(u32, u32, Vec<u8>)> { ImageCodec::decode_pixels(bytes, max_px) }
pub fn save_cut(bytes: &[u8], to: (u32, u32), file: &std::path::Path) -> Result<()> { ImageCodec::save_cut(bytes, to, file) }
pub fn save_cut_max(bytes: &[u8], screen: (u32, u32), max_out: Option<(u32, u32)>, file: &std::path::Path) -> Result<()> { ImageCodec::save_cut_max(bytes, screen, max_out, file) }
pub fn exe_icon(dev: &RenderDevice, path: &str) -> Result<ID2D1Bitmap1> { ImageCodec::exe_icon(dev, path) }
pub fn icon_bitmap(dev: &RenderDevice, icon: HICON, max_px: u32) -> Result<ID2D1Bitmap1> { ImageCodec::icon_bitmap(dev, icon, max_px) }
