use super::panel::TodoPanel;
use super::sticky_draw::draw_sticky_paper;
use super::store::TodoFilter;
use super::{MOST, Priority, RepeatRule, Todo, ordered};
use crate::calendar::remind;
use crate::calendar::words::DAY_MIN;
use crate::clipboard::panel::now_unix_ms;
use crate::kept;
use crate::layout::RectF;
use crate::panels::{Panel, PanelId};
use crate::todo::remind::{quick_due, take_due_from};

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
    for s in ["a", "b", "c"] { t.store.add(s, NOW); }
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
    t.store.items = (0..MOST).map(|i| Todo { text: i.to_string(), ..Todo::default() }).collect();
    assert!(!t.store.add("one too many", NOW));
}

#[test]
fn subtasks_priority_tags_repeat_and_due_reminders_work() {
    let mut t = panel("todo-adv");
    let id = t.store.add_rich("ship build !high #dev daily", NOW, true).unwrap();
    t.store.add_subtask(id, "Run tests");
    t.store.toggle_subtask(id, 0);
    assert_eq!(t.store.items[0].priority, Priority::High);
    assert_eq!(t.store.items[0].tags, ["dev"]);
    assert_eq!(t.store.items[0].repeat, RepeatRule::Daily);
    assert!(t.store.items[0].subtasks[0].done);
    assert!(t.store.items[0].pinned_paper);

    t.store.filter = TodoFilter::High;
    assert_eq!(t.store.visible_indices(NOW, "ship").len(), 1);
    t.store.set_due(id, Some(quick_due(0, NOW)));
    let due = take_due_from(&kept::test_file("todo-adv"), quick_due(0, NOW));
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].1, "ship build");

    // Completing recurring task spawns next occurrence cleanly.
    t.store.load(kept::test_file("todo-adv"));
    assert_eq!(t.store.toggle_by_id(id, NOW), Some(true));
    assert_eq!(t.store.open_count(), 1);
    std::fs::remove_file(kept::test_file("todo-adv")).unwrap();
}

#[test]
fn sticky_paper_and_trophy_celebration_render_cleanly() {
    let items = vec![Todo { id: 1, text: "Finish plan".into(), due: Some(NOW + 15), pinned_paper: true, priority: Priority::High, ..Todo::default() }];
    crate::ui::painter::shot::take("todo_sticky_paper", 276, 170, |p| {
        let mut hits = Vec::new();
        let l = draw_sticky_paper(p, RectF { x: 0.0, y: 0.0, w: 276.0, h: 170.0 }, &items, NOW, None, &mut hits);
        assert!(!l.is_empty());
    });
    crate::ui::painter::shot::take("todo_sticky_trophy", 276, 198, |p| {
        let mut hits = Vec::new();
        let _ = draw_sticky_paper(p, RectF { x: 0.0, y: 0.0, w: 276.0, h: 198.0 }, &items, NOW, Some(("Finish plan", 0.5)), &mut hits);
    });
}

#[test]
#[ignore = "a picture for the README"]
fn picture_todo() {
    let now = remind::now();
    let mut t = TodoPanel::new();
    let ms = now_unix_ms() as u64;
    t.store.items = ordered(&[
        Todo { id: 1, text: "Pay rent".into(), due: Some(now + 3 * DAY_MIN), added_ms: ms, ..Todo::default() },
        Todo { id: 2, text: "Call the dentist".into(), due: Some(now - 60), added_ms: ms, priority: Priority::High, ..Todo::default() },
        Todo { id: 3, text: "Buy a birthday present for Mira".into(), added_ms: ms, ..Todo::default() },
        Todo { id: 4, text: "Water the plants".into(), done: true, added_ms: ms, ..Todo::default() },
    ]);
    crate::ui::painter::shot::tab(PanelId::Todo, |p, area, hits| t.draw(p, area, hits));
}
