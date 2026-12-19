//! Reads Windows Desktop folders, files, and shortcuts for the Apps & Folders popup.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_PublicDesktop};

use crate::setup::install::known;
use crate::taskbar::pins;

/// One folder, shortcut, app link, or file found on the Desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub modified_ms: u64,
}

/// Returns the user's Desktop and Public Desktop folders (handles OneDrive redirection).
pub fn desktop_roots() -> Vec<PathBuf> {
    let mut raw = Vec::new();
    if let Some(p) = known(&FOLDERID_Desktop) {
        raw.push(p);
    } else if let Ok(home) = std::env::var("USERPROFILE") {
        raw.push(PathBuf::from(home).join("Desktop"));
    }
    if let Some(p) = known(&FOLDERID_PublicDesktop) {
        raw.push(p);
    } else if let Ok(pub_dir) = std::env::var("PUBLIC") {
        raw.push(PathBuf::from(pub_dir).join("Desktop"));
    }
    let mut seen = HashSet::new();
    raw.into_iter()
        .filter(|p| p.is_dir() && seen.insert(p.to_string_lossy().to_ascii_lowercase()))
        .collect()
}

/// Scans root Desktop directories together (folders first, deduplicated by display name).
pub fn scan_roots(roots: &[PathBuf]) -> Vec<DesktopEntry> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        scan_dir_into(root, &mut entries, Some(&mut seen));
    }
    sort_entries(&mut entries);
    entries
}

/// Scans a single folder (used when drilling into a Desktop subfolder).
pub fn scan_folder(dir: &Path) -> Vec<DesktopEntry> {
    let mut entries = Vec::new();
    scan_dir_into(dir, &mut entries, None);
    sort_entries(&mut entries);
    entries
}

/// Case-insensitive substring filter over already scanned desktop entries.
pub fn filter_entries<'a>(entries: &'a [DesktopEntry], query: &str) -> Vec<&'a DesktopEntry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return entries.iter().collect();
    }
    entries.iter().filter(|e| e.name.to_lowercase().contains(&q)).collect()
}

/// Opens a file, shortcut, or folder via Windows Shell.
pub fn launch_entry(path: &Path) -> bool {
    pins::launch(&path.to_string_lossy())
}

/// Produces the user-facing display label by hiding `.lnk`/`.url`/`.appref-ms` extensions.
pub fn display_name(raw: &str, is_dir: bool) -> String {
    if is_dir {
        return raw.to_string();
    }
    let lower = raw.to_ascii_lowercase();
    for ext in [".lnk", ".url", ".appref-ms"] {
        if lower.ends_with(ext) && raw.len() > ext.len() {
            return raw[..raw.len() - ext.len()].to_string();
        }
    }
    raw.to_string()
}

fn sort_entries(entries: &mut [DesktopEntry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

fn is_noise(file_name: &str, meta: &std::fs::Metadata) -> bool {
    if file_name.starts_with('.')
        || file_name.eq_ignore_ascii_case("desktop.ini")
        || file_name.eq_ignore_ascii_case("thumbs.db")
    {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        if meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0 {
            return true;
        }
    }
    false
}

fn scan_dir_into(dir: &Path, out: &mut Vec<DesktopEntry>, mut seen: Option<&mut HashSet<(bool, String)>>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for item in rd.flatten() {
        let Ok(meta) = item.metadata() else { continue };
        let raw_name = item.file_name().to_string_lossy().into_owned();
        if is_noise(&raw_name, &meta) {
            continue;
        }
        let is_dir = meta.is_dir();
        let name = display_name(&raw_name, is_dir);
        if let Some(s) = seen.as_deref_mut()
            && !s.insert((is_dir, name.to_ascii_lowercase()))
        {
            continue;
        }
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        out.push(DesktopEntry { name, path: item.path(), is_dir, modified_ms });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_strips_shortcut_suffixes_only_for_files() {
        assert_eq!(display_name("Chrome.lnk", false), "Chrome");
        assert_eq!(display_name("Game.URL", false), "Game");
        assert_eq!(display_name("Notes.appref-ms", false), "Notes");
        assert_eq!(display_name("Report.pdf", false), "Report.pdf");
        assert_eq!(display_name("Projects.lnk", true), "Projects.lnk");
    }

    #[test]
    fn scan_roots_sorts_folders_first_dedupes_and_filters() {
        let base = std::env::temp_dir().join(format!("valtro_desk_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let u = base.join("user");
        let p = base.join("public");
        std::fs::create_dir_all(u.join("Work")).unwrap();
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(u.join("desktop.ini"), b"ignore").unwrap();
        std::fs::write(u.join("Chrome.lnk"), b"1").unwrap();
        std::fs::write(u.join("notes.txt"), b"2").unwrap();
        std::fs::write(p.join("Chrome.lnk"), b"dup").unwrap();
        std::fs::write(p.join("VLC.lnk"), b"3").unwrap();

        let items = scan_roots(&[u, p]);
        let names: Vec<_> = items.iter().map(|e| (e.is_dir, e.name.as_str())).collect();
        assert_eq!(names, vec![(true, "Work"), (false, "Chrome"), (false, "notes.txt"), (false, "VLC")]);
        assert_eq!(filter_entries(&items, "chr").len(), 1);
        assert_eq!(filter_entries(&items, "  ").len(), 4);

        let _ = std::fs::remove_dir_all(&base);
    }
}
