use windows::Win32::Foundation::HWND;

use super::Note;
use super::panel::NotesPanel;
use crate::clipboard::panel::now_unix_ms;
use crate::kept;
use crate::panels::{Panel, PanelId};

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
    n.store.notes.iter().map(Note::title).collect()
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
fn deleting_asks_first_and_opens_the_next() {
    let mut n = panel("notes-delete");
    write(&mut n, "a");
    n.new_note();
    write(&mut n, "b");
    n.delete();
    assert_eq!(n.store.notes.len(), 2);
    n.delete();
    assert_eq!((titles(&n), n.text.text()), (vec!["a"], "a"));
    n.delete();
    n.delete();
    assert_eq!((n.store.notes.len(), n.text.text()), (1, ""));
    std::fs::remove_file(kept::test_file("notes-delete")).unwrap();
}

#[test]
fn pin_toggle_pins_single_note_and_unpins_cleanly() {
    let mut n = panel("notes-pin");
    write(&mut n, "OTP: 482910\nvalid 5m");
    n.store.toggle_pin_open();
    assert_eq!(n.pinned_note().map(|(s, _)| s), Some("OTP: 482910".into()));
    n.store.unpin_all();
    assert_eq!(n.pinned_note(), None);
    let _ = std::fs::remove_file(kept::test_file("notes-pin"));
}

#[test]
#[ignore = "a picture for the README"]
fn picture_notes() {
    let ago = |text: &str, m: i64| Note { text: text.into(), at_ms: now_unix_ms() - m * 60_000, pinned: false };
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
