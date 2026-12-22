//! Yearly repeating personal Festivals & Birthdays stored in
//! `data/custom_days.json` via `crate::kept`.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use super::dates::Day;
use crate::config::data_dir;
use crate::{kept, log};

/// Kind of yearly repeating custom day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CustomKind {
    Festival,
    Birthday,
}

/// A user-defined festival or birthday that repeats every year on `(month, day)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomDay {
    pub id: u64,
    /// 1..=12
    pub month: u8,
    /// 1..=31
    pub day: u8,
    pub label: String,
    pub kind: CustomKind,
}

struct Store {
    list: Vec<CustomDay>,
    file: Option<PathBuf>,
}

impl Store {
    fn load(file: PathBuf) -> Self {
        let list = kept::load::<Vec<CustomDay>>(&file);
        Self { list, file: Some(file) }
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Err(e) = kept::save(file, &self.list) {
            log::debug(&format!("saving custom days failed: {e}"));
        }
    }

    fn next_id(&self) -> u64 {
        self.list.iter().map(|c| c.id).max().unwrap_or(0) + 1
    }

    fn on(&self, day: Day) -> Vec<CustomDay> {
        self.list.iter().filter(|c| c.month == day.month && c.day == day.day).cloned().collect()
    }

    fn all(&self) -> Vec<CustomDay> {
        self.list.clone()
    }

    fn add(&mut self, month: u8, day: u8, label: &str, kind: CustomKind) -> Option<CustomDay> {
        let label = label.trim();
        if label.is_empty() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let item = CustomDay { id: self.next_id(), month, day, label: label.to_string(), kind };
        self.list.push(item.clone());
        self.list.sort_by_key(|c| (c.month, c.day, c.id));
        self.save();
        Some(item)
    }

    fn remove(&mut self, id: u64) -> bool {
        let Some(pos) = self.list.iter().position(|c| c.id == id) else {
            return false;
        };
        self.list.remove(pos);
        self.save();
        true
    }
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

fn store() -> std::sync::MutexGuard<'static, Store> {
    STORE
        .get_or_init(|| Mutex::new(Store::load(data_dir().join("custom_days.json"))))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Returns all custom days repeating on `day` (matched by month and day across years).
pub fn on(day: Day) -> Vec<CustomDay> {
    store().on(day)
}

/// Returns all stored custom days.
#[allow(dead_code)]
pub fn all() -> Vec<CustomDay> {
    store().all()
}

/// Adds a yearly repeating festival or birthday and persists it to disk.
pub fn add(month: u8, day: u8, label: &str, kind: CustomKind) -> Option<CustomDay> {
    store().add(month, day, label, kind)
}

/// Removes a custom day by its unique `id` and persists the change.
pub fn remove(id: u64) -> bool {
    store().remove(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_days_add_repeat_across_years_and_remove() {
        let file = kept::test_file("custom_days");
        let _ = std::fs::remove_file(&file);
        let mut s = Store::load(file.clone());

        assert!(s.add(12, 22, "   ", CustomKind::Festival).is_none());
        assert!(s.add(13, 1, "Bad", CustomKind::Birthday).is_none());

        let f = s.add(10, 20, "Diwali", CustomKind::Festival).unwrap();
        let b = s.add(12, 22, "Aarav", CustomKind::Birthday).unwrap();
        assert_ne!(f.id, b.id);
        assert_eq!(s.all().len(), 2);

        // Repeats across arbitrary years.
        assert_eq!(s.on(Day { year: 2026, month: 12, day: 22 }), vec![b.clone()]);
        assert_eq!(s.on(Day { year: 2035, month: 12, day: 22 }), vec![b.clone()]);
        assert_eq!(s.on(Day { year: 2028, month: 10, day: 20 }), vec![f.clone()]);
        assert!(s.on(Day { year: 2026, month: 12, day: 23 }).is_empty());

        // Reloads from disk cleanly.
        let reloaded = Store::load(file.clone());
        assert_eq!(reloaded.all(), vec![f.clone(), b.clone()]);

        assert!(s.remove(b.id));
        assert!(!s.remove(b.id));
        assert_eq!(s.all(), vec![f]);
        let _ = std::fs::remove_file(&file);
    }
}
