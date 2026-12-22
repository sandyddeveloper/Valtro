//! Encapsulated persistence, rich mutations, and filtering for `TodoPanel`.

use std::path::PathBuf;

use super::{MOST, Priority, RepeatRule, SubTask, Todo, ordered, overdue, parse_rich, remind};
use crate::calendar::dates::Day;
use crate::calendar::words::DAY_MIN;
use crate::clipboard::panel::now_unix_ms;
use crate::{kept, log};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TodoFilter {
    #[default]
    All,
    Today,
    Overdue,
    High,
    Tag(String),
}

#[derive(Default)]
pub(crate) struct TodoStore {
    pub items: Vec<Todo>,
    pub file: Option<PathBuf>,
    pub show_done: bool,
    pub filter: TodoFilter,
    pub expanded_id: Option<u64>,
    pub renaming_id: Option<u64>,
}

impl TodoStore {
    pub fn load(&mut self, file: PathBuf) {
        let mut items = kept::load::<Vec<Todo>>(&file);
        Self::assign_missing_ids(&mut items);
        self.items = ordered(&items);
        self.file = Some(file);
    }

    fn assign_missing_ids(items: &mut [Todo]) {
        let mut next_id = items.iter().map(|t| t.id).max().unwrap_or(0).max(1);
        for t in items.iter_mut() {
            if t.id == 0 {
                t.id = next_id;
                next_id += 1;
            }
        }
    }

    fn next_id(&self) -> u64 {
        let base = (now_unix_ms() as u64).max(1);
        self.items.iter().map(|t| t.id + 1).max().unwrap_or(base).max(base)
    }

    fn save_ordered(&mut self) {
        Self::assign_missing_ids(&mut self.items);
        self.items = ordered(&self.items);
        let Some(file) = &self.file else { return };
        if let Err(e) = kept::save(file, &self.items) {
            log::debug(&format!("keeping the tasks failed: {e}"));
        }
        remind::wake();
    }

    pub fn add_rich(&mut self, text: &str, now: i64, pin_paper: bool) -> Option<u64> {
        let parsed = parse_rich(text, now).filter(|_| self.items.len() < MOST)?;
        let added_ms = (now_unix_ms() as u64).max(self.items.iter().map(|t| t.added_ms + 1).max().unwrap_or(0));
        let id = self.next_id();
        self.items.push(Todo {
            id,
            text: parsed.text,
            due: parsed.due,
            done: false,
            added_ms,
            priority: parsed.priority,
            tags: parsed.tags,
            repeat: parsed.repeat,
            subtasks: Vec::new(),
            pinned_paper: pin_paper,
            reminded_at: None,
        });
        self.save_ordered();
        Some(id)
    }

    pub fn add(&mut self, text: &str, now: i64) -> bool {
        self.add_rich(text, now, false).is_some()
    }

    pub fn idx_by_id(&self, id: u64) -> Option<usize> {
        self.items.iter().position(|t| t.id == id)
    }

    pub fn toggle_by_id(&mut self, id: u64, now: i64) -> Option<bool> {
        let i = self.idx_by_id(id)?;
        let next_done = !self.items[i].done;
        let spawn = if next_done && self.items[i].repeat != RepeatRule::None && self.items.len() < MOST {
            let cur = &self.items[i];
            let next_due = cur.due.and_then(|d| cur.repeat.advance(d, now));
            next_due.map(|d| Todo {
                id: self.next_id(),
                text: cur.text.clone(),
                due: Some(d),
                done: false,
                added_ms: now_unix_ms() as u64,
                priority: cur.priority,
                tags: cur.tags.clone(),
                repeat: cur.repeat,
                subtasks: cur.subtasks.iter().map(|s| SubTask { text: s.text.clone(), done: false }).collect(),
                pinned_paper: cur.pinned_paper,
                reminded_at: None,
            })
        } else {
            None
        };
        let t = &mut self.items[i];
        t.done = next_done;
        if next_done {
            t.pinned_paper = false;
            for s in &mut t.subtasks { s.done = true; }
        }
        if let Some(child) = spawn {
            self.items.push(child);
        }
        self.save_ordered();
        Some(next_done)
    }

    pub fn toggle(&mut self, i: usize) {
        if let Some(id) = self.items.get(i).map(|t| t.id) {
            let _ = self.toggle_by_id(id, crate::calendar::remind::now());
        }
    }

