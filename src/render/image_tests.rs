//! Unit tests for WIC image decoding, center cropping, and accent sampling.

use super::*;

fn fill(b: u8, g: u8, r: u8, n: usize) -> Vec<u8> {
    [b, g, r, 255].repeat(n)
}

#[test]
fn vivid_art_gives_a_bright_accent_of_the_same_hue() {
    let c = accent_from_pixels(&fill(20, 20, 160, 64)).expect("red art has an accent");
    assert!(c.0 > 200 && c.1 < 120 && c.2 < 120, "{c:?}");
}

#[test]
fn cutting_keeps_the_middle_in_the_screens_shape() {
    assert_eq!(ImageCodec::middle((3840, 2160), (1920, 1080)), (0, 0, 3840, 2160));
    assert_eq!(ImageCodec::middle((3440, 1440), (1920, 1080)), (440, 0, 2560, 1440));
    assert_eq!(ImageCodec::middle((1920, 1200), (1920, 1080)), (0, 60, 1920, 1080));
    assert_eq!(ImageCodec::middle((1, 1), (1920, 1080)), (0, 0, 1, 1));
    assert_eq!(ImageCodec::output_size((7680, 4320), (1920, 1080), Some((7680, 4320))), (7680, 4320));
    assert_eq!(ImageCodec::output_size((3840, 2160), (1920, 1080), None), (1920, 1080));
}

#[test]
fn a_cut_picture_is_saved_at_the_screens_size() {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let (n, head) = (30u32, 54u32);
    let mut bmp = b"BM".to_vec();
    for v in [head + n * n * 4, 0, head, 40, n, n] {
        bmp.extend(v.to_le_bytes());
    }
    bmp.extend([1, 0, 32, 0]);
    bmp.extend([0u8; 24]);
    bmp.extend(vec![0xFF; (n * n * 4) as usize]);
    let file = std::env::temp_dir().join(format!("valtro-cut-{}.jpg", std::process::id()));
    save_cut(&bmp, (16, 9), &file).expect("saved");
    let got = decode_pixels(&std::fs::read(&file).unwrap(), 100).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!((got.0, got.1), (16, 9));
    assert!(got.2.iter().all(|c| *c > 250));
}

#[test]
fn grey_art_gives_no_accent() {
    assert_eq!(accent_from_pixels(&fill(128, 128, 128, 64)), None);
    assert_eq!(accent_from_pixels(&[]), None);
}

#[test]
fn colourful_pixels_outweigh_a_grey_background() {
    let mut px = fill(200, 200, 200, 90);
    px.extend(fill(220, 60, 10, 30));
    let c = accent_from_pixels(&px).expect("accent");
    assert!(c.2 > c.0, "blue wins: {c:?}");
}
