use windows::Win32::Foundation::HWND;

use super::desktop_draw::{MODAL_H, MODAL_W, draw_modal};
use super::panel::NotesPanel;
use super::store::NoteFilter;
use super::{Note, NoteColor};
use crate::clipboard::panel::now_unix_ms;
use crate::config::{Config, Theme};
use crate::kept;
use crate::layout::RectF;
use crate::panels::{Panel, PanelId};
use crate::ui::field::Field;
use crate::ui::textbox::TextBox;

fn panel(name: &str) -> NotesPanel {
    let mut n = NotesPanel::new();
    n.load(kept::test_file(name));
    n
}

fn write(n: &mut NotesPanel, s: &str) {
    s.chars().for_each(|c| n.text.on_char(c, HWND::default()));
    n.written();
}

fn titles(n: &NotesPanel) -> Vec<&str> {
    n.store.filtered_indices("").into_iter().map(|i| n.store.notes[i].title()).collect()
}

#[test]
fn what_is_written_is_there_again_next_time() {
    let mut n = panel("notes-again");
    write(&mut n, "Milk");
    n.new_note();
    write(&mut n, "Call\nthe bank");
    drop(n);
    let n = panel("notes-again");
    assert_eq!(titles(&n).len(), 2);
    assert!(titles(&n).contains(&"Call") && titles(&n).contains(&"Milk"));
    std::fs::remove_file(kept::test_file("notes-again")).unwrap();
}

#[test]
fn new_ones_dont_pile_up_while_blank() {
    let mut n = panel("notes-blank");
    n.new_note();
    n.new_note();
    assert_eq!(n.store.notes.len(), 1);
    write(&mut n, "a");
    n.new_note();
    assert_eq!((n.store.notes.len(), n.store.open), (2, 0));
    n.store.dirty = false;
}

#[test]
fn deleting_moves_to_trash_and_restores_cleanly() {
    let mut n = panel("notes-delete");
    write(&mut n, "a");
    n.new_note();
    write(&mut n, "b");
    n.delete();
    assert_eq!(titles(&n).len(), 2);
    n.delete();
    assert_eq!((titles(&n), n.text.text()), (vec!["a"], "a"));
    // Trash has "b", which can be restored.
    n.store.filter = NoteFilter::Trash;
    let trashed_i = n.store.filtered_indices("")[0];
    n.open_note(trashed_i);
    let restored = n.store.restore_open().unwrap();
    assert_eq!(restored, "b");
    n.store.filter = NoteFilter::All;
    assert_eq!(titles(&n).len(), 2);
    std::fs::remove_file(kept::test_file("notes-delete")).unwrap();
}

#[test]
fn pin_toggle_and_folder_color_render_desktop_modal() {
    let mut n = panel("notes-pin");
    write(&mut n, "OTP: 482910\nvalid 5m #auth");
    n.store.set_open_folder("Work");
    n.store.set_open_color(NoteColor::Sky);
    n.store.toggle_pin_open();
    assert_eq!(n.pinned_note().map(|(s, _)| s), Some("OTP: 482910".into()));

    let theme = Theme::default();
    let spec = Config::default().taskbar.style.spec();
    let mut ed = TextBox::default();
    let search = Field::default();
    crate::ui::painter::shot::take("notes_desktop_modal", MODAL_W as u32, MODAL_H as u32, |p| {
        let out = draw_modal(p, RectF { x: 0.0, y: 0.0, w: MODAL_W, h: MODAL_H }, &theme, spec, 20.0, &n.store, &search, None, &mut ed, 0.0, 0, 0, None);
        assert!(!out.hits.is_empty());
    });

    n.store.unpin_all();
    assert_eq!(n.pinned_note(), None);
    let _ = std::fs::remove_file(kept::test_file("notes-pin"));
}

#[test]
#[ignore = "a picture for the README"]
fn picture_notes() {
    let ago = |text: &str, m: i64| Note { text: text.into(), at_ms: now_unix_ms() - m * 60_000, folder: "General".into(), ..Note::default() };
    let mut n = NotesPanel::new();
    n.store.notes = vec![
        ago("Trip to the hills\n\nTickets: coach B, seats 14 and 15\nTake: torch, rain jacket, charger\n\nAsk Mira about the guest house", 2),
        ago("Shopping", 90),
        ago("Books to read", 60 * 26),
        ago("Wi-Fi at the café is slow before noon", 60 * 50),
    ];
    n.open_note(0);
    crate::ui::painter::shot::tab(PanelId::Notes, |p, area, hits| n.draw(p, area, hits));
}
