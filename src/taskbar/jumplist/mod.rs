//! Windows Jump Lists for the dock's right-click app menus: queries
//! `IApplicationDocumentLists` for Recent/Frequent items and reads
//! `.customDestinations-ms` (tasks and custom categories) and
//! `.automaticDestinations-ms` (pinned items) on demand with size and time
//! caps, launching items through their shell link or shell item.

mod custom;
mod destlist;
mod icons_launch;
mod resolve;
mod shell;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_shell;
mod uwp;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::UI::Shell::{ADLT_FREQUENT, ADLT_RECENT};

#[cfg(test)]
pub use custom::parse_custom_destinations;
#[cfg(test)]
pub use destlist::{parse_dest_list, split_dest_entries};
pub use icons_launch::{launch_item, load_item_icon};
pub use resolve::{appid_hash, candidate_app_ids};
#[cfg(test)]
pub use resolve::normalize_known_folder;
pub(in crate::taskbar) use resolve::{expand_env, resolve_indirect_string};

use resolve::{known_folder_table, start_menu_aumid};
use shell::query_doc_list;

/// Maximum items shown from Recent/Frequent and custom/overall sections so the menu stays compact.
pub(super) const MAX_KNOWN_ITEMS: usize = 5;
pub(super) const MAX_CUSTOM_ITEMS: usize = 10;
pub(super) const MAX_TOTAL_ITEMS: usize = 15;
/// Fail-safe caps: skip oversized Jump List files and stop reading if slow.
pub(super) const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
pub const LOAD_BUDGET: Duration = Duration::from_millis(120);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum JumpAction {
    /// Serialized `IShellLinkW` stream invoked through `IContextMenu::InvokeCommand`.
    ShellLink(Vec<u8>),
    /// Serialized `ITEMIDLIST` invoked through `ShellExecuteExW(SEE_MASK_INVOKEIDLIST)`.
    Pidl(Vec<u8>),
    /// Packaged (Store/UWP) app task invoked through `IApplicationActivationManager`.
    Uwp { aumid: String, args: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JumpItem {
    pub label: String,
    pub icon_location: Option<(String, i32)>,
    /// Optional target path used only to look up a crisp shell icon.
    pub icon_target: Option<String>,
    /// Optional shell PIDL used for icon lookup on virtual/known-folder shell links.
    pub icon_pidl: Option<Vec<u8>>,
    pub action: JumpAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JumpSection {
    pub title: String,
    pub items: Vec<JumpItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JumpList {
    pub sections: Vec<JumpSection>,
}

/// What a `.customDestinations-ms` file lists before known categories are spliced in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CustomCategory {
    Named { title: String, items: Vec<JumpItem> },
    Known(KnownCategory),
    Tasks(Vec<JumpItem>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnownCategory {
    Frequent,
    Recent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DestEntry {
    pub entry_id: u64,
    pub access_count: u32,
    pub last_access: u64,
    pub pin_position: i32,
    pub label: String,
}

/// Returns true when `s` is a raw URI (`slack://...`, `tel:...`, `knownfolder:{...}`)
/// or shell CLSID (`::{...}`) rather than a human-readable display name.
pub fn is_raw_uri(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.starts_with("::{") {
        return true;
    }
    if trimmed.contains(char::is_whitespace) {
        return false;
    }
    let Some((scheme, rest)) = trimmed.split_once(':') else {
        return false;
    };
    scheme.len() >= 2
        && !rest.is_empty()
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

/// Shows only the file or folder name when a Jump List label is a full Windows path.
pub fn clean_item_label(raw: &str) -> String {
    let trimmed = raw.trim();
    let b = trimmed.as_bytes();
    let drive_path = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    let unc_path = trimmed.starts_with(r"\\");
    if (drive_path || unc_path)
        && let Some(name) = Path::new(trimmed).file_name().and_then(|n| n.to_str()).filter(|s| !s.is_empty())
    {
        return name.to_string();
    }
    trimmed.to_string()
}

/// The items listed so far, so one found in two places shows once.
#[derive(Default)]
struct Seen(HashMap<String, Vec<Option<String>>>);

impl Seen {
    fn is_new(&mut self, it: &JumpItem) -> bool {
        let name = match &it.action {
            JumpAction::Uwp { args, .. } if !args.is_empty() => format!("{}|{}", it.label.to_lowercase(), args.to_lowercase()),
            _ => it.label.to_lowercase(),
        };
        let file = it.icon_target.as_ref().map(|t| t.to_lowercase());
        let listed = self.0.entry(name).or_default();
        if listed.iter().any(|l| l.is_none() || file.is_none() || *l == file) {
            return false;
        }
        listed.push(file);
        true
    }
}

/// Combines parsed CustomDestinations categories and Recent/Pinned/Frequent items
/// into the sections Windows shows (Pinned -> Custom/Known -> Tasks).
pub fn combine_sections(
    custom: Vec<CustomCategory>,
    has_custom_file: bool,
    pinned: Vec<JumpItem>,
    recent: Vec<JumpItem>,
    frequent: Vec<JumpItem>,
) -> JumpList {
    let mut sections: Vec<JumpSection> = Vec::new();
    let mut seen = Seen::default();
    let mut non_task_cats: Vec<(String, Vec<JumpItem>, usize)> = Vec::new();
    let mut tasks_sections = Vec::new();
    let mut had_known = false;
    for cat in custom {
        match cat {
            CustomCategory::Named { title, items } => non_task_cats.push((title.trim().to_string(), items, MAX_CUSTOM_ITEMS)),
            CustomCategory::Known(KnownCategory::Recent) => {
                had_known = true;
                non_task_cats.push(("Recent".to_string(), recent.clone(), MAX_KNOWN_ITEMS));
            }
            CustomCategory::Known(KnownCategory::Frequent) => {
                had_known = true;
                non_task_cats.push(("Frequent".to_string(), frequent.clone(), MAX_KNOWN_ITEMS));
            }
            CustomCategory::Tasks(items) => tasks_sections.push(items),
        }
    }

    let task_count: usize = tasks_sections.iter().map(|items| items.iter().filter(|it| !it.label.is_empty()).count()).sum();
    let non_task_budget = MAX_TOTAL_ITEMS.saturating_sub(task_count.min(MAX_TOTAL_ITEMS));

    let push_section = |out: &mut Vec<JumpSection>, seen: &mut Seen, used: &mut usize, budget: usize, title: String, items: Vec<JumpItem>, limit: usize| {
        if *used >= budget {
            return;
        }
        let mut kept = Vec::new();
        for it in items {
            if *used >= budget || kept.len() >= limit {
                break;
            }
            if !it.label.is_empty() && seen.is_new(&it) {
                kept.push(it);
                *used += 1;
            }
        }
        if !kept.is_empty() {
            out.push(JumpSection { title, items: kept });
        }
    };

    let mut non_task_used = 0usize;
    if !pinned.is_empty() {
        push_section(&mut sections, &mut seen, &mut non_task_used, non_task_budget, "Pinned".to_string(), pinned, MAX_KNOWN_ITEMS);
    }
    for (title, items, limit) in non_task_cats {
        push_section(&mut sections, &mut seen, &mut non_task_used, non_task_budget, title, items, limit);
    }
    if !has_custom_file && !had_known && !recent.is_empty() {
        push_section(&mut sections, &mut seen, &mut non_task_used, non_task_budget, "Recent".to_string(), recent, MAX_KNOWN_ITEMS);
    }

    let mut total = non_task_used;
    for tasks in tasks_sections {
        push_section(&mut sections, &mut seen, &mut total, MAX_TOTAL_ITEMS, "Tasks".to_string(), tasks, MAX_TOTAL_ITEMS);
    }

    JumpList { sections }
}

pub(super) fn within_size_cap(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE_BYTES)
}

/// Loads the Jump List for a dock group on right-click with size and time caps.
pub fn load_for_group(win: Option<&crate::taskbar::tasks::TaskWindow>, pin_entry: Option<&str>) -> JumpList {
    let deadline = Instant::now() + LOAD_BUDGET;
    let Some(appdata) = std::env::var_os("APPDATA") else { return JumpList::default() };
    let recent_dir = PathBuf::from(appdata).join(r"Microsoft\Windows\Recent");
    let custom_dir = recent_dir.join("CustomDestinations");
    let auto_dir = recent_dir.join("AutomaticDestinations");

    let exe = win.map(|w| w.exe.as_str()).unwrap_or("");
    let win_aumid = win.and_then(|w| w.aumid.as_deref());
    let folders = known_folder_table();
    let mut candidates = candidate_app_ids(win_aumid, pin_entry, exe, &folders);

    let probe = |cands: &[String]| -> Option<(String, PathBuf, PathBuf)> {
        for id in cands {
            if Instant::now() >= deadline {
                return None;
            }
            let h = appid_hash(id);
            let (c, a) = (custom_dir.join(format!("{h}.customDestinations-ms")), auto_dir.join(format!("{h}.automaticDestinations-ms")));
            if c.is_file() || a.is_file() {
                return Some((id.clone(), c, a));
            }
        }
        None
    };

    let found = probe(&candidates).or_else(|| {
        let aumid = start_menu_aumid(exe, deadline)?;
        if !candidates.iter().any(|c| c.eq_ignore_ascii_case(&aumid)) {
            candidates.push(aumid);
            probe(&candidates)
        } else {
            None
        }
    });

    if Instant::now() >= deadline {
        return JumpList::default();
    }

    let (app_id, custom_path, auto_path) = match found {
        Some(v) => v,
        None => {
            let Some(id) = candidates.into_iter().next() else { return JumpList::default() };
            let recent = query_doc_list(&id, ADLT_RECENT, deadline);
            return combine_sections(Vec::new(), false, Vec::new(), recent, Vec::new());
        }
    };

    let has_custom_file = custom_path.is_file();
    let custom = if has_custom_file && within_size_cap(&custom_path) && Instant::now() < deadline {
        std::fs::read(&custom_path).ok().and_then(|b| custom::parse_custom_destinations_until(&b, deadline)).unwrap_or_default()
    } else {
        Vec::new()
    };

    let doc_recent = query_doc_list(&app_id, ADLT_RECENT, deadline);
    let wants_frequent = custom.iter().any(|c| matches!(c, CustomCategory::Known(KnownCategory::Frequent)));
    let doc_frequent = if wants_frequent && Instant::now() < deadline { query_doc_list(&app_id, ADLT_FREQUENT, deadline) } else { Vec::new() };

    let (pinned, auto_recent, auto_frequent) = if auto_path.is_file() && within_size_cap(&auto_path) && Instant::now() < deadline {
        let need_recent = doc_recent.is_empty() && !has_custom_file;
        let need_frequent = wants_frequent && doc_frequent.is_empty();
        destlist::read_automatic_destinations(&auto_path, need_recent, need_frequent, deadline).unwrap_or_default()
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };

    let recent = if doc_recent.is_empty() { auto_recent } else { doc_recent };
    let frequent = if doc_frequent.is_empty() { auto_frequent } else { doc_frequent };

    combine_sections(custom, has_custom_file, pinned, recent, frequent)
}
