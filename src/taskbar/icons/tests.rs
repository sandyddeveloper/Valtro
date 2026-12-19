//! Tests for taskbar app icons, premultiplication, outline distance, and caching.

use super::wic::{premultiplied, resized, shape_distance};
use super::window::looks_alike;
use super::*;
use windows::Win32::Graphics::Imaging::WICBitmapInterpolationModeHighQualityCubic;
use windows::Win32::Graphics::Imaging::GUID_WICPixelFormat32bppPBGRA;

/// A 32-bit top-down BMP of premultiplied BGRA pixels, to look at.
fn save_bmp(path: &std::path::Path, w: u32, h: u32, px: &[u8]) {
    let mut f = Vec::new();
    let size = 54 + px.len() as u32;
    f.extend(b"BM");
    f.extend(size.to_le_bytes());
    f.extend([0u8; 4]);
    f.extend(54u32.to_le_bytes());
    f.extend(40u32.to_le_bytes());
    f.extend((w as i32).to_le_bytes());
    f.extend((-(h as i32)).to_le_bytes());
    f.extend(1u16.to_le_bytes());
    f.extend(32u16.to_le_bytes());
    f.extend([0u8; 24]);
    // On white, so it reads as on screen.
    f.extend(px.chunks_exact(4).flat_map(|p| {
        let on_white = |c: u8| (c as u32 + 255 - p[3] as u32).min(255) as u8;
        [on_white(p[0]), on_white(p[1]), on_white(p[2]), 255]
    }));
    std::fs::write(path, f).unwrap();
}

/// Every pin's and open window's icon at the dock's size and at the
/// size it zooms to on hover: the zoom must be the same drawing.
#[test]
#[ignore]
fn audit_icon_sizes_match() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".tmp").join("icons");
    let _ = std::fs::create_dir_all(&out);
    let mut sources: Vec<String> = crate::taskbar::pins::import_windows_pins();
    for w in crate::taskbar::winwatch::enum_tasks() {
        if !sources.contains(&w.exe) {
            sources.push(w.exe.clone());
        }
    }
    let wic: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap() };
    for src in &sources {
        let name: String = src.rsplit(['\\', '!']).next().unwrap_or_default().chars().filter(|c| c.is_alphanumeric()).collect();
        let (Ok(small), Ok(large)) = (icon_pixels(src, 24), icon_pixels(src, 48)) else {
            println!("?? {src}: no icon");
            continue;
        };
        save_bmp(&out.join(format!("{name}_24.bmp")), small.0, small.1, &small.2);
        save_bmp(&out.join(format!("{name}_48.bmp")), large.0, large.1, &large.2);
        let down = unsafe {
            let b = wic.CreateBitmapFromMemory(48, 48, &GUID_WICPixelFormat32bppPBGRA, 48 * 4, &large.2).unwrap();
            let sc = wic.CreateBitmapScaler().unwrap();
            sc.Initialize(&b, 24, 24, WICBitmapInterpolationModeHighQualityCubic).unwrap();
            let mut v = vec![0u8; 24 * 24 * 4];
            sc.CopyPixels(std::ptr::null(), 24 * 4, &mut v).unwrap();
            v
        };
        let diff = small.2.iter().zip(&down).map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs()).sum::<u32>() as f32 / small.2.len() as f32;
        let shape = shape_distance(&small.2, &down);
        let zoom = zoom_pixels(src, 24, 48).unwrap();
        save_bmp(&out.join(format!("{name}_zoom.bmp")), zoom.0, zoom.1, &zoom.2);
        let zoom_down = resized(&wic, zoom, 24).unwrap();
        let after = shape_distance(&small.2, &zoom_down.2);
        println!("{} shape: shipped 48 px {shape:5.1}, zoom {after:5.1} (colour {diff:5.1}) {src}", if after > SAME_SHAPE { "!!" } else { "OK" });
    }
}

#[test]
fn outlines_are_compared_by_their_alpha() {
    let px = |alphas: &[u8]| alphas.iter().flat_map(|a| [9, 9, 9, *a]).collect::<Vec<u8>>();
    assert_eq!(shape_distance(&px(&[255, 0, 255, 0]), &px(&[255, 0, 255, 0])), 0.0);
    assert_eq!(shape_distance(&px(&[255, 0, 255, 0]), &px(&[0, 255, 255, 0])), 127.5);
    assert!(shape_distance(&px(&[200, 0, 0, 0]), &px(&[210, 0, 0, 0])) <= SAME_SHAPE, "a little apart is the same drawing");
}

#[test]
fn a_file_source_names_its_file_and_index() {
    assert_eq!(file_of(&file_icon_source(r"C:\Windows\explorer.exe", -3)), Some((-3, r"C:\Windows\explorer.exe")));
    assert_eq!(file_of(r"C:\x.exe"), None);
    assert_eq!(file_of("iconfile:x|a"), None);
}

#[test]
fn a_window_source_names_its_window() {
    assert_eq!(window_of(&window_source(0x1234)), Some(0x1234));
    // A custom icon's source also says which icon, so a new one is drawn.
    assert_eq!(window_of(&custom_source(0x1234, 0x99)), Some(0x1234));
    assert_ne!(custom_source(0x1234, 0x99), custom_source(0x1234, 0x98));
    assert_eq!(window_of(r"C:\x.exe"), None);
    assert_eq!(window_of("window:x"), None);
}

