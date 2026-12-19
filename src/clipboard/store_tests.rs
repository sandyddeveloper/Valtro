use super::*;

fn text(id: u64, s: &str) -> ClipItem {
    ClipItem { id, kind: classify_text(s), text: Some(s.into()), files: vec![], image_file: None, pinned: false, at_ms: id as i64, private: false, app: None }
}

fn image(id: u64, file: &str) -> ClipItem {
    ClipItem { id, kind: ClipKind::Image, text: None, files: vec![], image_file: Some(file.into()), pinned: false, at_ms: id as i64, private: false, app: None }
}

fn secret(id: u64, s: &str) -> ClipItem {
    ClipItem { private: true, ..text(id, s) }
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("np-clip-{name}-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&d);
    d
}

#[test]
fn private_text_is_never_saved_as_plain_text() {
    let d = temp_dir("private");
    let path = d.join("clipboard.json");
    let mut s = ClipStore::new(10);
    s.add(secret(1, "hunter2-secret"));
    s.save(&path).unwrap();
    let raw = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
    assert!(!raw.contains("hunter2"), "{raw}");
    let back = ClipStore::load(&path, 10);
    assert_eq!(back.items[0].text.as_deref(), Some("hunter2-secret"));
    assert!(back.items[0].private);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn search_never_matches_private_text() {
    let mut s = ClipStore::new(10);
    s.add(secret(1, "hunter2"));
    assert!(s.search("hunter", None).is_empty());
    assert_eq!(s.search("", None).len(), 1, "still listed");
}

#[test]
fn total_text_is_capped_oldest_unpinned_first() {
    let mut s = ClipStore::new(100);
    let big = "a".repeat(MAX_TEXT_BYTES);
    let n = (MAX_TOTAL_TEXT_BYTES / MAX_TEXT_BYTES) + 3;
    s.add(text(0, &format!("pinned{big}")));
    s.pin(0, true);
    for i in 1..=n {
        s.add(text(i as u64, &format!("{i}{big}")));
    }
    let total: usize = s.items.iter().filter_map(|i| i.text.as_ref()).map(|t| t.len()).sum();
    assert!(total <= MAX_TOTAL_TEXT_BYTES + MAX_TEXT_BYTES + 8, "{total}");
    assert!(s.items.iter().any(|i| i.id == 0), "pinned kept");
    assert!(!s.items.iter().any(|i| i.id == 1), "oldest unpinned dropped");
    assert!(s.items.iter().any(|i| i.id == n as u64), "newest kept");
}

#[test]
fn lowering_the_cap_prunes_and_returns_images() {
    let mut s = ClipStore::new(5);
    s.add(image(1, "a.png"));
    s.add(text(2, "b"));
    s.add(text(3, "c"));
    assert_eq!(s.set_max(2), vec!["a.png".to_string()]);
    assert_eq!(s.items.len(), 2);
}

#[test]
fn add_dedupes_against_newest() {
    let mut s = ClipStore::new(10);
    s.add(text(1, "a"));
    s.add(text(2, "b"));
    s.add(text(3, "b"));
    assert_eq!(s.items.len(), 2);
    assert_eq!(s.items[0].text.as_deref(), Some("b"));
    assert_eq!(s.items[0].at_ms, 3, "bumped to the newest time");
    s.add(text(4, "a"));
    assert_eq!(s.items.len(), 3, "only the newest item is compared");
}

#[test]
fn prune_keeps_pinned_and_caps_unpinned_at_max() {
    let mut s = ClipStore::new(3);
    s.add(text(1, "one"));
    s.pin(1, true);
    for (i, t) in ["two", "three", "four", "five"].iter().enumerate() {
        s.add(text(i as u64 + 2, t));
    }
    assert_eq!(s.items.len(), 4);
    assert!(s.items.iter().any(|i| i.id == 1 && i.pinned));
    assert!(!s.items.iter().any(|i| i.id == 2), "oldest unpinned pruned");
}

#[test]
fn pruned_images_are_returned_for_deletion() {
    let mut s = ClipStore::new(1);
    s.add(image(1, "a.png"));
    assert_eq!(s.add(text(2, "x")), vec!["a.png".to_string()]);
}

#[test]
fn remove_and_clear_return_image_files() {
    let mut s = ClipStore::new(10);
    s.add(image(1, "a.png"));
    s.add(image(2, "b.png"));
    s.add(text(3, "keep"));
    s.pin(3, true);
    assert_eq!(s.remove(1), Some("a.png".into()));
    assert_eq!(s.clear_unpinned(), vec!["b.png".to_string()]);
    assert_eq!(s.items.len(), 1);
}

#[test]
fn classify_link_vs_text() {
    assert_eq!(classify_text("https://x.y/z"), ClipKind::Link);
    assert_eq!(classify_text("  http://x.y  "), ClipKind::Link);
    assert_eq!(classify_text("see https://x.y"), ClipKind::Text);
    assert_eq!(classify_text("ftp://x.y"), ClipKind::Text);
}

#[test]
fn rejects_text_over_1mib() {
    assert!(accept_text("hi"));
    assert!(!accept_text(""));
    assert!(!accept_text(" \n\t "));
    assert!(!accept_text(&"a".repeat(MAX_TEXT_BYTES + 1)));
    assert!(accept_text(&"a".repeat(MAX_TEXT_BYTES)));
}

#[test]
fn search_is_case_insensitive_and_filters_tab() {
    let mut s = ClipStore::new(10);
    s.add(text(1, "Hello World"));
    s.add(text(2, "https://hello.example"));
    s.add(ClipItem { id: 3, kind: ClipKind::Files, text: None, files: vec![r"C:\x\HELLO.txt".into()], image_file: None, pinned: false, at_ms: 3, private: false, app: None });
    assert_eq!(s.search("hello", None).len(), 3);
    let links = s.search("HELLO", Some(ClipKind::Link));
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].id, 2);
    assert_eq!(s.search("", Some(ClipKind::Text)).len(), 1);
}

#[test]
fn prune_images_removes_oldest_unpinned_until_under_cap() {
    let sizes = vec![
        ("old.png".to_string(), 50, false, 1),
        ("pinned.png".to_string(), 50, true, 0),
        ("mid.png".to_string(), 50, false, 2),
        ("new.png".to_string(), 50, false, 3),
    ];
    assert_eq!(prune_images(&sizes, 120), vec!["old.png".to_string(), "mid.png".to_string()]);
    assert!(prune_images(&sizes, 500).is_empty());
}

#[test]
fn save_is_atomic_temp_then_rename() {
    let d = temp_dir("save");
    let path = d.join("clipboard.json");
    let mut s = ClipStore::new(10);
    s.add(text(1, "a"));
    s.add(image(2, "b.png"));
    s.save(&path).unwrap();
    assert!(!d.join("clipboard.json.tmp").exists());
    let back = ClipStore::load(&path, 10);
    assert_eq!(back.items, s.items);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn corrupt_file_loads_empty() {
    let d = temp_dir("corrupt");
    let path = d.join("clipboard.json");
    std::fs::write(&path, "{not json").unwrap();
    assert!(ClipStore::load(&path, 10).items.is_empty());
    assert!(ClipStore::load(&d.join("missing.json"), 10).items.is_empty());
    let _ = std::fs::remove_dir_all(&d);
}
