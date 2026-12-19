use super::*;

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

#[test]
fn copies_from_skipped_apps_and_pictures_screenshot_tools_saved_are_not_kept() {
    let skip = ["chat.exe".to_string()];
    assert!(!keep_copy(Some("chat.exe"), false, &skip));
    assert!(keep_copy(Some("notepad.exe"), false, &skip));
    assert!(!keep_copy(Some("snippingtool.exe"), true, &skip));
    assert!(!keep_copy(Some("screenclippinghost.exe"), true, &skip));
    assert!(keep_copy(Some("snippingtool.exe"), false, &skip));
    assert!(keep_copy(None, true, &skip));
}

#[test]
fn pastes_only_into_a_real_app_window() {
    assert!(should_paste(true, Some("Chrome_WidgetWin_1"), false));
    assert!(should_paste(true, Some("Notepad"), false));
    assert!(!should_paste(false, Some("Notepad"), false), "turned off");
    assert!(!should_paste(true, Some("Notepad"), true), "our own window");
    assert!(!should_paste(true, None, false), "nothing focused");
    for shell in ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        assert!(!should_paste(true, Some(shell), false), "{shell}");
    }
}

#[test]
fn private_copies_are_kept_marked_or_skipped_by_setting() {
    let ex = |n: &str| vec![n.to_string()];
    assert_eq!(capture_decision(false, &ex("PNG"), None, true), Some(false));
    assert_eq!(capture_decision(true, &[], None, true), None, "paused");
    assert_eq!(capture_decision(false, &ex(INTERNAL_FORMAT), None, true), None, "our own copy back");
    let pm = ex("ExcludeClipboardContentFromMonitorProcessing");
    assert_eq!(capture_decision(false, &pm, None, true), Some(true), "password: kept, marked private");
    assert_eq!(capture_decision(false, &pm, None, false), None, "password: skipped when turned off");
    assert_eq!(capture_decision(false, &ex("Clipboard Viewer Ignore"), None, true), Some(true));
    assert_eq!(capture_decision(false, &[], Some(0), true), Some(true));
    assert_eq!(capture_decision(false, &[], Some(0), false), None);
    assert_eq!(capture_decision(false, &[], Some(1), false), Some(false));
}

#[test]
fn dropfiles_lists_wide_paths_double_terminated() {
    let b = dropfiles_bytes(&["C:/a".into(), "D:/bc".into()]);
    assert_eq!(le32(&b, 0), 20, "pFiles offset = header size");
    assert_eq!(le32(&b, 16), 1, "fWide");
    let wide: Vec<u16> = b[20..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let expect: Vec<u16> = "C:/a\0D:/bc\0\0".encode_utf16().collect();
    assert_eq!(wide, expect);
}

#[test]
fn dib_is_bottom_up_with_a_v3_header() {
    let px = [0, 0, 255, 255, 255, 0, 0, 255];
    let d = dib_from_bgra(1, 2, &px);
    assert_eq!(le32(&d, 0), 40);
    assert_eq!(le32(&d, 4), 1);
    assert_eq!(le32(&d, 8), 2, "positive height = bottom-up");
    assert_eq!(u16::from_le_bytes([d[14], d[15]]), 32);
    assert_eq!(&d[40..44], &[255, 0, 0, 255], "first row stored is the bottom (blue)");
    assert_eq!(&d[44..48], &[0, 0, 255, 255]);
}

#[test]
fn bmp_header_points_past_the_palette() {
    let d = dib_from_bgra(1, 1, &[1, 2, 3, 4]);
    let bmp = bmp_from_dib(&d).unwrap();
    assert_eq!(&bmp[0..2], b"BM");
    assert_eq!(le32(&bmp, 2) as usize, bmp.len());
    assert_eq!(le32(&bmp, 10), 14 + 40, "pixels right after the header (32-bit, no palette)");
    assert!(bmp_from_dib(&[0; 10]).is_none(), "too short");
}
