//! On-disk wallpaper cache, user backup tracking, and stale-file pruning.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::desk::{self, Slot};
use super::sources::{self, Picture, SECTIONS, Section};
use super::{NOT_KEPT, Pick};
use crate::log;

/// Copies of the user's own wallpaper start with this.
const YOURS: &str = "yours-";

/// Kept between runs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Kept {
    /// Screen and file name (in our folder) of the user's own wallpaper.
    pub(super) yours: Vec<(String, String)>,
    /// The last picture put up by itself.
    pub(super) daily: String,
    /// Calendar day number for `daily`, so a new day always rotates cleanly.
    pub(super) daily_day: i64,
    /// Canonical `section:keyword:quality` key that `daily` was chosen for.
    pub(super) daily_key: String,
    /// Recently applied daily picture IDs, newest first, to prevent repeats.
    pub(super) recent: Vec<String>,
}

/// A section's pictures as last fetched.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Listed {
    /// The day they are for (see `Day::number`).
    pub(super) day: i64,
    /// Cache key (`section:keyword:quality`) so keyword/quality changes bust stale lists.
    pub(super) query: String,
    pub(super) pictures: Vec<Picture>,
}

/// Encapsulates disk persistence, path matching, and backup/cleanup rules under `data\wallpapers`.
pub(super) struct WallpaperStore;

impl WallpaperStore {
    pub(super) fn list_file(s: Section) -> String {
        format!("list-{}.json", s.name())
    }

    pub(super) fn dir() -> PathBuf {
        let d = crate::config::data_dir().join("wallpapers");
        let _ = std::fs::create_dir_all(d.join("small"));
        d
    }

    pub(super) fn small_file(id: &str) -> PathBuf {
        Self::dir().join("small").join(format!("{id}.jpg"))
    }

