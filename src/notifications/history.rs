//! Persistent notification history (`notif_history.json`) with dedup, pruning, and clear.

use std::path::PathBuf;

use super::store::NotifItem;
use crate::{kept, log};

/// Stores past notifications newest-first so auto-dismissed or cleared banners stay readable.
#[derive(Default)]
pub struct HistoryStore {
    pub items: Vec<NotifItem>,
    pub file: Option<PathBuf>,
}

impl HistoryStore {
    pub fn load(&mut self, file: PathBuf) {
        self.items = kept::load(&file);
        self.items.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then(b.id.cmp(&a.id)));
        self.file = Some(file);
    }

    pub fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Err(e) = kept::save(file, &self.items) {
            log::debug(&format!("saving notification history failed: {e}"));
        }
    }

    /// Inserts a notification if not already recorded, prunes to `max_items`, and persists.
    pub fn record(&mut self, item: NotifItem, max_items: usize) -> bool {
        let dup = self.items.iter().any(|x| {
            (x.id == item.id && (x.at_ms - item.at_ms).abs() < 10_000)
                || (x.app == item.app && x.title == item.title && x.body == item.body && (x.at_ms - item.at_ms).abs() < 5_000)
        });
        if dup {
            return false;
        }
        self.items.insert(0, item);
        self.items.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then(b.id.cmp(&a.id)));
        self.items.truncate(max_items.max(1));
        self.save();
        true
    }

    pub fn remove(&mut self, id: u32, at_ms: i64) {
        let before = self.items.len();
        self.items.retain(|i| !(i.id == id && i.at_ms == at_ms));
        if self.items.len() != before {
            self.save();
        }
    }

    pub fn clear(&mut self) {
        if self.items.is_empty() {
            return;
        }
        self.items.clear();
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: u32, app: &str, title: &str, at_ms: i64) -> NotifItem {
        NotifItem { id, aumid: format!("{app}.id"), app: app.into(), title: title.into(), body: "Body".into(), at_ms, ..Default::default() }
    }

    #[test]
    fn records_dedups_prunes_and_persists() {
        let file = kept::test_file("notif-history");
        let _ = std::fs::remove_file(&file);
        let mut h = HistoryStore::default();
        h.load(file.clone());
        assert!(h.record(sample(1, "Chrome", "Auto Punch-Out", 1000), 2));
        assert!(!h.record(sample(1, "Chrome", "Auto Punch-Out", 1500), 2));
        assert!(h.record(sample(2, "Mail", "Invoice", 2000), 2));
        assert!(h.record(sample(3, "Teams", "Standup", 3000), 2));
        assert_eq!(h.items.iter().map(|i| i.id).collect::<Vec<_>>(), [3, 2]);

        let mut h2 = HistoryStore::default();
        h2.load(file.clone());
        assert_eq!(h2.items.len(), 2);
        h2.remove(3, 3000);
        assert_eq!(h2.items.len(), 1);
        h2.clear();
        assert!(h2.items.is_empty());
        let _ = std::fs::remove_file(file);
    }
}
