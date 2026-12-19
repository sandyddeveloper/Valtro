//! Global system hotkey parsing, registration, and retry tracking.

use std::fmt;

use serde::{Deserialize, Deserializer};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
    UnregisterHotKey, VK_F1, VK_INSERT, VK_OEM_3, VK_SNAPSHOT, VK_SPACE,
};

/// Global shortcut actions registered with Windows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Search = 1,
    Screenshot = 2,
    ToggleIsland = 3,
}

pub const JOBS: [Job; 3] = [Job::Search, Job::Screenshot, Job::ToggleIsland];

impl Job {
    /// Resolves a Windows hotkey ID back to its `Job`.
    pub fn from_id(id: usize) -> Option<Job> {
        JOBS.into_iter().find(|job| *job as usize == id)
    }
}

/// A parsed keyboard shortcut with at least one non-Shift modifier, or `Off`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hotkey(Option<(u32, u16)>);

const MODS: [(&str, HOT_KEY_MODIFIERS); 4] = [
    ("ctrl", MOD_CONTROL),
    ("alt", MOD_ALT),
    ("shift", MOD_SHIFT),
    ("win", MOD_WIN),
];

fn key_code(name: &str) -> Option<u16> {
    match name {
        "space" => return Some(VK_SPACE.0),
        "printscreen" => return Some(VK_SNAPSHOT.0),
        "insert" => return Some(VK_INSERT.0),
        "`" => return Some(VK_OEM_3.0),
        _ => {}
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then(|| VK_F1.0 + n - 1);
    }
    let bytes = name.as_bytes();
    (bytes.len() == 1 && bytes[0].is_ascii_alphanumeric()).then(|| u16::from(bytes[0].to_ascii_uppercase()))
}

fn key_name(vk: u16) -> String {
    match vk {
        k if k == VK_SPACE.0 => "Space".into(),
        k if k == VK_SNAPSHOT.0 => "Print Screen".into(),
        k if k == VK_INSERT.0 => "Insert".into(),
        k if k == VK_OEM_3.0 => "`".into(),
        k if (VK_F1.0..VK_F1.0 + 24).contains(&k) => format!("F{}", k - VK_F1.0 + 1),
        k => char::from(k as u8).to_string(),
    }
}

impl Hotkey {
    /// Parses a string like `"alt+space"` or `"off"`, rejecting bare typing keys.
    pub fn parse(s: &str) -> Option<Hotkey> {
        let normalized = s.trim().to_ascii_lowercase();
        if normalized == "off" {
            return Some(Hotkey(None));
        }
        let mut parts: Vec<&str> = normalized.split('+').map(str::trim).collect();
        let vk = key_code(parts.pop()?)?;
        let mut mods = 0u32;
        for part in parts {
            mods |= MODS.iter().find(|(name, _)| *name == part)?.1.0;
        }
        (mods & !MOD_SHIFT.0 != 0).then_some(Hotkey(Some((mods, vk))))
    }

    /// Compares against a textual shortcut definition.
    pub fn is(&self, s: &str) -> bool {
        Hotkey::parse(s) == Some(*self)
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some((mods, vk)) = self.0 else {
            return f.write_str("Off");
        };
        for (name, flag) in MODS {
            if mods & flag.0 != 0 {
                write!(f, "{}{}+", name[..1].to_uppercase(), &name[1..])?;
            }
        }
        f.write_str(&key_name(vk))
    }
}

impl<'de> Deserialize<'de> for Hotkey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Hotkey::parse(&s).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "unknown keys {s:?}, expected something like \"alt+space\" or \"off\""
            ))
        })
    }
}

/// Manages active Windows hotkey registrations for each `Job`.
#[derive(Default)]
pub struct Hotkeys([Hotkey; JOBS.len()]);

impl Hotkeys {
    /// Creates an empty hotkey registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `key` for `job`, replacing any previous registration.
    pub fn set(&mut self, hwnd: HWND, job: Job, key: Hotkey) -> bool {
        let slot = &mut self.0[job as usize - 1];
        if *slot == key {
            return true;
        }
        unsafe {
            if slot.0.is_some() {
                let _ = UnregisterHotKey(Some(hwnd), job as i32);
            }
            let ok = match key.0 {
                Some((mods, vk)) => {
                    RegisterHotKey(Some(hwnd), job as i32, HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT, u32::from(vk)).is_ok()
                }
                None => true,
            };
            *slot = if ok { key } else { Hotkey::default() };
            ok
        }
    }
}

/// Tracks hotkeys claimed by another application and computes retry delays.
#[derive(Default)]
pub struct Refused(Vec<(Hotkey, u32)>);

impl Refused {
    /// Records refused hotkeys and returns newly-confirmed conflicts (on second failure).
    pub fn note(&mut self, current: &[Hotkey]) -> Vec<Hotkey> {
        let count_for = |k: &Hotkey| self.0.iter().find(|(old, _)| old == k).map_or(1, |(_, n)| n + 1);
        self.0 = current.iter().map(|k| (*k, count_for(k))).collect();
        self.0.iter().filter(|(_, n)| *n == 2).map(|(k, _)| *k).collect()
    }

    /// Returns the retry wait interval in milliseconds, if any keys failed.
    pub fn wait(&self) -> Option<u32> {
        let min_attempts = self.0.iter().map(|(_, n)| *n).min()?;
        Some(if min_attempts == 1 { 3_000 } else { 30_000 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_key_is_asked_for_again_and_told_once() {
        let key = Hotkey::parse("alt+space").unwrap();
        let mut refused = Refused::default();
        assert!(refused.note(&[key]).is_empty() && refused.wait() == Some(3_000));
        assert_eq!(refused.note(&[key]), [key]);
        assert!(refused.note(&[key]).is_empty() && refused.wait() == Some(30_000));
        assert!(refused.note(&[]).is_empty() && refused.wait().is_none());
    }

    #[test]
    fn keys_are_read_as_people_write_them() {
        assert_eq!(Hotkey::parse("alt+space").unwrap().to_string(), "Alt+Space");
        assert_eq!(Hotkey::parse(" Ctrl + Shift + x ").unwrap().to_string(), "Ctrl+Shift+X");
        assert_eq!(Hotkey::parse("ctrl+printscreen").unwrap().to_string(), "Ctrl+Print Screen");
        assert_eq!(Hotkey::parse("win+f12").unwrap().to_string(), "Win+F12");
        assert_eq!(Hotkey::parse("off").unwrap(), Hotkey::default());
    }

    #[test]
    fn keys_needed_for_typing_are_refused() {
        for s in ["a", "space", "shift+a", "ctrl+", "ctrl+nonsense", "foo+a", "", "alt+f25"] {
            assert_eq!(Hotkey::parse(s), None, "{s:?}");
        }
    }

    #[test]
    fn jobs_come_back_from_their_numbers() {
        for (slot, job) in JOBS.into_iter().enumerate() {
            assert_eq!(job as usize - 1, slot);
            assert_eq!(Job::from_id(job as usize), Some(job));
        }
        assert_eq!(Job::from_id(3), Some(Job::ToggleIsland));
        assert_eq!(Job::from_id(0), None);
    }
}
