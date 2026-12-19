//! Unit tests for multiline text editing, undo grouping, and UTF-16 indexing.

use super::*;

fn typed(s: &str) -> Text {
    let mut t = Text::default();
    s.chars().for_each(|c| t.type_char(c));
    t
}

#[test]
fn typing_goes_in_at_the_caret_and_over_a_selection() {
    let mut t = typed("helo");
    t.left(false, false);
    t.type_char('l');
    assert_eq!(t.as_str(), "hello");
    t.go_to(0, false);
    t.go_to(4, true);
    assert_eq!(t.selected(), "hell");
    t.type_char('J');
    assert_eq!((t.as_str(), t.caret()), ("Jo", 1));
}

#[test]
fn deleting_takes_whole_characters_and_words() {
    let mut t = typed("চা 👍");
    t.backspace(false);
    assert_eq!(t.as_str(), "চা ");
    t.backspace(true);
    assert_eq!(t.as_str(), "");
    t.backspace(false);
    let mut t = Text::new("one two  three");
    t.backspace(true);
    assert_eq!(t.as_str(), "one two  ");
    t.go_to(0, false);
    t.delete(false);
    t.delete(true);
    assert_eq!(t.as_str(), " two  ");
}

#[test]
fn the_arrows_leave_a_selection_on_their_side() {
    let mut t = Text::new("abcd");
    t.go_to(1, false);
    t.go_to(3, true);
    t.left(false, false);
    assert_eq!(t.caret(), 1);
    t.go_to(3, true);
    t.right(false, false);
    assert_eq!((t.caret(), t.selection().is_empty()), (3, true));
    t.right(false, true);
    t.right(false, true);
    assert_eq!(t.selected(), "d");
}

#[test]
fn undo_takes_back_a_word_at_a_time() {
    let mut t = typed("milk and");
    assert!(t.undo());
    assert_eq!(t.as_str(), "milk ");
    t.select_all();
    t.backspace(false);
    assert!(t.undo());
    assert_eq!(t.as_str(), "milk ");
    while t.undo() {}
    assert_eq!(t.as_str(), "");
}

#[test]
fn pasted_text_is_cleaned_and_kept_within_the_limit() {
    let mut t = Text::default();
    t.insert("a\r\nb\u{0}\tc\rd");
    assert_eq!(t.as_str(), "a\nb\tc\nd");
    t.insert(&"é".repeat(MAX_TEXT));
    assert_eq!(t.as_str().chars().count(), MAX_TEXT);
    t.type_char('x');
    assert_eq!(t.as_str().chars().count(), MAX_TEXT);
    t.select_all();
    t.insert("x");
    assert_eq!(t.as_str(), "x");
}

#[test]
fn places_are_the_same_in_windows_counting() {
    let s = "a👍চb";
    for (i, _) in s.char_indices().chain([(s.len(), ' ')]) {
        assert_eq!(from_utf16(s, to_utf16(s, i)), i);
    }
    assert_eq!(to_utf16(s, 5), 3);
    let mut t = Text::new(s);
    t.go_to(3, false);
    assert_eq!(t.caret(), 1);
}

#[test]
fn empty_or_filtered_clipboard_data_does_not_cut_the_selection() {
    let mut t = Text::new("tea 🍵");
    t.select_all();
    for s in ["", "\u{0}\u{7}\u{1b}"] {
        t.insert(s);
        assert_eq!(t.selected(), "tea 🍵");
        assert!(!t.undo());
    }
}

#[test]
fn a_full_note_does_not_collect_empty_undo_steps() {
    let mut t = Text::default();
    t.insert(&"字".repeat(MAX_TEXT));
    t.type_char(' ');
    t.insert("more");
    assert!(t.undo());
    assert_eq!(t.as_str(), "");
    assert!(!t.undo());
}

#[test]
fn short_replacements_can_recover_a_long_note_without_losing_other_text() {
    let mut t = Text::new(&"a".repeat(MAX_TEXT + 1));
    t.go_to(0, false);
    t.go_to(1, true);
    t.insert("b");
    assert_eq!(t.selected(), "a");
    t.go_to(2, true);
    t.insert("b");
    assert!(t.as_str().starts_with("ba"));
    assert_eq!(t.as_str().len(), MAX_TEXT);
}

#[test]
fn partial_and_stale_byte_offsets_snap_to_a_character_boundary() {
    let s = "é🚲x";
    assert_eq!(to_utf16(s, 1), 0);
    assert_eq!(to_utf16(s, 4), 1);
    assert_eq!(to_utf16(s, usize::MAX), 4);
}

#[test]
fn reverse_selection_deletes_only_the_selected_characters() {
    for backwards in [true, false] {
        let mut t = Text::new("Aé🚲B");
        t.go_to("Aé🚲".len(), false);
        t.left(false, true);
        t.left(false, true);
        assert_eq!(t.selected(), "é🚲");
        if backwards { t.backspace(true) } else { t.delete(true) }
        assert_eq!((t.as_str(), t.caret()), ("AB", 1));
        assert!(t.undo());
        assert_eq!((t.as_str(), t.caret()), ("Aé🚲B", 1));
    }
}

#[test]
fn the_undo_limit_discards_only_the_oldest_complete_steps() {
    let mut t = typed("first");
    for _ in 0..MAX_UNDO {
        t.insert("🔖");
    }
    for _ in 0..MAX_UNDO {
        assert!(t.undo());
    }
    assert_eq!(t.as_str(), "first");
    assert!(!t.undo());
}
