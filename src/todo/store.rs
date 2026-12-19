//! Encapsulated persistence and list operations for `TodoPanel`.

use std::path::PathBuf;

use super::{MOST, Todo, ordered, parse};
use crate::clipboard::panel::now_unix_ms;
use crate::{kept, log};

#[derive(Default)]
pub(super) struct TodoStore {
    pub items: Vec<Todo>,
    pub file: Option<PathBuf>,
    pub show_done: bool,
}

impl TodoStore {
    pub fn load(&mut self, file: PathBuf) {
        self.items = ordered(&kept::load::<Vec<Todo>>(&file));
        self.file = Some(file);
    }

    fn save_ordered(&mut self) {
        self.items = ordered(&self.items);
        let Some(file) = &self.file else { return };
        if let Err(e) = kept::save(file, &self.items) {
            log::debug(&format!("keeping the tasks failed: {e}"));
        }
    }

    pub fn add(&mut self, text: &str, now: i64) -> bool {
        let Some((text, due)) = parse(text, now).filter(|_| self.items.len() < MOST) else { return false };
        let added_ms = (now_unix_ms() as u64).max(self.items.iter().map(|t| t.added_ms + 1).max().unwrap_or(0));
        self.items.push(Todo { text, due, done: false, added_ms });
        self.save_ordered();
        true
    }

    pub fn toggle(&mut self, i: usize) {
        let Some(t) = self.items.get_mut(i) else { return };
        t.done = !t.done;
        self.save_ordered();
    }

    pub fn remove(&mut self, i: usize) {
        if i < self.items.len() {
            self.items.remove(i);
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
}