    pub(super) fn read_json<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
        std::fs::read(Self::dir().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// What is kept between runs. Not there yet is fine; there but unreadable
    /// isn't: writing it anew would forget the user's own wallpaper.
    pub(super) fn read_kept() -> Result<Kept, String> {
        let bytes = match std::fs::read(Self::dir().join("kept.json")) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Kept::default()),
            Err(e) => {
                log::debug(&format!("kept.json: {e}"));
                return Err(NOT_KEPT.into());
            }
        };
        serde_json::from_slice(&bytes).map_err(|e| {
            log::debug(&format!("kept.json: {e}"));
            NOT_KEPT.into()
        })
    }

    /// Written beside and moved into place, so no half file is ever used.
    pub(super) fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        let part = path.with_extension("part");
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, path)
    }

    pub(super) fn write_json<T: Serialize>(name: &str, v: &T) -> std::io::Result<()> {
        Self::write_whole(&Self::dir().join(name), &serde_json::to_vec(v)?)
    }

    pub(super) fn same_path(a: &Path, b: &Path) -> bool {
        a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
    }

    /// Whether a file is in our folder, or was before the app was moved.
    fn in_ours(p: &Path, folder: &Path) -> bool {
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        p.parent().is_some_and(|d| Self::same_path(d, folder) || lower(d).ends_with(r"data\wallpapers"))
    }

    /// The picture of ours a desktop path shows; `None` for the user's own.
    fn ours(path: &str, folder: &Path) -> Option<String> {
        let p = Path::new(path);
        if !Self::in_ours(p, folder) {
            return None;
        }
        sources::id_of_file(p.file_name()?.to_str()?).map(str::to_string)
    }

    pub(super) fn current(slots: &[Slot], folder: &Path) -> Pick {
        slots.iter().find_map(|s| Self::ours(&s.path, folder)).map_or(Pick::Yours, Pick::Picture)
    }

    /// The extension for the copy; Windows keeps a JPEG without one when the
    /// original is gone.
    pub(super) fn copy_ext(path: &Path) -> String {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if (2..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()) { ext } else { "jpg".into() }
    }

    /// Where Windows keeps the picture it last put up itself.
    fn windows_copy() -> PathBuf {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Themes\TranscodedWallpaper")
    }

    /// Whether a screen shows something of the user's that isn't kept yet. A
    /// screen without a picture never replaces a picture kept before.
    pub(super) fn is_new_own(s: &Slot, kept: &Kept, folder: &Path) -> bool {
        if s.path.is_empty() {
            return !kept.yours.iter().any(|(screen, f)| *screen == s.screen || !f.is_empty());
        }
        let p = Path::new(&s.path);
        let is_copy = Self::in_ours(p, folder) && p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with(YOURS));
        !is_copy && Self::ours(&s.path, folder).is_none()
    }

    /// `kept` with a screen's own picture in place of the one before.
    pub(super) fn with_own(kept: &Kept, screen: &str, file: String) -> Kept {
        let others = kept.yours.iter().filter(|(s, _)| s != screen).cloned();
        Kept { yours: others.chain([(screen.to_string(), file)]).collect(), ..kept.clone() }
    }

    /// Copies the user's own wallpaper into our folder when it isn't there yet.
    pub(super) fn keep_yours(slots: &[Slot], kept: &Kept) -> std::io::Result<Kept> {
        let folder = Self::dir();
        let new: Vec<&Slot> = slots.iter().filter(|s| Self::is_new_own(s, kept, &folder)).collect();
        if new.is_empty() {
            return Ok(kept.clone());
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut next = kept.clone();
        for (i, s) in new.into_iter().enumerate() {
            if s.path.is_empty() {
                next = Self::with_own(&next, &s.screen, String::new());
                continue;
            }
            let mut name = format!("{YOURS}{stamp}-{i}.{}", Self::copy_ext(Path::new(&s.path)));
            if std::fs::copy(&s.path, folder.join(&name)).is_err() {
                name = format!("{YOURS}{stamp}-{i}.jpg");
                std::fs::copy(Self::windows_copy(), folder.join(&name))?;
            }
            next = Self::with_own(&next, &s.screen, name);
        }
        Self::write_json("kept.json", &next)?;
        Ok(next)
    }

    /// The user's own picture for every screen there is now; one that came later
    /// gets another screen's.
    pub(super) fn own_slots(kept: &Kept, now: &[Slot], folder: &Path) -> Vec<Slot> {
        let full = |f: &str| if f.is_empty() { String::new() } else { folder.join(f).to_string_lossy().into_owned() };
        let any = kept.yours.iter().find(|(_, f)| !f.is_empty()).map_or("", |(_, f)| f);
        let of = |screen: &str| kept.yours.iter().find(|(s, _)| s == screen).map_or(any, |(_, f)| f);
        now.iter().map(|s| Slot { screen: s.screen.clone(), path: full(of(&s.screen)) }).collect()
    }

    /// Whether a file in our folder can go: only pictures we fetched that no
    /// screen shows, and only while Windows says what every screen shows. The
    /// copies of the user's own always stay.
    pub(super) fn can_go(name: &str, slots: &[Slot], elsewhere: &[String], folder: &Path) -> bool {
        let known = !slots.is_empty() && slots.iter().all(|s| !s.path.is_empty());
        let old_list = name == "pictures.json";
        let shown = slots.iter().map(|s| &s.path).chain(elsewhere).any(|p| Self::same_path(Path::new(p), &folder.join(name)));
        old_list || (known && !shown && (sources::id_of_file(name).is_some() || name.ends_with(".part")))
    }

    /// Deletes what nothing needs any more: pictures off the desktop and cards
    /// no section lists. Only while holding `JOB`, after a change has settled.
    pub(super) fn tidy(slots: &[Slot]) {
        let folder = Self::dir();
        let remove = |d: &Path, check: &dyn Fn(&str) -> bool| {
            for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
                if f.path().is_file() && check(&f.file_name().to_string_lossy()) {
                    let _ = std::fs::remove_file(f.path());
                }
            }
        };
        let listed: Vec<String> = SECTIONS
            .iter()
            .flat_map(|s| Self::read_json::<Listed>(&Self::list_file(s.0)).pictures)
            .map(|p| format!("{}.jpg", p.id))
            .collect();
        // (A half-written card is another section's, being fetched now.)
        remove(&folder.join("small"), &|name| !name.ends_with(".part") && !listed.iter().any(|l| l == name));
        let elsewhere = desk::on_virtual_desktops();
        remove(&folder, &|name| Self::can_go(name, slots, &elsewhere, &folder));
    }
}
