use std::path::Path;

use windows::Win32::Foundation::RECT;
use windows::core::GUID;

use super::handler::{MOST_RUNNING, Place, Shown, handler_for, runs_apart};

#[test]
fn only_so_many_handlers_run_at_once() {
    let mut taken: Vec<Place> = (0..MOST_RUNNING).filter_map(|_| Place::take()).collect();
    assert_eq!(taken.len(), MOST_RUNNING);
    assert!(Place::take().is_none());
    taken.pop();
    assert!(Place::take().is_some(), "one that ended makes room");
}

#[test]
fn a_handler_windows_does_not_know_is_not_used() {
    assert!(!runs_apart(&GUID::from_u128(0x1234)));
}

#[test]
#[ignore]
fn live_preview_handlers() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let home = std::env::var("USERPROFILE").unwrap();
    let mut seen = std::collections::BTreeMap::new();
    for dir in ["Downloads", "Documents", "Desktop", "Videos", "Music"] {
        let Ok(rd) = std::fs::read_dir(Path::new(&home).join(dir)) else { continue };
        for e in rd.flatten().filter(|e| e.path().is_file()) {
            let p = e.path();
            let Some(ext) = p.extension().map(|x| x.to_string_lossy().to_lowercase()) else { continue };
            seen.entry(ext).or_insert(p);
        }
    }
    let mut broken = Vec::new();
    let only = std::env::var("PREVIEW_ONLY").unwrap_or_default();
    for (ext, p) in seen.iter().filter(|(e, _)| only.is_empty() || only.split(',').any(|o| o == e.as_str())) {
        let path = p.to_string_lossy();
        let Some(clsid) = handler_for(&path) else {
            println!("{ext:>6}  no handler");
            continue;
        };
        let r = RECT { left: 100, top: 100, right: 900, bottom: 700 };
        let shown = Shown::open(clsid, path.to_string(), r);
        let px = drawn(r);
        drop(shown);
        let lit = px.chunks(4).filter(|c| c[0] > 16 || c[1] > 16 || c[2] > 16).count() * 100 / (px.len() / 4).max(1);
        println!("{ext:>6}  {clsid:?}  {lit}% of it drawn");
        if lit == 0 {
            broken.push(ext.clone());
        }
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join(".tmp").join("handlers");
        let _ = std::fs::create_dir_all(&out);
        save_bmp(&out.join(format!("{ext}.bmp")), r.right - r.left, r.bottom - r.top, &px);
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    assert!(broken.is_empty(), "handlers that failed: {broken:?}");
}

fn drawn(r: RECT) -> Vec<u8> {
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage};
    let wait = std::env::var("PREVIEW_WAIT").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(wait);
    while std::time::Instant::now() < until {
        let mut m = MSG::default();
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mut px = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp.into());
        let _ = BitBlt(mem, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY);
        let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        GetDIBits(mem, bmp, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
    }
    px
}

fn save_bmp(path: &Path, w: i32, h: i32, bgra: &[u8]) {
    let mut f = Vec::with_capacity(54 + bgra.len());
    f.extend(b"BM");
    f.extend(((54 + bgra.len()) as u32).to_le_bytes());
    f.extend([0u8; 4]);
    f.extend(54u32.to_le_bytes());
    f.extend(40u32.to_le_bytes());
    f.extend(w.to_le_bytes());
    f.extend((-h).to_le_bytes());
    f.extend(1u16.to_le_bytes());
    f.extend(32u16.to_le_bytes());
    f.extend([0u8; 24]);
    f.extend(bgra);
    let _ = std::fs::write(path, f);
}
