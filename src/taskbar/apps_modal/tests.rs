//! Layout, hit-testing, and scroll bounds tests for `apps_modal`.

use std::path::PathBuf;

use super::items::DesktopEntry;
use super::render::{MODAL_SIZE, ModalHit, VERTICAL_SIZE, build_hits, window_size};
use crate::config::AppsLayout;

fn sample_entries(dirs: usize, files: usize) -> Vec<DesktopEntry> {
    let mut v = Vec::new();
    for i in 0..dirs {
        v.push(DesktopEntry { name: format!("Folder {i}"), path: PathBuf::from(format!("C:\\Desktop\\Folder{i}")), is_dir: true, modified_ms: 0 });
    }
    for i in 0..files {
        v.push(DesktopEntry { name: format!("App {i}"), path: PathBuf::from(format!("C:\\Desktop\\App{i}.lnk")), is_dir: false, modified_ms: 0 });
    }
    v
}

#[test]
fn modal_and_vertical_layouts_produce_header_and_visible_entry_hits() {
    let items = sample_entries(3, 8);
    let refs: Vec<&DesktopEntry> = items.iter().collect();
    for layout in [AppsLayout::Modal, AppsLayout::Vertical] {
        let size = window_size(layout);
        let (hits, _) = build_hits(size, layout, true, true, &refs, 0.0);
        assert!(hits.iter().any(|(_, h)| *h == ModalHit::Back));
        assert!(hits.iter().any(|(_, h)| *h == ModalHit::ClearSearch));
        assert!(hits.iter().any(|(_, h)| *h == ModalHit::ToggleLayout));
        assert!(hits.iter().any(|(_, h)| *h == ModalHit::ToggleClean));
        assert!(hits.iter().any(|(_, h)| *h == ModalHit::Entry(0)));
        assert!(hits.iter().any(|(_, h)| *h == ModalHit::Entry(3)));
    }
    assert!(MODAL_SIZE.0 > VERTICAL_SIZE.0 && VERTICAL_SIZE.1 > MODAL_SIZE.1);
}

#[test]
fn large_desktop_list_produces_positive_scroll_range() {
    let items = sample_entries(4, 25);
    let refs: Vec<&DesktopEntry> = items.iter().collect();
    let (_, max_modal) = build_hits(MODAL_SIZE, AppsLayout::Modal, false, false, &refs, 0.0);
    let (_, max_vert) = build_hits(VERTICAL_SIZE, AppsLayout::Vertical, false, false, &refs, 0.0);
    assert!(max_modal > 0.0 && max_vert > max_modal);
}
