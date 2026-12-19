//! Clipboard history: newest first, pinned kept, DPAPI-sealed private entries.

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::kept;

pub const MAX_TEXT_BYTES: usize = 1 << 20;
pub const MAX_IMAGE_BYTES: usize = 25 << 20;
pub const MAX_IMAGE_DIR_BYTES: u64 = 200 << 20;
pub const MAX_TOTAL_TEXT_BYTES: usize = 20 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipKind {
    Text,
    Link,
    Image,
    Files,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipItem {
    pub id: u64,
    pub kind: ClipKind,
    pub text: Option<String>,
    pub files: Vec<String>,
    pub image_file: Option<String>,
    pub pinned: bool,
    pub at_ms: i64,
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub app: Option<String>,
}

#[derive(Debug, Default)]
pub struct ClipStore {
    pub items: Vec<ClipItem>,
    max_unpinned: usize,
}

impl ClipStore {
    pub fn new(max_unpinned: usize) -> Self {
        ClipStore { items: Vec::new(), max_unpinned }
    }

    pub fn add(&mut self, item: ClipItem) -> Vec<String> {
        if let Some(top) = self.items.first_mut() {
            if same_content(top, &item) {
                top.at_ms = item.at_ms;
                return Vec::new();
            }
        }
        self.items.insert(0, item);
        self.prune()
    }

    fn prune(&mut self) -> Vec<String> {
        let mut unpinned = 0;
        let mut dropped = Vec::new();
        self.items.retain(|i| {
            if i.pinned {
                return true;
            }
            unpinned += 1;
            if unpinned <= self.max_unpinned {
                return true;
            }
            dropped.extend(i.image_file.clone());
            false
        });
        self.cap_text();
        dropped
    }

    fn cap_text(&mut self) {
        let len = |i: &ClipItem| i.text.as_ref().map_or(0, |t| t.len());
        let mut total: usize = self.items.iter().map(len).sum();
        while total > MAX_TOTAL_TEXT_BYTES {
            let Some(at) = self.items.iter().skip(1).rposition(|i| !i.pinned && len(i) > 0).map(|p| p + 1) else { break };
            total -= len(&self.items[at]);
            self.items.remove(at);
        }
    }

    pub fn set_max(&mut self, max_unpinned: usize) -> Vec<String> {
        self.max_unpinned = max_unpinned;
        self.prune()
    }

    pub fn pin(&mut self, id: u64, on: bool) {
        if let Some(i) = self.items.iter_mut().find(|i| i.id == id) {
            i.pinned = on;
        }
    }

    pub fn remove(&mut self, id: u64) -> Option<String> {
        let at = self.items.iter().position(|i| i.id == id)?;
        self.items.remove(at).image_file
    }

    pub fn clear_unpinned(&mut self) -> Vec<String> {
        let mut dropped = Vec::new();
        self.items.retain(|i| {
            if !i.pinned {
                dropped.extend(i.image_file.clone());
            }
            i.pinned
        });
        dropped
    }

    pub fn search(&self, q: &str, tab: Option<ClipKind>) -> Vec<&ClipItem> {
        let q = q.trim().to_lowercase();
        self.items
            .iter()
            .filter(|i| tab.is_none_or(|t| i.kind == t))
            .filter(|i| {
                q.is_empty()
                    || !i.private && i.text.as_ref().is_some_and(|t| t.to_lowercase().contains(&q))
                    || i.files.iter().any(|f| f.to_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let items: Vec<ClipItem> = self
            .items
            .iter()
            .map(|i| match (&i.text, i.private) {
                (Some(t), true) => ClipItem { text: super::secret::seal(t), ..i.clone() },
                _ => i.clone(),
            })
            .collect();
        let json = serde_json::to_vec(&items).map_err(io::Error::other)?;
        kept::write(path, json)
    }

    pub fn load(path: &Path, max: usize) -> ClipStore {
        let items = kept::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<ClipItem>>(&b).ok())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|i| match (&i.text, i.private) {
                (Some(t), true) => super::secret::unseal(t).map(|t| ClipItem { text: Some(t), ..i }),
                _ => Some(i),
            })
            .collect();
        let mut s = ClipStore { items, max_unpinned: max };
        s.prune();
        s
    }
}

fn same_content(a: &ClipItem, b: &ClipItem) -> bool {
    a.kind == b.kind && a.text == b.text && a.files == b.files && a.kind != ClipKind::Image
}

pub fn classify_text(s: &str) -> ClipKind {
    let t = s.trim();
    let url = (t.starts_with("https://") || t.starts_with("http://")) && !t.contains(char::is_whitespace);
    if url { ClipKind::Link } else { ClipKind::Text }
}

pub fn accept_text(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= MAX_TEXT_BYTES
}

pub fn prune_images(sizes: &[(String, u64, bool, i64)], cap: u64) -> Vec<String> {
    let mut total: u64 = sizes.iter().map(|s| s.1).sum();
    let mut old: Vec<_> = sizes.iter().filter(|s| !s.2).collect();
    old.sort_by_key(|s| s.3);
    let mut out = Vec::new();
    for (file, bytes, _, _) in old {
        if total <= cap {
            break;
        }
        total -= bytes;
        out.push(file.clone());
    }
    out
}
