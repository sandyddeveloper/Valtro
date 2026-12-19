use super::render::{CLEAR_CONFIRM_MS, clamp_scroll, clear_confirmed, link_host, now_unix_ms, relative_time};
use super::*;
use crate::clipboard::store::ClipKind;

#[test]
fn relative_times_read_naturally() {
    let now = 10_000_000;
    assert_eq!(relative_time(now, now - 5_000), "now");
    assert_eq!(relative_time(now, now - 3 * 60_000), "3m");
    assert_eq!(relative_time(now, now - 5 * 3_600_000), "5h");
    assert_eq!(relative_time(now + 3 * 86_400_000, now), "3d");
    assert_eq!(relative_time(now, now + 1_000), "now", "clock skew");
}

#[test]
fn scroll_stays_within_the_strip() {
    assert_eq!(clamp_scroll(-50.0, 5, 100.0, 10.0, 300.0), 0.0);
    assert_eq!(clamp_scroll(1000.0, 5, 100.0, 10.0, 300.0), 240.0);
    assert_eq!(clamp_scroll(100.0, 5, 100.0, 10.0, 300.0), 100.0);
    assert_eq!(clamp_scroll(100.0, 2, 100.0, 10.0, 300.0), 0.0, "fits: no scroll");
}

#[test]
fn clear_needs_a_second_click_soon_after_the_first() {
    assert!(!clear_confirmed(None, 5_000));
    assert!(clear_confirmed(Some(5_000), 6_000));
    assert!(!clear_confirmed(Some(5_000), 5_000 + CLEAR_CONFIRM_MS + 1));
}

#[test]
fn link_host_strips_scheme_path_and_www() {
    assert_eq!(link_host("https://www.example.com/a/b?c"), "example.com");
    assert_eq!(link_host("http://x.y:8080"), "x.y:8080");
    assert_eq!(link_host("https://sub.site.io"), "sub.site.io");
}

#[test]
#[ignore = "a picture for the README"]
fn picture_clipboard() {
    use crate::ui::painter::shot;
    let now = now_unix_ms();
    let item = |id: u64, kind, text: &str, ago: i64, pinned| ClipItem {
        id,
        kind,
        text: Some(text.into()),
        files: Vec::new(),
        image_file: None,
        pinned,
        at_ms: now - ago * 60_000,
        private: false,
        app: None,
    };
    let mut c = ClipPanel::new();
    c.store = ClipStore::new(50);
    c.store.items = vec![
        item(1, ClipKind::Text, "Bread, olive oil, tomatoes and two lemons for Friday", 1, false),
        ClipItem { text: None, image_file: Some("x".into()), ..item(2, ClipKind::Image, "", 6, false) },
        item(3, ClipKind::Link, "https://github.com/sandyddeveloper/Valtro", 14, true),
        ClipItem { text: None, files: vec!["D:\\Trip\\Plan.pdf".into()], ..item(4, ClipKind::Files, "", 50, false) },
        item(5, ClipKind::Text, "The train leaves at 9:42 from platform 3", 200, false),
    ];
    shot::tab(PanelId::Clipboard, |p, area, hits| {
        c.thumbs.insert(2, shot::landscape(p, 320, 200, 1));
        c.draw(p, area, hits);
    });
}
