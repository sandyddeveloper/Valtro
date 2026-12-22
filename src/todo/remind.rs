//! Exact-minute Todo reminder daemon backed by `data\todos.json`.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::{Todo, ordered};
use crate::calendar::remind;
use crate::calendar::words::DAY_MIN;
use crate::clipboard::panel::now_unix_ms;
use crate::config::data_dir;
use crate::events::{AppEvent, EventSender};
use crate::{kept, log, net};

static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WAKE_SEQ: AtomicU64 = AtomicU64::new(0);
const SLICE_MS: u64 = 500;

/// Starts the background Todo due-time watcher (single thread that wakes immediately on edits).
pub fn start(tx: EventSender) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        wake();
        return;
    }
    let file = data_dir().join("todos.json");
    net::spawn("todo-remind", move || {
        loop {
            let cur_seq = WAKE_SEQ.load(Ordering::Relaxed);
            let items = kept::load::<Vec<Todo>>(&file);
            let now = remind::now();
            let wait_ms = match earliest_pending(&items) {
                Some(next_due) if next_due <= now => {
                    let _ = tx.send(AppEvent::TodoReminderDue);
                    15_000
                }
                Some(next_due) => ((next_due - now) * 60_000).clamp(1_000, 15_000) as u64,
                None => 15_000,
            };
            let steps = (wait_ms / SLICE_MS).max(1);
            for _ in 0..steps {
                if WAKE_SEQ.load(Ordering::Relaxed) != cur_seq { break; }
                std::thread::sleep(Duration::from_millis(SLICE_MS));
            }
        }
    });
}

/// Wakes the background reminder watcher so newly added/edited due times arm immediately.
pub fn wake() {
    let _ = WAKE_SEQ.fetch_add(1, Ordering::Relaxed);
}

pub fn earliest_pending(items: &[Todo]) -> Option<i64> {
    items.iter().filter(|t| !t.done && t.reminded_at.is_none()).filter_map(|t| t.due).min()
}

/// Marks newly due open tasks in `file` as reminded and returns `(id, text, when_label)` to show.
pub fn take_due_from(file: &Path, now: i64) -> Vec<(u64, String, String)> {
    let mut items = kept::load::<Vec<Todo>>(file);
    let mut due = Vec::new();
    let mut dirty = false;
    for t in &mut items {
        if !t.done && t.reminded_at.is_none() && let Some(at) = t.due && at <= now {
            t.reminded_at = Some(now);
            dirty = true;
            let when = remind::when_text(at, now);
            due.push((t.id, t.text.clone(), when));
        }
    }
    if dirty {
        let ordered_items = ordered(&items);
        if let Err(e) = kept::save(file, &ordered_items) {
            log::debug(&format!("saving todo reminder mark failed: {e}"));
        }
    }
    due
}

/// Handles `Mark Done` / `Snooze` / `Dismiss` from a Todo reminder popup directly on `todos.json`.
pub fn snooze_matching(file: &Path, what: &str, minutes: i64, now: i64) -> bool {
    let mut items = kept::load::<Vec<Todo>>(file);
    let mut hit = false;
    for t in &mut items {
        if !t.done && t.text == what {
            t.due = Some(now + minutes.max(1));
            t.reminded_at = None;
            hit = true;
        }
    }
    if hit {
        let ordered_items = ordered(&items);
        let _ = kept::save(file, &ordered_items);
    }
    hit
}

/// Computes quick-reminder due minutes (`+15m`, `+1h`, `Tomorrow 9am`).
pub fn quick_due(preset: u8, now: i64) -> i64 {
    match preset {
        0 => now + 15,
        1 => now + 60,
        _ => (now.div_euclid(DAY_MIN) + 1) * DAY_MIN + 9 * 60,
    }
}

/// Updates sticky paper desktop state right from background/startup without holding panel lock.
pub fn any_pinned_paper() -> bool {
    let items = kept::load::<Vec<Todo>>(&data_dir().join("todos.json"));
    let _ = now_unix_ms();
    items.iter().any(|t| !t.done && t.pinned_paper)
}