#[test]
fn the_same_icon_at_another_size_looks_alike_and_another_does_not() {
    let white = [255u8; 64];
    let near: Vec<u8> = white.iter().map(|v| v - 10).collect();
    let black = [0u8; 64];
    assert!(looks_alike(&white, &white));
    assert!(looks_alike(&white, &near), "resampled: a little off");
    assert!(!looks_alike(&white, &black), "another picture");
    assert!(!looks_alike(&white, &white[..32]), "another size");
    assert!(!looks_alike(&[], &[]), "nothing to compare");
}

#[test]
fn a_program_with_no_icon_inside_is_told_apart() {
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    assert!(has_icon(&format!(r"{sys}\explorer.exe")));
    assert!(!has_icon(&format!(r"{sys}\System32\kernel32.dll")));
    assert!(has_icon(""), "unknown: left to the shell");
}

#[test]
fn a_missing_window_icon_is_asked_again_for_a_while() {
    assert!(retry_due(0, Duration::from_millis(WINDOW_RETRY_MS)));
    assert!(!retry_due(0, Duration::from_millis(WINDOW_RETRY_MS - 1)));
    assert!(!retry_due(WINDOW_TRIES, Duration::from_secs(60)), "then it gives up");
}

#[test]
fn icons_use_the_stock_size_nearest_their_slot() {
    // A 20 DIP slot: 20 px at 100%, 24 px (not 25) at 125%, 32 at 150%.
    assert_eq!((native_icon_px(20.0, 1.0), native_icon_px(20.0, 1.25), native_icon_px(20.0, 1.5)), (20, 24, 32));
    assert_eq!((native_icon_px(20.0, 2.0), native_icon_px(16.0, 1.25)), (40, 20));
}

/// Live check (run with --ignored): icons come back exactly the size
/// asked for, after our downscale.
#[test]
#[ignore]
fn live_pin_icons_are_the_slot_size() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    for e in crate::taskbar::pins::import_windows_pins() {
        let (w, h, px) = icon_pixels(&e, 24).expect("icon");
        assert_eq!((w, h, px.len()), (24, 24, 24 * 24 * 4));
    }
}

/// Live check (run with --ignored): how many open windows count as
/// showing an icon of their own (#63). Prints counts only.
#[test]
#[ignore]
fn live_custom_window_icons_are_rare() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let all = crate::taskbar::winwatch::enum_tasks();
    let named = |w: &&crate::taskbar::tasks::TaskWindow| w.aumid.as_deref().is_some_and(|a| !crate::taskbar::tasks::is_web_app(a));
    let looked: Vec<_> = all.iter().filter(|w| has_icon(&w.exe) && !named(w)).collect();
    let custom = looked.iter().filter(|w| custom_window_icon(w.hwnd, &w.exe).is_some()).count();
    let web = looked.iter().filter(|w| w.aumid.as_deref().is_some_and(|a| a.contains("_crx_"))).count();
    println!("windows {} looked at {} custom {} web apps {}", all.len(), looked.len(), custom, web);
}

#[test]
fn icons_with_plain_alpha_get_soft_edges() {
    // White at half strength, beside a solid red pixel.
    let straight = vec![255, 255, 255, 128, 0, 0, 255, 255];
    assert_eq!(premultiplied(straight), vec![128, 128, 128, 128, 0, 0, 255, 255]);
    // Already multiplied: left alone.
    let done = vec![128, 128, 128, 128, 0, 0, 255, 255];
    assert_eq!(premultiplied(done.clone()), done);
    // No alpha at all: a solid picture.
    assert_eq!(premultiplied(vec![9, 8, 7, 0, 0, 0, 0, 0]), vec![9, 8, 7, 255, 0, 0, 0, 255]);
    // An empty picture stays empty.
    assert_eq!(premultiplied(vec![0; 8]), vec![0; 8]);
}

/// Live check (run with --ignored): no pin's icon has a pixel brighter
/// than its alpha (those show as a hard, jagged outline).
#[test]
#[ignore]
fn live_pin_icons_have_soft_edges() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    for (i, e) in crate::taskbar::pins::import_windows_pins().iter().enumerate() {
        let (_, _, b) = icon_pixels(e, 24).expect("icon");
        let over = b.chunks_exact(4).filter(|p| p[0].max(p[1]).max(p[2]) > p[3]).count();
        assert_eq!(over, 0, "pin {i}");
    }
}

/// Live check on this PC (run with --ignored): how many of the pins'
/// icons load, and how colourful they are. Counts only.
#[test]
#[ignore]
fn live_pin_icons_load() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let pins = crate::taskbar::pins::import_windows_pins();
    for (i, e) in pins.iter().enumerate() {
        match icon_pixels(e, 30) {
            Ok((w, h, px)) => {
                let opaque = px.chunks_exact(4).filter(|p| p[3] > 0x80).count();
                let grey = px.chunks_exact(4).filter(|p| p[3] > 0x80 && p[0].abs_diff(p[1]) < 12 && p[1].abs_diff(p[2]) < 12).count();
                println!("pin {i}: {w}x{h}, opaque {opaque}, grey {grey}");
            }
            Err(err) => println!("pin {i}: failed {:?}", err.code()),
        }
    }
}
