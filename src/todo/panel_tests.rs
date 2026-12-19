use super::panel::TodoPanel;
use super::{MOST, Todo, ordered};
use crate::calendar::remind;
use crate::calendar::words::DAY_MIN;
use crate::clipboard::panel::now_unix_ms;
use crate::kept;
use crate::panels::{Panel, PanelId};

const NOW: i64 = 20_794 * DAY_MIN + 14 * 60 + 5;

fn panel(name: &str) -> TodoPanel {
    let mut t = TodoPanel::new();
    t.store.load(kept::test_file(name));
    t
}

fn texts(t: &TodoPanel) -> Vec<(&str, bool)> {
    t.store.items.iter().map(|i| (i.text.as_str(), i.done)).collect()
}

#[test]
fn what_is_added_is_there_next_time() {
    let mut t = panel("todo-again");
    assert!(t.store.add("buy milk", NOW));
    assert!(t.store.add("pay rent friday", NOW));
    assert!(!t.store.add("   ", NOW));
    drop(t);
    let t = panel("todo-again");
    assert_eq!(texts(&t), [("Pay rent", false), ("buy milk", false)]);
    std::fs::remove_file(kept::test_file("todo-again")).unwrap();
}

#[test]
fn ticking_moves_a_task_to_done_and_back() {
    let mut t = panel("todo-tick");
    t.store.add("a", NOW);
    t.store.add("b", NOW);
    t.store.toggle(0);
    assert_eq!(texts(&t), [("a", false), ("b", true)]);
    t.store.toggle(1);
    assert_eq!(texts(&t), [("b", false), ("a", false)]);
    t.store.toggle(9);
    assert_eq!(t.store.items.len(), 2);
    std::fs::remove_file(kept::test_file("todo-tick")).unwrap();
}

#[test]
fn clearing_removes_only_done_tasks() {
    let mut t = panel("todo-clear");
    for s in ["a", "b", "c"] {
        t.store.add(s, NOW);
    }
    t.store.toggle(0);
    t.store.toggle(0);
    t.store.clear_done();
    assert_eq!(texts(&t), [("a", false)]);
    t.store.remove(0);
    t.store.remove(0);
    assert!(t.store.items.is_empty());
    std::fs::remove_file(kept::test_file("todo-clear")).unwrap();
}

#[test]
fn no_more_than_the_most_are_taken() {
    let mut t = TodoPanel::new();
    t.store.items = (0..MOST).map(|i| Todo { text: i.to_string(), due: None, done: false, added_ms: 0 }).collect();
    assert!(!t.store.add("one too many", NOW));
}

#[test]
#[ignore = "a picture for the README"]
fn picture_todo() {
    let now = remind::now();
    let mut t = TodoPanel::new();
    let ms = now_unix_ms() as u64;
    t.store.items = ordered(&[
        Todo { text: "Pay rent".into(), due: Some(now + 3 * DAY_MIN), done: false, added_ms: ms },
        Todo { text: "Call the dentist".into(), due: Some(now - 60), done: false, added_ms: ms },
        Todo { text: "Buy a birthday present for Mira".into(), due: None, done: false, added_ms: ms },
        Todo { text: "Water the plants".into(), due: None, done: true, added_ms: ms },
        Todo { text: "Send the report".into(), due: None, done: true, added_ms: ms },
    ]);
    crate::ui::painter::shot::tab(PanelId::Todo, |p, area, hits| t.draw(p, area, hits));
}
