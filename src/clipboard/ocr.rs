//! Offline Windows OCR (`Windows.Media.Ocr.OcrEngine`) over BGRA pixels.

use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::Foundation::HWND;

use super::watch::{Payload, write};

/// Runs offline Windows OCR on a `Bgra8` image buffer and returns recognized text.
pub fn recognize_bgra(w: u32, h: u32, bgra: &[u8]) -> Option<String> {
    if w == 0 || h == 0 || bgra.len() < (w * h * 4) as usize {
        return None;
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;
    let buf = CryptographicBuffer::CreateFromByteArray(bgra).ok()?;
    let bmp = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buf,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
        BitmapAlphaMode::Premultiplied,
    )
    .ok()?;
    let res = engine.RecognizeAsync(&bmp).ok()?.join().ok()?;
    let txt = res.Text().ok()?.to_string_lossy();
    let trimmed = txt.trim().to_string();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// Captures the active screen region or full desktop and copies recognized OCR text to Clipboard.
pub fn grab_screen_text(hwnd: HWND) {
    let rect = crate::tools::capture::whole();
    let raw_hwnd = hwnd.0 as usize;
    std::thread::Builder::new()
        .name("clip-ocr".into())
        .spawn(move || {
            if let Ok(shot) = crate::tools::capture::grab(rect)
                && let Some(text) = recognize_bgra(shot.at.width() as u32, shot.at.height() as u32, &shot.px)
            {
                let _ = write(HWND(raw_hwnd as *mut _), Payload::Text(&text));
            }
        })
        .ok();
}