    pub fn remove(&mut self, i: usize) {
        if let Some(id) = self.items.get(i).map(|t| t.id) {
            self.remove_by_id(id);
        }
    }

    pub fn remove_by_id(&mut self, id: u64) {
        if let Some(i) = self.idx_by_id(id) {
            self.items.remove(i);
            if self.expanded_id == Some(id) { self.expanded_id = None; }
            if self.renaming_id == Some(id) { self.renaming_id = None; }
            self.save_ordered();
        }
    }

    pub fn rename(&mut self, id: u64, text: &str) {
        let clean = text.trim();
        if clean.is_empty() { return; }
        if let Some(i) = self.idx_by_id(id) {
            self.items[i].text = clean.into();
            self.save_ordered();
        }
    }

    pub fn cycle_priority(&mut self, id: u64) {
        if let Some(i) = self.idx_by_id(id) {
            self.items[i].priority = self.items[i].priority.next();
            self.save_ordered();
        }
    }

    pub fn cycle_repeat(&mut self, id: u64, now: i64) {
        if let Some(i) = self.idx_by_id(id) {
            let next = self.items[i].repeat.next();
            self.items[i].repeat = next;
            if next != RepeatRule::None && self.items[i].due.is_none() {
                let d = Day::from_number(now.div_euclid(DAY_MIN)).number() * DAY_MIN + 9 * 60;
                self.items[i].due = if d > now { Some(d) } else { next.advance(d, now) };
                self.items[i].reminded_at = None;
            }
            self.save_ordered();
        }
    }

    pub fn set_due(&mut self, id: u64, due: Option<i64>) {
        if let Some(i) = self.idx_by_id(id) {
            self.items[i].due = due;
            self.items[i].reminded_at = None;
            self.save_ordered();
        }
    }

    pub fn toggle_pin_paper(&mut self, id: u64) {
        if let Some(i) = self.idx_by_id(id) {
            self.items[i].pinned_paper = !self.items[i].pinned_paper;
            self.save_ordered();
        }
    }

    pub fn add_subtask(&mut self, id: u64, text: &str) {
        let clean = text.trim();
        if clean.is_empty() { return; }
        if let Some(i) = self.idx_by_id(id) && self.items[i].subtasks.len() < 12 {
            self.items[i].subtasks.push(SubTask { text: clean.into(), done: false });
            self.save_ordered();
        }
    }

    pub fn toggle_subtask(&mut self, id: u64, sub: usize) {
        if let Some(i) = self.idx_by_id(id) && let Some(s) = self.items[i].subtasks.get_mut(sub) {
            s.done = !s.done;
            self.save_ordered();
        }
    }

    pub fn clear_done(&mut self) {
        self.items.retain(|t| !t.done);
        self.show_done = false;
        self.save_ordered();
    }

    pub fn open_count(&self) -> usize {
        self.items.iter().filter(|t| !t.done).count()
    }

    pub fn overdue_count(&self, now: i64) -> usize {
        self.items.iter().filter(|t| overdue(t, now)).count()
    }

    pub fn all_tags(&self) -> Vec<String> {
        let mut out = Vec::new();
        for t in &self.items {
            for tag in &t.tags {
                if !out.contains(tag) && out.len() < 6 { out.push(tag.clone()); }
            }
        }
        out
    }

    pub fn visible_indices(&self, now: i64, query: &str) -> Vec<usize> {
        let today = now.div_euclid(DAY_MIN);
        let q = query.trim().to_ascii_lowercase();
        self.items.iter().enumerate().filter(|(_, t)| {
            let f_ok = match &self.filter {
                TodoFilter::All => true,
                TodoFilter::Today => t.due.is_some_and(|d| d.div_euclid(DAY_MIN) == today),
                TodoFilter::Overdue => overdue(t, now),
                TodoFilter::High => t.priority == Priority::High && !t.done,
                TodoFilter::Tag(tg) => t.tags.iter().any(|x| x == tg),
            };
            let q_ok = q.is_empty()
                || t.text.to_ascii_lowercase().contains(&q)
                || t.tags.iter().any(|tg| tg.contains(&q));
            f_ok && q_ok
        }).map(|(i, _)| i).collect()
    }
}
